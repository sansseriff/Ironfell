"""Verify image equality, applied edits, uploads and actual WebGPU draws."""
import json, sys
from pathlib import Path
from statistics import median
from PIL import Image, ImageChops

root=Path(sys.argv[1])
names=("main","reverse","growth","pulses","sweep","timers","pulseGPU","poses","replay")
data={k:json.loads((root/(k+".json")).read_text()) for k in names}
assert len({(d["fixture"],d["browser"],d["wasm"]) for d in data.values()})==1
for name,d in data.items():
    assert d["pathFree"] and d["scale"]==1 and d["count"]==65536
    assert bool(d.get("pulses"))==(name in ("pulses","pulseGPU"))
assert data["sweep"]["zoomCommands"]==90
layouts=("repair","cpu","gpu")
static=[m+"-128" for m in layouts]
live=[m+"-live" for m in static]

def expected(label):
    mode,n,*_=label.split("-")
    return max(1,2*int(n))+2 if mode=="repair" else 3

for group,labels in [(("main","reverse"),static+live),
                     (("growth",),["repair-"+str(n) for n in (0,8,32,128)]),
                     (("pulses",),live),(("sweep",),static)]:
    name=group[0]
    for label in labels:
        rows=[r for k in group for r in data[k]["runs"] if r["label"]==label]
        assert len(rows)==2*len(group)
        for row in rows:
            n=row["n"]
            assert n>35 and min(row["times"].values())>=0
            repl,writes,size,mask,uniform,comp,ticks,record,segments,index,blocks,us,draws,table,compute=row["builds"]
            assert not repl and not record and segments>0 and abs(n-mask)<=5
            if name!="sweep" or label!="repair-128":
                assert draws==expected(label)*mask,row
            if label in live:
                assert writes==ticks==blocks==mask and size==8*writes
                if label.startswith("gpu"):
                    assert table==8*ticks and compute==ticks
            else:
                assert not any((writes,size,ticks,index,blocks))
                if name!="sweep":
                    assert not compute and not table
            if not label.startswith("gpu"):
                assert not table and not compute
        metrics=[[sum(r["times"].values()) for r in rows]]
        metrics+=[[r[k] for r in rows] for k in ("worker","render","p95")]
        metrics+=[[r["builds"][i]/r["builds"][3] for r in rows] for i in (12,9,13,14)]
        print(name,label,*(round(median(xs),3) for xs in metrics))

for name in ("timers","pulseGPU"):
    for row in data[name]["runs"]:
        spans=[]
        for sample in row.pop("passes"):
            passes=sample["data"]
            if not any(k=="view texture convert" for k,*_ in passes):
                continue
            passes=passes[next(i for i,p in enumerate(passes) if p[0]=="early_mesh_preprocessing"):]
            assert passes[-1][0]=="upscaling" and all(a is not None and b>=a for _,_,a,b in passes)
            draws=[n for k,n,*_ in passes if k=="plot coverage"]
            assert draws==[expected(row["label"])],(row["label"],draws)
            gather=[n for k,n,*_ in passes if k=="series gather"]
            assert gather==([1] if row["label"]=="gpu-128-live" else [])
            spans.append(round(max(p[3] for p in passes)-min(p[2] for p in passes),5))
        assert len(spans)>20
        row["viewSpanMs"]=spans
        row["verifiedDraws"]=expected(row["label"])
        print(name,row["label"],len(spans),round(median(spans),3))

def image(key):
    with Image.open(root/(key+".png")) as im:
        assert im.size==(960,714)
        return im.convert("RGB")

def diff(a,b):
    return ImageChops.difference(image(a),image(b))

motion={}
for label in static+live:
    key="main-all"+label
    d=diff(key+"a",key+"b")
    motion[label]=[sum(d.crop((0,y,960,z)).convert("L").histogram()[1:]) for y,z in ((0,192),(215,365))]
    assert min(motion[label])>100
for mode in layouts:
    edits=[r for r in data["replay"]["checks"] if r["mode"]==mode and "step" in r]
    assert len(edits)==128
    for j,row in enumerate(edits,1):
        counts=row["counts"]
        assert row["step"]==j and counts[2:4]==[8,1] and counts[10]==1
        assert counts[12]==expected(mode+"-"+str(j))
    print("replay",mode,"index and metadata bytes",sum(r["counts"][9]+r["counts"][13] for r in edits))
    for r in data["poses"]["checks"]:
        if r["mode"]==mode and r["name"]=="edge":
            assert r["counts"][10]==2
    # The two launches paused coax at different frames. Require exact plot
    # equality and confine any cross-launch variation to the 3D band.
    cross=diff("poses-"+mode+"seed","replay-"+mode+"seed")
    cross.paste((0,0,0),(0,215,960,365))
    assert not cross.getbbox()
    for a,b in (("seed","edge"),("zoom","gap"),("gap","join"),("wide","last")):
        assert diff("poses-"+mode+a,"poses-"+mode+b).crop((0,0,960,192)).getbbox()
checks={}
for run,cases in [("poses",("seed","edge","zoom","gap","join","pan","wide","last")),
                  ("replay",("1","8","32","128","seed"))]:
    for k in cases:
        for mode in ("cpu","gpu"):
            key=run+"-"+mode+k
            d=diff(run+"-repair"+k,key)
            assert not d.getbbox(),(key,d.getbbox())
            checks[key]=0
result=dict(captures=data,motion=motion,peakDifference=checks)
Path(sys.argv[2]).write_text(json.dumps(result,separators=(",",":")).replace('},{"scene"', '},\n{"scene"')+"\n")
