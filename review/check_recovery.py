"""Windows x64 release checks. Only the dedicated writer process exits abruptly.
python review/check_recovery.py build/AXIS-Print-v1.7.0
"""
import ctypes
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

if len(sys.argv)==1:
    sys.argv.append(str(Path(__file__).resolve().parents[1]/"build/AXIS-Print-v1.7.0"))

from check_release import call, load, engine, dll

code = "M109 S210\nM109 T1 S215\nM83\nG0 X100 Y100 Z0.2 F3000\nG1 X140 E1 F1200\nT1\nG1 X170 E1 F1200\n"
image = ctypes.create_string_buffer(320*180*4)

def advance(t, target, grams, stop=False):
    while t<target:
        s=call("draw",image,w=320,h=180,camera={},execution=True,
            time=min(t+40,target),budget=[v*1000/1.24 for v in grams],**{"from":t})
        assert s["executedThrough"]>t
        t=s["executedThrough"]
        if stop and (s["empty"] is not None or s["changer"]["hold"]):
            break
    return s

def writer(tmp,case):
    info=load(code)
    grams=[1000]*9
    if case=="empty":
        grams[0]=.001
    if case=="lock":
        call("changer",action="arm",door=False,gate="lock")
    target={"cooling":info["total"]-10,"transfer":info["changes"][0]+2.6,
            "door":info["changes"][0]-1}.get(case,info["total"]-20)
    s=advance(0,target,grams,True)
    assert not s["completed"]
    if case=="empty":
        assert s["empty"]==0
    if case=="lock":
        assert s["changer"]["hold"]["gate"]=="lock"
    if case=="transfer":
        assert s["cycle"]["empty"]
    if case=="cooling":
        assert s["cycle"]["kind"]=="finish" and s["cycle"]["phase"]==4
    stock=["PLA"]*7+["TPU 75A","PLA"]
    out=call("checkpoint",dir=str(tmp),extra=dict(stock=stock,grams=grams,dry=[0,0]),
             door=case=="door",fault="断料" if case=="empty" else "")
    assert out["saved"]==s["time"]
    (tmp/"expected.json").write_text(json.dumps(s), encoding="utf8")
    # Do not destroy the writer engine, flush a final frame or run shutdown hooks.
    os._exit(0)

def read_and_finish(tmp,case):
    expected=json.loads((tmp/"expected.json").read_text(encoding="utf8"))
    info=call("recover",dir=str(tmp))
    s=info["initialStats"]
    for key in ("time","pos","executedThrough","executedUsed","line","temp","cycle","changer"):
        assert s[key]==expected[key],(case,key)
    assert info["recovery"]["door"]==(case=="door")
    assert info["recovery"]["empty"]==expected["empty"]
    if case=="lock":
        assert call("changer",action="restore",door=False)["hold"]["signalOk"]
        assert call("changer",action="retry",door=False)["hold"] is None
    final=advance(s["time"],info["total"],[1000]*9)
    assert final["completed"] and final["executedUsed"]==info["usage"]
    assert call("checkpoint",dir=str(tmp))["finished"]
    assert not (tmp/"current.json").exists()
    return dict(case=case,mode=s["mode"],time=s["time"],position=s["pos"],
                completed=final["completed"],consumptionMatches=True)

def compare():
    output=[]
    for i in (4,11):
        base=call("load",source={"id":i})
        p=base["profile"]
        setup=dict(offsets=[[.192-k%3*.155,.118-k//3*.104,.081 if k%2==0 else -.062]
                            for k in range(9)],bed=[.124,-.092,.082])
        p["setup"]=setup
        failed=call("load",source={"id":i},profile=p)
        assert failed["blocked"] and not failed["survey"]["pass"]
        setup.update(align=True,level=True)
        good=call("load",source={"id":i},profile=p)
        assert good["survey"]["pass"] and not good["blocked"]
        assert good["usage"]==base["usage"] and good["total"]==base["total"]
        output.append(dict(id=i,before=failed["survey"],after=good["survey"]))
    return output

if __name__=="__main__":
    if len(sys.argv)>2:
        writer(Path(sys.argv[2]),sys.argv[3])
    try:
        records=[]
        for phase in ("door","empty","transfer","lock","cooling"):
            with TemporaryDirectory(prefix="axis-test-") as temp:
                subprocess.run([sys.executable,"-B",str(Path(__file__).resolve()),sys.argv[1],temp,phase],
                               check=True,timeout=60)
                records.append(read_and_finish(Path(temp),phase))
        print(json.dumps(dict(recovery=records,calibration=compare()),indent=2))
    finally:
        dll.print_destroy(engine)
