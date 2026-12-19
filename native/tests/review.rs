//! Regression fixtures from the v1.4.4 discrepancy review.
use axis_print_engine::{
    fdm::Job,
    generate::{slice, Profile},
};
const PREFIX: &str = "M109 S210\nM83\nG0 X10 Y10 Z0.2\nG1 X30 E1 F1200\n";
fn sim(code: &str) -> Job {
    Job::simulation(code, &Profile::default()).unwrap()
}

#[test]
fn clearance_includes_prior_island_and_stops_at_z_limit() {
    let mut code = "M109 S210\nM83\nG0 X75 Y99 Z0.2 F1200\n".to_string();
    for i in 1..=15 {
        code += &format!(
            "G0 Z{}\nG1 X{} E0.25\n",
            i as f32 / 5.,
            if i % 2 == 1 { 83 } else { 75 }
        );
    }
    code += "G0 Z5\nG0 X145 Y179\nG0 Z0.2\nT1";
    let job = sim(&code);
    let t = job.steps[job.swaps[0]].start;
    let pos = job.at(t + 0.35 + 0.95 * 0.68 / 2.).2;
    assert!(pos.distance(glam::vec3(79., 99., 5.4)) < 0.001);
    assert_eq!(job.warn_count, 0);
    assert!(!sim(&format!("{PREFIX}T1")).blocked);
    let bad = Job::simulation(&format!("{PREFIX}G0 Z325\nT1"), &Profile::default());
    assert!(bad.err().unwrap().contains("换头避让"));
}

#[test]
fn unsafe_paths_are_preview_only() {
    for cmd in ["G0 X350", "G0 X10 Z0.1", "M888"] {
        let j = sim(&format!("{PREFIX}{cmd}"));
        assert!(j.blocked, "{cmd}");
        assert_eq!(j.stats(j.total)["mode"], "预检未通过");
    }
}

#[test]
fn axis_homing_comments_and_unsupported_pauses() {
    let home = sim(&format!("{PREFIX}G28 X"));
    assert_eq!(home.steps[home.tail.unwrap()].a, glam::vec3(0., 10., 0.2));
    let a = sim(&format!("{PREFIX}G1 X10 (test; 注释) Y25 E1"));
    let b = sim(&format!("{PREFIX}G1 X10 Y25 E1"));
    assert_eq!(a.usage, b.usage);
    assert_eq!(a.steps[a.tail.unwrap()].a, b.steps[b.tail.unwrap()].a);
    for op in ["M600", "M0", "G1 X10 (unfinished", "G1 X10 M600"] {
        let err = Job::simulation(&format!("{PREFIX}{op}"), &Profile::default())
            .err()
            .unwrap();
        assert!(err.contains("第 5 行"));
    }
}

#[test]
fn same_line_different_tessellations() {
    let mut totals = vec![];
    for n in [1, 100, 1000] {
        let mut code = PREFIX.to_string();
        for i in 1..=n {
            code += &format!(
                "G1 X{:.4} E{:.5} F6000\n",
                30. + 100. * i as f64 / n as f64,
                4. / n as f64
            );
        }
        let j = sim(&code);
        totals.push(j.total);
        for pair in j.steps.windows(2) {
            assert!((pair[0].exit - pair[1].entry).abs() < 1e-4);
        }
    }
    assert!(totals.iter().all(|x| (x - totals[0]).abs() < 1e-5));
    let j = sim(&format!("{PREFIX}G1 X40 F6000 E1\nG1 X30 E1"));
    assert_eq!(j.steps[j.tail.unwrap() - 1].entry, 0.);
}

#[test]
fn purge_uses_stock_without_drawing_a_path() {
    for (k, d) in [(0, 1.75_f64), (7, 2.85)] {
        let job = sim(&format!("T{k}\n{PREFIX}G1 E-1\nG1 E1\nG1 E5 F300"));
        let area = std::f64::consts::PI * d * d / 4.;
        assert!((job.deposited[k] - area).abs() < 1e-5);
        assert!((job.usage[k] - 6. * area).abs() < 1e-5);
        let mut budget = job.usage;
        budget[k] = 2. * area;
        let (t, head) = job.exhaustion(budget).unwrap();
        assert_eq!(head, k);
        assert_eq!(job.stats(t)["mode"], "送料");
        assert_eq!(job.stats(t)["flow"], 0.);
    }
}

#[test]
fn missing_caps_and_duplicate_faces_report_bad_edges() {
    let points = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]];
    let mut text = String::new();
    for face in [[0, 1, 3], [0, 2, 3], [1, 2, 3], [0, 1, 3]] {
        for v in face {
            let [x, y, z] = points[v];
            text += &format!("vertex {x} {y} {z}\n");
        }
    }
    let message = slice(text.as_bytes(), &Profile::default()).unwrap_err();
    assert!(message.contains("非流形边 2") && message.contains("开口边 2"));
}

#[test]
fn exhausted_sampling_budget_is_not_a_pass() {
    // Long moves at Z=1 stay inside the printable area and above the bead.
    let j = sim(&format!(
        "{PREFIX}G0 Z1 F12000\n{}",
        "G0 X330\nG0 X0\n".repeat(18500)
    ));
    assert!(!j.blocked);
    assert!(j.incomplete);
    assert_eq!(j.check_status(), "检查不完整");
    assert_eq!(j.info()["blocked"], true);
    assert_eq!(j.stats(j.total)["mode"], "检查不完整");
}

#[test]
fn sweep_checks_heater_and_carriage_away_from_tip() {
    let wall = "M109 S210\nM83\nG0 X60 Y80 Z25 F1200\nG1 X90 E1\nG0 Z30\n";
    // Heater at +5 mm grazes the wall 6 mm away. At 21 mm it clears.
    // A low carriage reaches the wall even when its nozzle is 28 mm away.
    for (y, z, blocked) in [
        (74, 19, true),
        (74, 21, false),
        (52, 6, true),
        (52, 8, false),
        (20, 6, false),
    ] {
        let j = sim(&format!("{wall}G0 X75 Y{y}\nG0 Z{z}"));
        assert_eq!(j.blocked, blocked, "y={y}, z={z}, {:?}", j.warnings);
    }
}

#[test]
fn arc_tangency_and_thermal_barriers() {
    let arc = sim(&format!(
        "{PREFIX}G3 X50 Y10 I10 J0 E1 F3000\nM109 S220\nG1 X60 E1"
    ));
    let chords: Vec<_> = arc.steps.iter().filter(|s| s.line == 5).collect();
    assert!(chords.len() > 8);
    assert!(chords
        .windows(2)
        .all(|p| p[0].exit > 0. && (p[0].exit - p[1].entry).abs() < 1e-5));
    let end = chords.last().unwrap();
    assert_eq!(end.exit, 0.);
    let wait = arc.steps.iter().find(|s| s.line == 6).unwrap();
    assert_eq!(wait.start, end.end);
    assert!((wait.end - wait.start - 10. / 4.8).abs() < 0.001);
    let resume = arc.steps.iter().find(|s| s.line == 7).unwrap();
    assert_eq!(resume.entry, 0.);
    assert_eq!(resume.start, wait.end);
    assert!((arc.temp(0, resume.start)[0] - 220.).abs() < 0.001);
}
