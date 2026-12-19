"""AXIS Print release probes. Defaults to the v1.4.4 baseline. Python 3 on Windows x64.
Print observations as JSON. Does not connect to a printer or change the build.
"""
import ctypes as c
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from time import perf_counter
import sys

root = Path(__file__).resolve().parents[1]
folder = Path(sys.argv[1]).resolve() if len(sys.argv)>1 else root / "build/AXIS-Print-v1.4.4"
binary = folder / "axis_print_engine.dll"
dll = c.CDLL(str(binary))
ptr = c.c_void_p
dll.print_create.restype = ptr
dll.print_request.argtypes = [ptr, c.c_char_p, ptr]
dll.print_request.restype = ptr
for fn in [dll.print_free, dll.print_destroy]:
    fn.argtypes = [ptr]
    fn.restype = None
engine = dll.print_create()


def call(op, pixels=None, **q):
    msg = json.dumps(dict(op=op, **q)).encode("utf8")
    resp = dll.print_request(engine, msg, pixels)
    try:
        data = json.loads(c.string_at(resp))
    finally:
        dll.print_free(resp)
    if "error" in data:
        raise ValueError(data["error"])
    return data


def load(code):
    return call("load", source={"code": code})


def cases(tmp):
    out = {"engineSha256": hashlib.sha256(binary.read_bytes()).hexdigest()}
    start = "M109 S210\nM83\nG0 X10 Y10 Z0.2\nG1 X30 E1 F1200\n"
    for end in ["", "G1 E5 F300", "M600", "M0", "G0 X350", "G28 X",
                "G1 X10 (test) Y25 E1", "G1 X10 Y25 E1",
                "G0 Z325\nT1", "G0 Z1\nT1"]:
        try:
            info = load(start + end)
            s = call("stats", time=info["programEnd"])
            out[end or "baseline"] = dict(used_mm3=s["used"][0], pos=s["pos"],
                warnings=info["warnings"], swaps=len(info["changes"]),
                final=call("stats", time=info["total"])["mode"])
        except ValueError as err:
            out[end] = str(err)

    for n in [1, 100, 1000]:
        # Same line, total extrusion and feed, subdivided into n segments.
        code = start + "".join(f"G1 X{30+i*100/n:.4f} E{4/n:.5f} F6000\n" for i in range(1,n+1))
        info = load(code)
        out[f"segments_{n}"] = dict(duration_s=info["programEnd"]-load(start)["programEnd"],
            used_mm3=info["usage"][0], warnings=info["count"])

    # A 3 mm wall crosses the real first leg but misses the direct chord.
    wall = "M109 S210\nM83\nG0 X75 Y99 Z0.2 F1200\n"
    wall += "".join(f"G0 Z{i/5}\nG1 X{83 if i%2 else 75} E0.25\n" for i in range(1,16))
    wall += "G0 Z5\nG0 X145 Y179\nG0 Z0.2\nT1\n"
    info = load(wall)
    t0 = info["changes"][0]
    s = call("stats", time=t0 + .35 + .95 * .68 / 2)
    out["dock"] = dict(input=wall, pos=s["pos"], step=s["mode"],
                       warningCount=info["count"], warnings=info["warnings"])
    s = call("stats", time=t0 + 2.05)
    out["empty"] = dict(tool=s["tool"], cycle=s["cycle"])

    # Snapshots are not evidence of execution. Contrast playback with preview.
    info = load(start)
    path = tmp / "preview.json"
    extra = dict(cycleVersion=2, stock=["PLA"]*7 + ["TPU 75A", "PLA"], grams=[0]*9, dry=[0,0])
    call("save", kind="report", time=info["total"], extra=extra, density=[1.24]*9, path=str(path))
    doc = json.loads(path.read_text(encoding="utf8"))
    out["zeroStockReport"] = dict(keys=list(doc), mode=doc["state"]["mode"],
        grams=doc["extra"]["grams"][0], used_mm3=doc["state"]["used"][0],
        status=doc.get("status"), execution=doc.get("execution"))
    pixels = c.create_string_buffer(640*360*4)
    s = call("draw", pixels, time=info["total"], w=640, h=360, camera={}, budget=[0]*9)
    out["zeroStockPlayback"] = dict(empty=s["empty"], mode=s["mode"], used_mm3=s["used"][0])

    if "coverage" in info:
        def play(begin, target, budget):
            return call("draw", pixels, time=target, w=640, h=360, camera={},
                        budget=[budget]*9, execution=True, **{"from":begin})
        # A discontinuous jump must not promote the preview to a completed run.
        jumped=play(info["total"]-1, info["total"], 1000)
        assert not jumped["completed"] and jumped["executedThrough"]==0
        empty=play(0,info["programEnd"],0)
        assert empty["empty"]==0 and not empty["completed"]
        current=empty["executedThrough"]
        while current<info["total"]:
            end=min(current+30,info["total"])
            done=play(current,end,1000)
            assert done["executedThrough"]>current
            current=done["executedThrough"]
        assert done["completed"]
        extra["grams"]=[1000]*9
        states={}
        for case,opts in [("completed", {}), ("fault", {"fault":"堵头"}), ("door", {"door":True})]:
            call("save",kind="report",time=info["total"],extra=extra,density=[1.24]*9,
                 execution=True,path=str(path),**opts)
            saved=json.loads(path.read_text(encoding="utf8"))
            states[case]=saved["status"]
            assert saved["state"]["completed"]==(case=="completed")
        call("save",kind="project",time=info["total"],extra=extra,path=str(tmp/"end.aprint"))
        initial=call("load",open=str(tmp/"end.aprint"))["initialStats"]
        assert not initial["completed"] and initial["executedThrough"]==0
        out["executionCases"]=dict(afterSkip=jumped["mode"],afterReopen=initial["mode"],reports=states)
        if "changer" in initial:
            out["interlocks"]={}
            for gate, phase in [("return",2),("identity",5),("lock",6),("thermal",7)]:
                info=load(start+"T1\nM109 T1 S210\nG1 X50 E1 F1200")
                q=dict(action="arm",gate=gate,door=False)
                assert call("changer",**q)["armed"]["index"]==0
                # The time cursor can reach the end but cannot trigger a drill.
                preview=call("draw",pixels,w=640,h=360,time=info["total"],camera={})
                assert preview["changer"]["armed"] and not preview["completed"]
                actual=play(0,60,1000)
                assert actual["cycle"]["phase"]==phase
                held=actual["changer"]["hold"]
                assert held["gate"]==gate and not held["signalOk"]
                assert actual["used"][1]==0 and not actual["completed"]
                repeated=play(0,60,1000)
                assert repeated["time"]==actual["time"] and repeated["used"]==actual["used"]
                current=actual["time"]
                def report_at(t):
                    call("save",kind="report",time=t,extra=extra,density=[1.24]*9,
                         execution=True,path=str(path))
                    return json.loads(path.read_text(encoding="utf8"))
                held_report=report_at(info["total"])
                assert held_report["status"]=="联锁暂停"
                assert held_report["execution"]["changer"]["hold"]["gate"]==gate
                assert held_report["execution"]["through"]==current
                assert call("changer",action="retry",door=False)["hold"]["attempts"]==1
                assert call("changer",action="restore",door=False)["hold"]["signalOk"]
                assert play(current,current+5,1000)["time"]==current
                assert call("changer",action="retry",door=False)["hold"] is None
                while current<info["total"]:
                    step=play(current,min(info["total"],current+45),1000)
                    assert step["time"]>current
                    current=step["time"]
                recovered=report_at(current)
                assert recovered["status"]=="仿真完成"
                assert recovered["execution"]["usedMm3"]==info["usage"]
                assert recovered["execution"]["changer"]["last"]["attempts"]==2
                out["interlocks"][gate]=dict(hold=held,position=actual["pos"],
                    paused=held_report["status"],recovered=recovered["status"])
        bad=load(start+"G0 X350")
        assert not play(0,bad["programEnd"],1000)["execution"]

    # With no top/bottom facets even an open box can produce closed XY contours.
    pts = [(0,0), (12,0), (12,12), (0,12), (0,0)]
    mesh = ["solid box"]
    for a,b in zip(pts,pts[1:]):
        x,y = a
        u,v = b
        for tri in [((x,y,0),(u,v,0),(u,v,1)), ((x,y,0),(u,v,1),(x,y,1))]:
            mesh.extend(["facet normal 0 0 0", "outer loop"])
            mesh.extend("vertex %s %s %s" % pt for pt in tri)
            mesh.extend(["endloop", "endfacet"])
    path = tmp / "open.stl"
    path.write_text("\n".join(mesh + ["endsolid box"]), encoding="ascii")
    try:
        info = call("load", open=str(path))
        out["openSTL"] = dict(layers=info["layers"], warnings=info["warnings"][:3],
                              count=info["count"], span=info["span"])
    except ValueError as err:
        out["openSTL"] = str(err)
    if "executionCases" in out:
        assert abs(out["dock"]["pos"][2]-5.4)<1e-4 and not out["dock"]["warnings"]
        assert "第 6 行" in out["G0 Z325\nT1"] and out["G0 Z1\nT1"]["swaps"]==1
        assert out["G0 X350"]["final"]=="预检未通过"
        assert out["G28 X"]["pos"]==[0,*out["baseline"]["pos"][1:]]
        assert out["G1 X10 (test) Y25 E1"]==out["G1 X10 Y25 E1"]
        assert all("第 5 行" in out[k] for k in ["M0","M600"])
        assert abs(out["G1 E5 F300"]["used_mm3"]-6*out["baseline"]["used_mm3"])<1e-5
        assert out["zeroStockReport"]["status"]=="预览"
        assert not any(out["zeroStockReport"]["execution"]["usedMm3"])
        assert "开口边 8" in out["openSTL"]
        times=[out[f"segments_{n}"]["duration_s"] for n in (1,100,1000)]
        assert max(times)-min(times)<1e-5
        out["examples"]={}
        for project in sorted((folder/"examples").glob("*.aprint")):
            info=call("load",open=str(project))
            state=info["initialStats"]
            assert state["mode"]=="预览结束" and not state["completed"]
            assert state["executedThrough"]==0 and not any(state["executedUsed"])
            out["examples"][project.name]=state["mode"]
    return out


def draw_bench():
    # Time only synchronous Rust calls, excluding Flutter, the event loop and display.
    info = call("load", source={"id":7})
    measures = []
    for w,h,fast in [(1024,576,True), (2560,1440,False)]:
        pixels = c.create_string_buffer(w*h*4)
        samples = []
        for i in range(66):
            factor = 1.2 ** (15 - abs(i%30-15))
            begin = perf_counter()
            call("draw", pixels, w=w, h=h, time=info["total"],
                 camera=dict(view=4, zoom=min(15,factor), fast=fast, pixels=576))
            samples.append(round((perf_counter()-begin)*1000,2))
        hot = sorted(samples[6:])
        measures.append(dict(size=[w,h], fast=fast, segments=info["segments"],
            first_ms=samples[0], median_ms=(hot[29]+hot[30])/2, p95_ms=hot[56],
            maximum_ms=hot[-1], measured_frames=len(hot)))
    return measures


if __name__ == '__main__':
    try:
        with TemporaryDirectory() as work:
            observations = cases(Path(work))
            observations["render"] = draw_bench()
            print(json.dumps(observations, indent=2))
    finally:
        dll.print_destroy(engine)

