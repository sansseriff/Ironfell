// Install in a disposable probe worker after CPU timing. Compare actual
// commands separately from the identities of newly allocated bind groups.
const ids=new WeakMap(), groups=new WeakMap(), passes=new WeakMap();
let priorPasses=[],priorSlots=[];
let serial=0, current=[], previous=[], counts={}, layout=[], writes=[];
function id(o){
  if(!o)return 0;
  if(!ids.has(o))ids.set(o,++serial);
  return ids.get(o);
}
function add(key,n=1){counts[key]=(counts[key]??0)+n}
function hook(type,method,observe){
  const original=type.prototype[method];
  type.prototype[method]=function(...a){
    const result=original.apply(this,a);
    observe(this,a,result);
    return result;
  };
}
export function startAudit(){
  hook(GPUDevice,"createBindGroup",(_, [d],g)=>{
    add("bindGroups");
    groups.set(g,d.entries.map(({binding,resource:r})=>[binding,id(r.buffer??r),r.offset,r.size]));
  });
  hook(GPUQueue,"submit",()=>add("submits"));
  hook(GPUQueue,"writeBuffer",(_, [b,offset,src,start=0,size])=>{
    const stride=src.BYTES_PER_ELEMENT??1;
    const bytes=size===undefined?src.byteLength-start*stride:size*stride;
    add("writeCalls");add("writeBytes",bytes);
    writes.push([id(b),offset,bytes]);
  });
  hook(GPUCommandEncoder,"beginComputePass",()=>add("computePasses"));
  hook(GPUCommandEncoder,"beginRenderPass",(_, [d],pass)=>{
    const p={label:d.label??"",cmd:[],groups:[],bindings:[],draws:0,indexed:0};
    passes.set(pass,p);current.push(p);
  });
  for(const k of ["setPipeline","setVertexBuffer","setIndexBuffer","setViewport","setScissorRect","draw","drawIndexed","drawIndirect","drawIndexedIndirect","setBindGroup"]){
    hook(GPURenderPassEncoder,k,(pass,args)=>{
      const p=passes.get(pass);
      if(!p)return;
      if(k==="setBindGroup"){
        const [slot,g,offsets=[],start=0,len=offsets.length]=args;
        p.groups.push(id(g));
        p.bindings.push([slot,groups.get(g)??id(g),Array.from(offsets.subarray?.(start,start+len)??offsets)]);
        p.cmd.push([k,slot]);
      }else{
        if(k.startsWith("draw"))p.draws++;
        if(k.startsWith("drawIndexed"))p.indexed++;
        p.cmd.push([k,...args.map(x=>typeof x==="object"?id(x):x)]);
      }
    });
  }
}
export function endFrame(){
  add("frames");add("renderPasses",current.length);
  const next=current.map(p=>({label:p.label,draws:p.draws,indexed:p.indexed}));
  if(!layout.length)layout=next;
  else if(JSON.stringify(next)!==JSON.stringify(layout))add("differentPassLayout");
  const signature=["cmd","groups","bindings"].map(k=>JSON.stringify(current.map(p=>p[k])));
  signature.push(JSON.stringify(writes));
  if(previous.length)signature.forEach((value,i)=>{
    if(value!==previous[i])add(["drawCommands","groupObjects","bindingInputs","writeTargets"][i]);
  });
  const details=current.map(p=>["cmd","groups","bindings"].map(k=>JSON.stringify(p[k])));
  if(priorPasses.length)details.forEach((parts,i)=>{
    parts.forEach((s,j)=>{
      if(s!==priorPasses[i]?.[j])add("pass"+i+["Commands","Groups","Bindings"][j]);
    });
  });
  const slots=current.map(p=>p.bindings.map(([slot,entries,offsets])=>[slot,JSON.stringify(entries),JSON.stringify(offsets)]));
  if(priorSlots.length)slots.forEach((rows,i)=>{
    rows.forEach(([slot,entries,offsets],j)=>{
      if(entries!==priorSlots[i]?.[j]?.[1])add("pass"+i+"Slot"+slot+"Resources");
      if(offsets!==priorSlots[i]?.[j]?.[2])add("pass"+i+"Slot"+slot+"Offsets");
    });
  });
  priorSlots=slots;
  priorPasses=details;
  previous=signature;current=[];writes=[];
}
export function readAudit(){return JSON.stringify({counts,layout})}
