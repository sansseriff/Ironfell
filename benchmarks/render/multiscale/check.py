"""Check retained rendering and export timings without private images or traces."""
import json, math, sys
from pathlib import Path
from statistics import median
from PIL import Image, ImageChops

root=Path(sys.argv[1])
names=("poses","dense","reverse","pulses","retina","pulseGPU","timers","timers2","timersZoom","sweep")
data={k:json.loads((root/(k+".json")).read_text()) for k in names}
assert len({(x["fixture"],x["browser"],x["wasm"]) for x in data.values()})==1
for k,d in data.items():
    assert d["pathFree"] and d["scale"]==(2 if k in ("retina","timers2") else 1)
    assert d["count"]==65536 and bool(d.get("pulses"))==(k in ("pulses","pulseGPU"))
    assert d.get("zoom",1)==(16 if k=="timersZoom" else 1)
assert data["sweep"]["zoomCommands"]==data["reverse"]["zoomCommands"]==90
modes=("series","half","fixed","tree","updates","liveHalf","liveFixed","liveTree")
for nameset in (("dense",),("pulses",),("sweep","reverse")):
    name=nameset[0]
    for mode in modes if name=="dense" else modes[2:4] if name=="pulses" else modes[:4]:
        rows=[r for k in nameset for r in data[k]["runs"] if r["label"]==mode]
        assert len(rows)==2*len(nameset)
        for r in rows:
            repl,writes,size,mask,uniform,comp,ticks,record,segments,index,blocks,micros,draws=r["builds"]
            assert r["n"]>30 and min(r["times"].values())>=0
            assert not repl and not record and segments>0
            assert abs(mask-r["n"])<=5 and mask==uniform,(name,r)
            if mode in ("series","updates"):
                assert segments==3*(data[name]["count"]-1)*mask
            if mode in modes[4:]:
                assert ticks==writes==mask and 0<size<=1024*mask
            elif name=="sweep" and mode=="half":
                assert writes%3==0 and size>0
            else:
                assert not any((ticks,writes,size))
            if mode in ("liveFixed","liveTree"):
                assert blocks==(2 if mode=="liveFixed" else 10)*ticks and index>0
            else:
                assert not blocks and not index
            if mode in ("fixed","tree"):
                assert r["setup"][10]==(768 if mode=="fixed" else 3840)
        metrics=[[sum(r["times"].values()) for r in rows]]
        metrics+=[[r[k] for r in rows] for k in ("worker","p95","list")]
        metrics+=[[r["builds"][i]/r["builds"][3] for r in rows] for i in (8,2,9,10,11,12)]
        print(name,mode,*(round(median(xs),3) for xs in metrics))
# Exclude empty bin-unpacking timestamps. Spans of overlapping passes on Metal
# cannot be added. Use the enclosing span from preprocessing through upscaling.
for name in ("timers","timers2","timersZoom","pulseGPU"):
    for r in data[name]["runs"]:
        spans=[]
        for sample in r.pop("passes"):
            passes=sample["data"]
            if not any(k=="view texture convert" for k,*_ in passes):
                continue
            passes=passes[next(i for i,p in enumerate(passes) if p[0]=="early_mesh_preprocessing"):]
            assert passes[-1][0]=="upscaling" and all(a!=None and b>=a for _,_,a,b in passes)
            assert any(k=="plot coverage" and calls>=3 for k,calls,*_ in passes)
            spans.append(round(max(p[3] for p in passes)-min(p[2] for p in passes),5))
        assert len(spans)>20
        r["viewSpanMs"]=spans
        print(name,r["label"],len(spans),round(median(spans),3))

def image(name,suffix):
    with Image.open(root/(name+"-"+suffix+".png")) as im:
        s=data[name]["scale"]
        assert im.size==(960*s,714*s)
        return im.convert("RGB")

motion={}
for m in modes:
    a,b=[image("dense","all"+m+suffix) for suffix in ("a","b")]
    diff=ImageChops.difference(a,b)
    motion[m]=[sum(diff.crop((0,y,960,z)).convert("L").histogram()[1:]) for y,z in ((0,192),(215,365))]
    assert min(motion[m])>100
quality={}
for name in ("poses","retina"):
    scale=data[name]["scale"]
    for m in modes[:4]:
        rows=[r for r in data[name]["checks"] if r["mode"]==m]
        assert [r.get("z") for r in rows]==[1,1.01,2,2.01,4,8.01,16,None]
        assert sum(r.get("picks",0) for r in rows)==42
        assert rows[-1]["counts"][1]==1 and rows[-1]["counts"][2]<=32
        if m in ("fixed","tree"):
            assert all(r["counts"][2]==r["counts"][9]==0 for r in rows[:-1])
            assert rows[-1]["counts"][10]==(5 if m=="tree" else 1)
    for k in ("smooth","1","1.01","2","2.01","4","8.01","16","edit","back"):
        for m in modes[:4]:
            im=image(name,m+k).crop((0,0,960*scale,192*scale))
            if m=="series":
                ref=im
            if k!="smooth":
                z=16 if k=="edit" else 1 if k=="back" else float(k)
                def orange(i,y):
                    px=(32768+i)*816/65535
                    x=round((72+12*math.sin(.45)+408+z*(round(px,3)-408))*scale)
                    area=im.crop((x-2*scale,(y-2)*scale,x+2*scale,(y+2)*scale))
                    return sum(r-g>60 and g-b>15 for r,g,b in area.getdata())
                assert orange(-1501,35) and orange(-871,146) and not orange(850,91),(name,k,m)
                assert bool(orange(-142,39))==(k in ("edit","back"))
            if m=="series":
                continue
            vals=[max(p) for p in ImageChops.difference(im,ref).getdata()]
            q=dict(peak=max(vals),over16=sum(v>16 for v in vals),over64=sum(v>64 for v in vals),sumPeak=sum(vals))
            quality[name+"-"+m+k]=q
            if m in ("tree","fixed"):
                assert q["peak"]<=16,(name,m,k,q)
        print(name,k,*[quality[name+"-"+m+k]["peak"] for m in modes[1:4]])
result=dict(captures=data,quality=quality,motion=motion)
Path(sys.argv[2]).write_text(json.dumps(result,separators=(",",":")).replace('},{"scene"', '},\n{"scene"')+"\n")
