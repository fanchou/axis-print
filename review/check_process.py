"""Run the STL process comparisons against a packaged Windows engine."""
import hashlib
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

if len(sys.argv) == 1:
    sys.argv.append(str(Path(__file__).resolve().parents[1] / "build/AXIS-Print-v1.8.0"))
from check_release import binary, call, dll, engine, folder


def model(name, support, retract=0, fan=80):
    job = call("load", open=str(folder / "examples" / (name + ".stl")),
               stock=["PLA"] * 9,
               profile=dict(height=.2, support=support, retract=retract, fan=fan))
    assert not job["blocked"], name
    q = job["quality"]
    return dict(warnings=job["count"], seconds=job["total"], segments=job["segments"],
                volume=job["usage"][0], support=q["support"][0],
                paths=q["supportSegments"], supportSeconds=q["supportSeconds"],
                peaks=q["peaks"], counts=q["counts"], outside=q["outside"])


def round_trip(tmp):
    stock = ["PETG"] + ["PLA"] * 6 + ["TPU 75A", "PLA"]
    job = call("load", open=str(folder / "examples/bridge.stl"), stock=stock,
               profile=dict(height=.2, support=True, retract=.8, fan=65))
    extra = dict(stock=stock, grams=[1000]*9, dry=[0,0], cycleVersion=1)
    project, report, code = tmp / "part.aprint", tmp / "part.json", tmp / "part.gcode"
    for path, kind in [(project, "project"), (report, "report"), (code, "code")]:
        call("save", path=str(path), kind=kind, extra=extra, time=job["total"])
    saved = json.loads(report.read_text(encoding="utf8"))
    assert saved["info"]["quality"] == job["quality"]
    reopened = call("load", open=str(project))
    assert reopened["extra"]["stock"] == stock and reopened["profile"] == job["profile"]
    assert reopened["initialStats"]["executedThrough"] == 0
    program = code.read_text(encoding="utf8")
    assert ";TYPE:Support" in program and "G1 E-0.8" in program
    imported = call("load", open=str(code), stock=stock, profile=job["profile"])
    for copy in (reopened, imported):
        for key in ("total", "usage", "segments", "quality"):
            assert copy[key] == job[key], key
    # Interrupt at the last support extrusion, unload the STL and recover.
    import ctypes
    pixels = ctypes.create_string_buffer(320 * 180 * 4)
    budget = [1000000 / 1.27] * 9

    def advance(t, end):
        while t < end:
            frame = call("draw", pixels, w=320, h=180, camera={}, execution=True,
                         time=min(t+40, end), budget=budget, **{"from": t})
            assert frame["executedThrough"] > t
            t = frame["executedThrough"]
        return frame

    call("load", open=str(project))
    stop = advance(0, job["quality"]["supportEnd"])
    assert stop["support"] and not stop["completed"]
    call("checkpoint", dir=str(tmp), extra=extra, door=False, fault="")
    call("load", source={"code": "M109 S215\nM83\nG0 X20 Y20 Z0.2\nG1 X25 E1 F1200"})
    recovered = call("recover", dir=str(tmp))
    assert recovered["quality"] == job["quality"]
    for key in ("executedThrough", "executedUsed", "support", "line", "metric"):
        assert recovered["initialStats"][key] == stop[key], key
    final = advance(stop["executedThrough"], job["total"])
    assert final["completed"] and final["executedUsed"] == job["usage"]
    assert call("checkpoint", dir=str(tmp))["finished"]
    return dict(stock=stock[0], segments=job["segments"], project=True,
                recoveredAt=stop["line"], completed=final["completed"],
                report=True, gcode=True, retractions=program.count("G1 E-0.8"))


def checks():
    result = {"engineSha256": hashlib.sha256(binary.read_bytes()).hexdigest()}
    for name in ("bridge", "cantilever", "four-post", "straight-wall"):
        base = model(name, False)
        supported = model(name, True)
        retract = model(name, True, .8)
        assert abs(supported["volume"] - base["volume"] - supported["support"]) < 1e-4
        assert supported["volume"] == retract["volume"]
        assert supported["warnings"] == retract["warnings"] == 0
        if name == "straight-wall":
            assert base == supported and supported["paths"] == 0
        else:
            assert base["warnings"] and supported["paths"]
            assert base["seconds"] < supported["seconds"] < retract["seconds"]
            assert supported["peaks"][2] > retract["peaks"][2]
        result[name] = dict(base=base, supported=supported, retract=retract)
    off = model("bridge", True, .8, 0)
    on = model("bridge", True, .8, 100)
    assert off["peaks"][0] > on["peaks"][0]
    assert off["volume"] == on["volume"]
    abs_q = call("material", stock=["ABS"] + ["PLA"] * 8)
    assert abs_q["outside"] > on["outside"]
    assert abs_q["peaks"][1] > on["peaks"][1]
    assert call("material", stock=["PLA"] * 9)["peaks"] == on["peaks"]
    result["fan"] = dict(off=off["peaks"], full=on["peaks"], fullABS=abs_q["peaks"])
    with TemporaryDirectory(prefix='axis-process-') as tmp:
        result['roundTrip'] = round_trip(Path(tmp))
    return result


if __name__ == "__main__":
    try:
        print(json.dumps(checks(), indent=2))
    finally:
        dll.print_destroy(engine)

