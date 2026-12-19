// One invocation per block. A prefix sum assigns a contiguous output range.
// Use a spare region in the benchmark arena, disjoint from trace B's input.
@group(0) @binding(0) var<storage,read_write> words:array<u32>;
@group(0) @binding(1) var<storage,read> ranges:array<vec2u>;
@group(0) @binding(2) var<storage,read_write> args:array<u32>;
var<workgroup> offsets:array<u32,256>;
@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) i:u32) {
    let window=ranges[256];
    let r=ranges[i];
    let n=select(0u,r.y-r.x,i>=window.x && i<window.y);
    offsets[i]=n;
    workgroupBarrier();
    for(var stride=1u;stride<256u;stride*=2u){
        var delta=0u;
        if i>=stride {delta=offsets[i-stride];}
        workgroupBarrier();
        offsets[i]+=delta;
        workgroupBarrier();
    }
    let start=offsets[i]-n;
    for(var k=0u;k<n;k++){
        words[786432u+start+k]=words[655360u+r.x+k];
    }
    if i==255u {
        args[0]=6u;
        args[1]=offsets[i];
        args[2]=0u;
        args[3]=0u;
    }
}
