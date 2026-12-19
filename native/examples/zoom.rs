use axis_print_engine::{
    fdm::Job,
    generate::{sample, Profile},
    render::{Renderer, View},
};
fn main() {
    let p = Profile::default();
    let j = Job::parse(&sample(0, &p).unwrap(), &p).unwrap();
    let mut r = Renderer::new().unwrap();
    for (w, h) in [(1216, 744), (1856, 1134), (3456, 1312)] {
        let mut b = vec![0; w * h * 4];
        for view in [0, 1, 2, 4] {
            let mut times = vec![];
            let mut last = 0;
            for k in 0..33 {
                let v = View {
                    view,
                    zoom: 15f32.powf((16. - (k as f32 - 16.).abs()) / 16.),
                    ..View::default()
                };
                let start = std::time::Instant::now();
                r.draw(
                    &j,
                    j.total * (0.70 + k as f64 * 0.001),
                    &v,
                    w as u32,
                    h as u32,
                    &mut b,
                )
                .unwrap();
                let ms = start.elapsed().as_micros() / 100;
                if k > 0 {
                    times.push(ms)
                }
                let id = b
                    .iter()
                    .step_by(1237)
                    .fold(0u64, |acc, &p| acc.wrapping_mul(31) + p as u64);
                assert_ne!(id, last, "unchanged frame at {k}");
                last = id;
            }
            times.sort_unstable();
            println!(
                "{w}x{h} view {view} median {:.1}ms max {:.1}ms",
                times[16] as f32 / 10.,
                times[31] as f32 / 10.
            );
        }
    }
}
