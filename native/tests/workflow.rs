use axis_print_engine::{
    fdm::{Job, END_PHASES, PHASES},
    generate::*,
};
use std::f32::consts::TAU;

fn verify(j: &Job) {
    let tail = j.tail.unwrap();
    assert_eq!(j.steps.len() - tail, 5);
    assert!(j
        .steps
        .windows(2)
        .all(|s| s[0].end == s[1].start && s[0].b == s[1].a));
    for (index, &first) in j.swaps.iter().enumerate() {
        let begin = j.steps[first].start;
        assert!((j.swap_end(index) - begin - 6.).abs() < 1e-7);
        assert_eq!(j.steps[first].a, j.steps[first + 8].b);
        for (k, &phase) in PHASES.iter().enumerate() {
            let s = j.steps[first + k];
            assert_eq!(s.mode, phase);
            let exchange = j.exchange_at(first + k).unwrap();
            assert_eq!(exchange.index, index);
            assert_eq!(exchange.empty(), (3..6).contains(&k));
            assert_ne!(exchange.from, exchange.to);
            assert_eq!(s.tool, if k < 6 { exchange.from } else { exchange.to });
            assert_eq!(s.volume, 0.);
            let (i, f, _, _) = j.at((s.start + s.end) * 0.5);
            assert_eq!(i, first + k);
            assert!((f - 0.5).abs() < 0.0001);
        }
    }
    for (k, step) in j.steps[tail..].iter().enumerate() {
        assert_eq!(step.mode, END_PHASES[k]);
        assert_eq!(step.volume, 0.);
        let stats = j.stats(step.start);
        assert_eq!(stats["cycle"]["kind"], "finish");
        assert_eq!(stats["cycle"]["phase"], k);
        assert_eq!(stats["changes"], j.swaps.len());
        assert_eq!(stats["flow"], 0.);
    }
    let done = j.stats(j.total);
    assert_eq!(
        done["mode"],
        if j.blocked || j.incomplete {
            j.check_status()
        } else {
            "预览结束"
        }
    );
    assert_eq!(done["fan"], 0.);
    assert_eq!(done["layer"], j.layers.len());
    assert_eq!(j.used(tail, 0.), j.usage);
    assert!(j.exhaustion(j.usage).is_none());
    for n in 0..11 {
        let [v, target] = j.temp(n, j.total);
        assert_eq!(target, 0.);
        assert!(
            v <= match n {
                9 => 40.001,
                10 => 35.001,
                _ => 50.001,
            }
        );
        if n < 9 && j.usage[n] > 0. {
            let mut budget = j.usage;
            budget[n] *= 0.345;
            let (t, tool) = j.exhaustion(budget).unwrap();
            assert_eq!(tool, n);
            let (i, f, _, _) = j.at(t);
            assert!((j.used(i, f)[n] - budget[n]).abs() < 0.0001);
        }
    }
}
#[test]
fn complete_samples() {
    for id in 0..SAMPLE_COUNT {
        let p = preset(id);
        let j = Job::simulation(&sample(id, &p).unwrap(), &p).unwrap();
        let n = j.usage.iter().filter(|&&v| v > 0.).count();
        assert_eq!(n, [2, 2, 9, 2, 3, 3, 4, 2, 3, 3, 9, 9][id], "heads in {id}");
        assert!(
            j.span[0].min_element() >= -0.0001
                && j.span[1].x <= 330.
                && j.span[1].y <= 320.
                && j.span[1].z <= 325.
        );
        assert!(j
            .steps
            .iter()
            .all(|s| s.start < s.end && s.a.is_finite() && s.b.is_finite()));
        if id == 11 {
            assert!(j.swaps.len() > 1000);
        }
        if id == 7 {
            assert!(j.steps.len() > 600000);
        }
        assert_eq!(j.warn_count, 0);
        verify(&j);
    }
}
#[test]
fn external_programs() {
    for code in [
        include_str!("../../examples/arcs.gcode"),
        include_str!("../../examples/dual.gcode"),
        include_str!("../../examples/inspection.gcode"),
    ] {
        let j = Job::simulation(code, &Profile::default()).unwrap();
        verify(&j);
        assert_eq!(j.code.join("\n").trim(), code.replace("\r\n", "\n").trim());
    }
}

#[test]
fn twisted_gear_stl() {
    gear_layers::<144>();
    gear_layers::<288>();
}

fn gear_layers<const N: usize>() {
    const M: usize = 48;
    let mut bytes = vec![0u8; 80];
    bytes.extend_from_slice(&((2 * N * (M + 1)) as u32).to_le_bytes());
    let point = |k: usize, i: usize| {
        let a = (i % N) as f32 * TAU / N as f32;
        let r = 30. + 2. * (a * 18.).cos();
        let t = a + k as f32 * 0.006;
        [t.cos() * r, t.sin() * r, k as f32]
    };
    let mut tri = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
        bytes.extend_from_slice(&[0u8; 12]);
        for x in [a, b, c].into_iter().flatten() {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
    };
    for i in 0..N {
        tri([0.; 3], point(0, i + 1), point(0, i));
        tri([0., 0., M as f32], point(M, i), point(M, i + 1));
        for k in 0..M {
            tri(point(k, i), point(k, i + 1), point(k + 1, i + 1));
            tri(point(k, i), point(k + 1, i + 1), point(k + 1, i));
        }
    }
    let p = Profile {
        fill: 25.,
        height: 0.2,
        ..Default::default()
    };
    let code = slice(&bytes, &p).unwrap();
    let j = Job::simulation(&code, &p).unwrap();
    assert_eq!(j.layers.len(), 240);
    let mut counts = [0usize; 240];
    for step in j.steps.iter().filter(|s| s.volume > 0.) {
        counts[step.layer - 1] += 1;
    }
    // Every layer still crosses two triangles per side, before adding infill.
    assert!(counts.iter().all(|&n| n >= 2 * N));
    let travels = j.steps.iter().filter(|s| s.mode == "空移").count();
    eprintln!(
        "gear N={N}: total={} deposited={} travel={} min-layer={}",
        j.steps.len(),
        counts.iter().sum::<usize>(),
        travels,
        counts.iter().min().unwrap()
    );
    assert!(travels < N * 240);
    if N == 288 {
        assert!(j.steps.len() > 100000);
    }
    verify(&j);
}
#[test]
fn no_unsafe_park_at_max_z() {
    let j = Job::simulation("M109 S200\nG0 Z325\nG1 X20 E1", &Profile::default()).unwrap();
    let n = j.tail.unwrap();
    assert_eq!(j.steps[n].a, j.steps.last().unwrap().b);
    assert!(j.warnings.iter().any(|(_, t)| t.contains("剩余 Z")));
}
