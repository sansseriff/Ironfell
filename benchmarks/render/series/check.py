"""Validate paired series controls and export only counters and image statistics."""
import json
from pathlib import Path
from statistics import median
import sys
from PIL import Image, ImageChops

root = Path(sys.argv[1])
names = ("dense","reverse","large","reverseLarge","bare","retina","stream","timers","largeTimers")
data = {k:json.loads((root/(k+".json")).read_text()) for k in names}
assert len({(x["fixture"],x["wasm"],x["browser"]) for x in data.values()})==1
assert all(x["scale"]==(2 if k in ("retina","timers") else 1) for k,x in data.items())
assert all(x["pathFree"]==(k=="bare") for k,x in data.items())
assert all(x["count"]==(65536 if k in ("large","reverseLarge","bare","largeTimers") else 16384)
           for k,x in data.items())

def image(name,key):
    with Image.open(root/(name+"-"+key+".png")) as im:
        scale=data[name]["scale"]
        assert im.size==(960*scale,714*scale)
        return im.convert("RGB")

def delta(name,a,b):
    d=ImageChops.difference(image(name,a),image(name,b))
    scale=data[name]["scale"]
    d.paste((0,0,0),tuple(i*scale for i in (942,12,948,18)))
    return d

def pixels(im):
    return sum(im.convert("L").histogram()[1:])

motion={}
for name in ("dense","large","bare"):
    for row in data[name]["runs"]:
        k=row["scene"]+row["label"]
        if name+k in motion:
            continue
        d=delta(name,k+"a",k+"b")
        counts=[pixels(d.crop((0,y,960,z))) for y,z in ((0,192),(215,365))]
        assert min(counts)>100,(name,k,counts)
        motion[name+k]=counts

for group,modes in [(("dense","reverse"),("base","gpu","series","delta","updates")),
                    (("large","reverseLarge"),("base","gpu","series")),
                    (("bare",),("series","updates")), (("retina",),("base","gpu","series"))]:
    for scene in ("all","cursor") if group[0]=="bare" else ("all",):
        for mode in modes:
            rows=[r for k in group for r in data[k]["runs"] if r["scene"]==scene and r["label"]==mode]
            assert len(rows)==len(group)*2
            for r in rows:
                n=r["n"]
                assert n>25 and min(r["times"].values())>=0
                replace,writes,size,mask,uniform,composite,ticks,record=r["builds"]
                assert replace==0
                if mode in ("series","updates"):
                    assert record==0
                elif mode in ("gpu","delta"):
                    assert abs(record-4*n)<=16
                if mode!="base":
                    assert abs(composite-n)<=4 and abs(uniform-n)<=4
                    assert mask==(0 if scene=="cursor" and mode=="series" else uniform),r
                if mode in ("updates","delta"):
                    assert ticks==writes==mask and size==1024*ticks
                else:
                    assert writes==size==ticks==0
            metrics=[[sum(r["times"].values()) for r in rows]]
            metrics+=[[r[k] for r in rows] for k in ("worker","list","p95","encode")]
            print(group[0],scene,mode,*(round(median(xs),3) for xs in metrics),
                  [round(x,2) for x in metrics[0]])

checks={}
for name,old,new in [("retina","gpu","series"),("stream","delta","updates")]:
    case=data[name]
    scale=case["scale"]
    assert case["picks"]==[0,1,8192,16382,16383]
    for m in (old,new):
        rows=[x for x in case["checks"] if x.get("mode")==m]
        assert len(rows)==7 and rows[5]["selected"]
        assert rows[6]["builds"][:4]==[1,1,48,1],rows[6]
    for suffix in ("0","1","2","3","4","selected","edit"):
        d=delta(name,old+suffix,new+suffix)
        assert not d.getbbox(),(name,suffix,d.getbbox())
        if name=="retina":
            d=delta(name,"base"+suffix,new+suffix)
            peaks=[max(p) for p in d.crop((110,50,1812,320)).getdata()]
            checks[name+suffix]=dict(peak=max(peaks),over16=sum(x>16 for x in peaks),
                                     over64=sum(x>64 for x in peaks))
    counters={x["name"]:x["builds"] for x in case["checks"] if "name" in x}
    assert counters["range"][:4]==[0,1,1024,1]
    assert not any(counters["stale"][:5])
    for k in ("style","hidden","visible"):
        assert counters[k][:5]==[0,0,0,0,1],counters
    assert counters["gap"][:4]==[0,1,4096,1]
    assert not delta(name,"range","stale").getbbox()
    assert pixels(delta(name,"before","range"))>10
    # Style B green only to the left of x=520. Hiding it removes exactly that ink.
    ink=delta(name,"style","hidden")
    assert ink.getbbox()[2]<=520*scale and pixels(ink)>500
    assert not delta(name,"gap","hidden").getbbox()
    gap=delta(name,"style","visible")
    box=gap.getbbox()
    assert box and box[0]>=280*scale and box[2]<320*scale,(name,box)
    checks[name+"Gap"]=[box,pixels(gap)]

for r in data["timers"]["runs"]+data["largeTimers"]["runs"]:
    spans=[]
    for sample in r.pop("passes"):
        passes=sample["data"]
        if not any(k=="view texture convert" for k,*_ in passes):
            continue
        passes=passes[next(i for i,p in enumerate(passes) if p[0]=="early_mesh_preprocessing"):]
        assert passes[-1][0]=="upscaling" and all(a is not None and b>=a for _,_,a,b in passes)
        spans.append(round(max(p[3] for p in passes)-min(p[2] for p in passes),5))
    assert len(spans)>20
    r["viewSpanMs"]=spans
    print("GPU",r["label"],len(spans),median(spans))
result=dict(captures=data,motion=motion,quality=checks)
Path(sys.argv[2]).write_text(json.dumps(result,separators=(",",":")).replace('},{"scene"', '},\n{"scene"')+"\n")
