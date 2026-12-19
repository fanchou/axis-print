//! Opt-in image regression test. Run on a wgpu-capable Windows machine.
use axis_print_engine::{
    fdm::Job,
    generate::Profile,
    render::{Renderer, View},
};

#[test]
#[ignore = "requires wgpu offscreen rendering"]
fn plate_border_is_continuous_during_orbit_and_zoom() {
    let job = Job::simulation(
        "M109 S210\nG0 X10 Y10 Z0.2\nG1 X20 E1 F1200",
        &Profile::default(),
    )
    .unwrap();
    let mut renderer = Renderer::new().unwrap();
    let (w, h) = (896u32, 450u32);
    let mut frame = vec![0; (w * h * 4) as usize];
    for pitch in [0.16f32, 0.21, 0.36] {
        for i in 0..24 {
            let yaw = 0.35 + i as f32 * 0.007;
            let zoom = 0.88 + i as f32 * 0.012;
            let view = View {
                view: 3,
                yaw,
                pitch,
                zoom,
                pixels: h as f32,
                fast: i % 2 == 0,
                ..View::default()
            };
            renderer.draw(&job, 0., &view, w, h, &mut frame).unwrap();
            // Project the empty bed in view 3. Stay away from corner pixels
            // and check three vertically adjacent pixels to allow for rounding.
            for y in [-156., 156.] {
                let mut hits = 0;
                for x in -145..=145 {
                    let x = x as f32;
                    let along = yaw.sin() * x - yaw.cos() * y;
                    let scale = h as f32 * 0.5
                        / 0.251f32.tan()
                        / (440. * 1.95 / zoom - along * pitch.cos());
                    let u = (w as f32 * 0.5 + (yaw.cos() * x + yaw.sin() * y) * scale) as usize;
                    let v = (h as f32 * 0.5 + pitch.sin() * along * scale) as usize;
                    // The unmarked bed has much less red-blue separation.
                    if (v - 1..=v + 1).any(|row| {
                        let p = 4 * (row * w as usize + u);
                        frame[p].saturating_sub(frame[p + 2]) >= 32
                    }) {
                        hits += 1;
                    }
                }
                assert!(
                    hits >= 288,
                    "{hits}/291 samples at yaw={yaw}, pitch={pitch}, zoom={zoom}, y={y}"
                );
            }
        }
    }
}
