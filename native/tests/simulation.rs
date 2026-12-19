use axis_print_engine::{fdm::Job, generate::*};
use std::f64::consts::PI;
fn run(s: &str) -> Job {
    Job::parse(s, &Profile::default()).unwrap()
}
#[test]
fn nine_heads() {
    let p = Profile {
        nine: true,
        ..Default::default()
    };
    for id in 0..4 {
        let j = Job::parse(&sample(id, &p).unwrap(), &p).unwrap();
        assert!(j
            .steps
            .windows(2)
            .all(|a| a[0].end == a[1].start && a[0].b == a[1].a));
        assert_eq!(j.warn_count, 0, "{:?}", j.warnings.first());
        if id == 2 {
            assert!(j.usage.iter().all(|x| *x > 0.));
            assert_eq!(j.swaps.len(), 8)
        }
        assert!((j.at(j.total).1 - 1.).abs() < 1e-5);
    }
}
#[test]
fn thermal_and_dock() {
    let j = run(include_str!("../../examples/dual.gcode"));
    assert_eq!(j.layers.len(), 2);
    assert_eq!(j.swaps.len(), 1);
    let i = j.swaps[0];
    let s = &j.steps[i..i + 9];
    assert_eq!(j.temp(1, s[0].start)[0], 215.);
    assert!((s[8].end - s[0].start - 6.).abs() < 1e-5);
    assert!((s[5].end - s[3].start - 2.05).abs() < 1e-5);
    assert_eq!(s[0].a, s[8].b);
    assert_eq!(j.warn_count, 0);
    assert_eq!(j.stats(j.total)["tool"], 1);
    assert_eq!(j.stats(0.)["tool"], 0);
}
#[test]
fn diameter() {
    let s = "T7\nG0Z0.2\nG1 X40 E1";
    let j = run(s);
    let p = Profile {
        nine: true,
        ..Default::default()
    };
    let b = Job::parse(s, &p).unwrap();
    assert!((j.usage[7] / b.usage[7] - (2.85f64 / 1.75).powi(2)).abs() < 1e-6);
}
#[test]
fn extrusion_modes_and_debt() {
    let j = run("M82\nG0 Z0.2\nG1 X10 E1\nG92 E0\nM83\nG1 E-1\nG91\nG1 X5 E1\nG1 Y10 E1");
    assert!((j.usage[0] - 2. * PI * 0.875 * 0.875).abs() < 0.0001);
    assert_eq!(j.at(j.total).2.x, 15.);
    assert_eq!(j.at(j.total).2.y, 10.);
    let i = j.steps.len() - 1;
    let mid = (j.steps[i].start + j.total) * 0.5;
    assert!((j.at(mid).1 - 0.5).abs() < 1e-5);
}
#[test]
fn limits() {
    let j = run("M104 S390\nG1 X340 Z1 E120 F96000");
    assert!(j.warn_count >= 5);
    assert_eq!(j.temp(0, 0.)[1], 350.);
    let s = j.steps[0];
    assert!(s.speed * s.volume / s.a.distance(s.b) <= 40.001);
    for s in ["G2 X20", "T9", "G1 Z0.2", "G20\nG1 X1 E1", "G1 Xbad E1"] {
        assert!(Job::parse(s, &Profile::default()).is_err())
    }
}
#[test]
fn slice_ascii_binary() {
    let v = [[0f32, 0., 0.], [10., 0., 0.], [0., 10., 0.], [0., 0., 3.]];
    let mut ascii = String::from("solid tetra\n");
    let mut bytes = vec![0; 80];
    bytes.extend(4u32.to_le_bytes());
    for f in [[0, 1, 2], [0, 1, 3], [1, 2, 3], [0, 2, 3]] {
        bytes.extend([0; 12]);
        for i in f {
            let [x, y, z] = v[i];
            ascii += &format!("vertex {x} {y} {z}\n");
            for val in v[i] {
                bytes.extend(val.to_le_bytes())
            }
        }
        bytes.extend([0; 2]);
    }
    let p = Profile::default();
    let a = slice(ascii.as_bytes(), &p).unwrap();
    assert_eq!(a, slice(&bytes, &p).unwrap());
    assert_eq!(run(&a).layers.len(), 13);
    assert!(slice(b"bad", &p).is_err());
}
#[test]
fn arc_modes() {
    let j = run("G0 X60 Y50 Z0.2\nM83\nG3 X50 Y60 I-10 J0 E1\nG2 X60 Y50 R10 E1\nG2 I-10 J0 E4");
    assert_eq!(j.layers.len(), 1);
    assert_eq!(j.steps.last().unwrap().line, 5);
    assert!((j.usage[0] - 6. * PI * 0.875f64.powi(2)).abs() < 0.00001);
    assert!(j.steps.len() > 72);
    assert!((j.span[1].x - 60.).abs() < 0.001);
    assert!((j.span[0].x - 40.).abs() < 0.025);
    assert!(Job::parse("G3 X100 Y50 R1 E1", &Profile::default()).is_err());
}
#[test]
fn ffi_round_trip() {
    use axis_print_engine::{print_create, print_destroy, print_free, print_request};
    use serde_json::{json, Value};
    use std::ffi::{CStr, CString};
    let ptr = print_create();
    let call = |v: Value| unsafe {
        let req = CString::new(v.to_string()).unwrap();
        let s = print_request(ptr, req.as_ptr(), std::ptr::null_mut());
        let reply: Value = serde_json::from_slice(CStr::from_ptr(s).to_bytes()).unwrap();
        print_free(s);
        reply
    };
    let path = std::env::temp_dir().join(format!("axis-check-{}.aprint", std::process::id()));
    let first = call(
        json!({"op":"load","name":"双色","source":{"code":include_str!("../../examples/dual.gcode")}}),
    );
    assert_eq!(first["layers"], 2);
    let a = call(json!({"layer":2}));
    let t = a["time"].as_f64().unwrap();
    assert_eq!(
        call(json!({"op":"save","time":t,"path":path,"extra":{"dry":[45,0]}}))["saved"],
        true
    );
    assert!(call(json!({"op":"load","source":{"code":"G20"}}))["error"].is_string());
    assert_eq!(call(json!({"time":t})), a);
    let restored = call(json!({"op":"load","open":path}));
    assert_eq!(restored["initial"], t);
    assert_eq!(restored["extra"]["dry"][0], 45);
    assert_eq!(restored["name"], "双色");
    assert_eq!(call(json!({"time":t})), a);
    std::fs::remove_file(path).unwrap();
    let snapshot = restored["snapshot"].clone();
    let rebuilt = call(
        json!({"op":"load","snapshot":snapshot,"time":t,"profile":restored["profile"],"rebuild":true}),
    );
    assert_eq!(rebuilt["initialStats"], a);
    unsafe { print_destroy(ptr) };
}
#[test]
fn inspect_geometry() {
    let j=run("M109 S220\nG0 X10 Y10 Z0.24\nG1 X80 E3\nG0 X43 Y8 Z0.10\nG0 Y15\nG0 X20 Y40 Z0.48\nG1 X80 E5");
    assert!(j.steps.iter().any(|s| s.risk && s.line == 5));
    assert!(j.steps.iter().any(|s| s.risk && s.line == 7));
}
#[test]
fn apple_completes_with_three_tools() {
    let p = Profile {
        height: 0.16,
        ..Profile::default()
    };
    let j = Job::parse(&sample(4, &p).unwrap(), &p).unwrap();
    assert_eq!(j.layers.len(), 713);
    assert_eq!(j.warn_count, 0, "{:?}", j.warnings.first());
    assert!(j.swaps.len() > 2);
    for (i, amount) in j.usage.iter().enumerate() {
        assert_eq!(*amount > 0., [0, 2, 6].contains(&i));
    }
    assert_eq!(j.stats(j.total)["layer"], 713);
    assert_eq!(j.stats(j.total)["tool"], 2);
    assert!(j
        .steps
        .windows(2)
        .all(|s| s[0].b == s[1].a && s[0].end == s[1].start));
}
