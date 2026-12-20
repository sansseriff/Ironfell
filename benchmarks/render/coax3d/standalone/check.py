"""Validate per-process and scene controls. Report launch-weighted measurements."""
import json
from collections import defaultdict,Counter
from pathlib import Path
from statistics import mean,median
import sys

HOST = ["stock","live","hosted","bare","direct","bridge","replacement"]
SOLO = ["idle","graph","static","offscreen","viewer"]


def check(reports):
    assert len({(r["browser"],r["fixture"]) for r in reports})==1
    assert len({r["wasm"] for r in reports if "tree" in r})==1
    assert len({r["wasm"] for r in reports if "tree" not in r})==1
    assert len({r["wasm"] for r in reports})==2
    assert len({r["tree"] for r in reports if "tree" in r})==1
    groups=defaultdict(list)
    for report in reports:
        local=defaultdict(list)
        for r in report["runs"]:
            path=r["path"] if "path" in r else SOLO[r["mode"]]
            n=r["n"]
            assert 55<n*1000/r["elapsed"]<65, (path,n,r["elapsed"])
            for key,metric in (("ms","cpu"),("instructions","million")):
                assert abs(sum(r[key].values())-r[metric])<1e-6
                assert all(v>=0 for v in r[key].values())
            assert r["cycles"]["renderer"]>0 and r["instructions"]["renderer"]>0
            active=path not in ("hosted","bare","idle","static")
            assert abs(r["queries"]-active*n)<=2, (path,r)
            assert abs(r["answers"]-active*n)<=2, (path,r)
            assert abs(r["early"]-3*r["queries"])<=3 and abs(r["late"]-11*r["answers"])<=11, (path,r)
            if path in ("bridge","replacement","graph","viewer","offscreen"):
                assert abs(r["patched"]-4*n)<=8, (path,r)
            updating=path not in ("stock","idle","graph","static")
            assert abs(r["bytes"]/640-updating*n)<=2,(path,r)
            if path in HOST[:-1]:
                assert r["calls"]==n*(path in ("stock","live","hosted"))
                assert r["forward"]==n*(path!="stock")
            else:
                assert r["presents"]==n*(path in ("viewer","static","replacement"))
            local[path].append([r["million"],r["instructions"]["renderer"],r["instructions"]["GPU"],
                                sum(r["cycles"].values()),r["worker"],r["cpu"],r["ms"]["renderer"],r["ms"]["GPU"]])
        expected=SOLO+["viewer"] if "tree" in report else HOST
        assert Counter({k:len(v) for k,v in local.items()})==Counter(expected)
        for name,items in local.items():
            groups[name].append(list(map(mean,zip(*items))))
    assert len(set(map(len,groups.values())))==1 and len(groups["viewer"])>=2
    return groups


if __name__=="__main__":
    reports=[json.loads(s) for s in Path(sys.argv[1]).read_text().splitlines()]
    data=check(reports)
    print("mode  million renderer GPU cycles worker cpu rendererCPU GPUcpu")
    for name in HOST+SOLO:
        print(name,*[round(median(v),3) for v in zip(*data[name])])
    for path,other in [("stock","direct"),("direct","replacement"),("stock","replacement"),("bridge","replacement"),("stock","viewer"),("live","direct")]:
        for j in [0,4,5]:
            reductions=[100*(1-b[j]/a[j]) for a,b in zip(data[path],data[other])]
            print(path,other,["instructions","worker","cpu"][[0,4,5].index(j)],round(median(reductions),2),[round(v,1) for v in reductions])
