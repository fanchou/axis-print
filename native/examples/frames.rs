use axis_print_engine::{fdm::Job, generate::*, render::*};
fn main() {
    let p = Profile::default();
    let j = Job::parse(&sample(0, &p).unwrap(), &p).unwrap();
    println!(
        "{} {} {} {} {:?}",
        j.steps.len(),
        j.layers.len(),
        j.total,
        j.warn_count,
        j.warnings.first()
    );
    let mut r = Renderer::new().unwrap();
    for (view, yaw, pitch) in [
        (0, 0., 0.),
        (1, 0.38, 0.21),
        (2, 0.48, 0.24),
        (3, 0., 1.57),
        (4, 0.5, 0.5),
        (5, 0.14, 0.12),
        (6, 0.62, 0.54),
    ] {
        let v = View {
            view,
            yaw,
            pitch,
            ..View::default()
        };
        let mut b = vec![0; 1024 * 720 * 4];
        let start = std::time::Instant::now();
        r.draw(&j, j.total * 0.728, &v, 1024, 720, &mut b).unwrap();
        println!("{view} {:?}", start.elapsed());
        for p in b.chunks_exact_mut(4) {
            p.swap(0, 2)
        }
        std::fs::write(format!("../preview/{view}.rgba"), b).unwrap();
    }

    for (name, id, view, pitch, zoom, single) in [
        ("apple", 4, 4, 0.25, 1.19, false),
        ("gear", 1, 4, 0.56, 1., false),
        ("tower", 2, 4, 0.39, 1., false),
        ("bellows", 3, 4, 0.51, 1., false),
        ("close", 0, 2, 0.19, 3.7, false),
        ("single", 0, 4, 0.75, 1., true),
        ("full", 0, 1, 0.084, 1., false),
    ] {
        let mut p = p.clone();
        if id == 4 {
            p.colors[0] = 0xed2030;
            p.colors[6] = 0x94522a;
            p.colors[2] = 0x8cda30;
            p.height = 0.16;
        }
        let j = Job::parse(&sample(id, &p).unwrap(), &p).unwrap();
        if id == 4 {
            let mut failures = std::collections::BTreeMap::new();
            for step in j.steps.iter().filter(|s| s.risk) {
                *failures.entry((step.layer, step.tool)).or_insert(0) += 1;
            }
            println!(
                "failed layers {:?}",
                failures.iter().take(8).collect::<Vec<_>>()
            );
            println!(
                "apple: {} steps, {} layers, {:.2} s, {} warnings {:?}, {} switches",
                j.steps.len(),
                j.layers.len(),
                j.total,
                j.warn_count,
                j.warnings.first(),
                j.swaps.len()
            );
        }
        r.clear();
        let v = View {
            view,
            yaw: 0.4,
            pitch,
            zoom,
            single,
            ..View::default()
        };
        let mut b = vec![0; 1024 * 720 * 4];
        r.draw(
            &j,
            j.total * if view == 4 { 1. } else { 0.728 },
            &v,
            1024,
            720,
            &mut b,
        )
        .unwrap();
        for p in b.chunks_exact_mut(4) {
            p.swap(0, 2)
        }
        std::fs::write(format!("../preview/{name}.rgba"), b).unwrap();
    }
}
