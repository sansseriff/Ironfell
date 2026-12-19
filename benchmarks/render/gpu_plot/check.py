"""Check motion, uploads, painter order and quality. Keep private images local."""
import json
from pathlib import Path
from statistics import median
import sys
from PIL import Image, ImageChops

root = Path(sys.argv[1])
modes = ("base", "gpu", "stream", "delta", "upload")
data = {name: json.loads((root / (name+".json")).read_text())
        for name in ("small","small2","dense","dense2","cursor","poses","timers","clip")}
assert len({(x["fixture"],x["wasm"],x["browser"]) for x in data.values()}) == 1

def image(key):
    with Image.open(root/(key+".png")) as im:
        assert im.size == (960,714)
        return im.convert("RGB")

assert data["clip"]["checks"][1]["builds"][3]>0
edges = {}
for m in ("base","gpu"):
    im = image("clip-"+m)
    edges[m] = []
    for x in (1,959):
        orange = []
        for y in range(30,90):
            r,g,b = im.getpixel((x,y))
            if r>g+50 and g>b+20:
                orange.append(y)
        assert orange
        edges[m].append(orange)
assert edges["base"]==edges["gpu"], edges

motion = {}
for name in ("small","dense","cursor"):
    for mode in modes if name!="cursor" else modes[:2]:
        key = name+"-"+("cursor" if name=="cursor" else "all")+mode
        d = ImageChops.difference(image(key+"a"), image(key+"b"))
        motion[key] = [sum(d.crop((0,y,960,z)).convert("L").histogram()[1:])
                       for y,z in [(0,192),(215,365)]]
        assert min(motion[key])>100, (key,motion[key])

def quality(a,b):
    ref = image(a)
    d = ImageChops.difference(ref,image(b))
    d.paste((0,0,0),(942,12,948,18))
    outside = d.copy()
    outside.paste((0,0,0),(55,25,906,160))
    other = max(hi for lo,hi in outside.getextrema())
    assert other<=2,(a,b,other)
    # Two different trace colors in a 5x5 neighborhood of a reference pixel.
    colors = [(0,127,138),(194,78,23),(104,70,197)]
    near = [set() for _ in colors]
    for i,p in enumerate(ref.crop((55,25,906,160)).getdata()):
        if max(p)-min(p)<80:
            continue
        for c,points in zip(colors,near):
            if max(abs(x-y) for x,y in zip(p,c))<48:
                points.update(i+j+851*k for j in range(-2,3) for k in range(-2,3))
    cross = (near[0]&near[1]) | (near[1]&near[2]) | (near[0]&near[2])
    peaks = [max(p) for p in d.crop((55,25,906,160)).getdata()]
    hits = [peaks[i] for i in cross if 0<=i<len(peaks)]
    return dict(outside=other,peak=max(peaks),sumPeak=sum(peaks),over16=sum(p>16 for p in peaks),
                over64=sum(p>64 for p in peaks),crossPixels=len(hits),
                crossPeak=max(hits),crossOver16=sum(p>16 for p in hits))

diffs = {}
for name in ("poses","dense"):
    for m in modes:
        checks = [r for r in data[name]["checks"] if r["mode"]==m]
        assert len(checks)==7 and checks[5]["selected"]
        if m in ("gpu","delta","upload"):
            assert checks[-1]["builds"][:4]==[1,1,48,1], checks
        if m=="gpu":
            assert checks[2]["builds"][:5]==[0,0,0,0,1]
    for suffix in ("0","1","2","3","4","selected","edit"):
        for a,b in (("base","gpu"),("stream","delta"),("delta","upload")):
            key = name+"-"+b+suffix
            q = quality(name+"-"+a+suffix,key)
            diffs[key] = q
            if b=="upload":
                assert q["peak"]==0,(key,q)
    assert quality(name+"-base0",name+"-stream0")["over64"]>0

for names in (("small","small2"),("dense","dense2"),("cursor",)):
    cursor = names[0]=="cursor"
    for mode in modes[:2] if cursor else modes:
        rows = [r for name in names for r in data[name]["runs"] if r["label"]==mode]
        assert len(rows)==(2 if cursor else 4)
        for r in rows:
            n = r["n"]
            assert n>35 and min(r["times"].values())>=0
            replacements,writes,size,masks,uniforms,composites,ticks = r["builds"]
            assert replacements==0
            if mode in ("gpu","delta","upload"):
                assert abs(composites-n)<=4 and abs(uniforms-n)<=4, r
                assert masks==(0 if cursor else uniforms), r
                if mode=="gpu":
                    assert writes==size==ticks==0
                else:
                    assert writes==ticks==masks
                    assert size==writes*8*(128 if mode=="delta" else data[names[0]]["count"])
            elif mode=="stream":
                assert abs(ticks-n)<=4
            else:
                assert not any(r["builds"])
        metrics = [[sum(r["times"].values()) for r in rows],[r["times"]["GPU"] for r in rows]]
        metrics += [[r[k] for r in rows] for k in ("worker","p95","encode","list")]
        print(names[0],mode,*(round(median(xs),3) for xs in metrics))

# Only retain durations from submissions. The timestamp hook also catches
# unrelated compute and upload submissions outside the final view.
for r in data["timers"]["runs"]:
    timings = []
    for sample in r.pop("passes"):
        passes = sample["data"]
        if not any(p[0]=="view texture convert" for p in passes):
            continue
        # Empty bin unpacking can leave stale timestamps. The view passes
        # overlap on Metal. Measure the enclosing span exactly once.
        passes = passes[next(i for i,p in enumerate(passes) if p[0]=="early_mesh_preprocessing"):]
        assert all(a is not None and b>=a for _,_,a,b in passes)
        assert passes[-1][0]=="upscaling"
        span = max(p[3] for p in passes)-min(p[2] for p in passes)
        timings.append([round(span,5),
                        round(sum(b-a for k,_,a,b in passes if k=="plot coverage"),5)])
    assert len(timings)>20, r
    r["viewSpanAndCoverageMs"] = timings
    print("timestamps",r["label"],len(timings),*map(median,zip(*timings)))
result = dict(edges=edges,captures=data, changedPixels=motion, differences=diffs)
Path(sys.argv[2]).write_text(json.dumps(result,separators=(",",":")).replace('},{"scene"', '},\n{"scene"')+"\n")
