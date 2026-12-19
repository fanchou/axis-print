use axis_print_engine::{fdm::Job, generate::*, render::*};
fn main() {
    let p = Profile::default();
    let job = Job::simulation(&sample(2, &p).unwrap(), &p).unwrap();
    let mut r = Renderer::new().unwrap();
    let start = job.steps[job.swaps[3]].start;
    for (id, pitch, dt) in [
        ("front-print", 0., -1.),
        ("front-transfer", 0., 2.88),
        ("front-lock", 0., 1.6),
        ("front-end", 0., job.total - start),
        ("inner", 0.16, -1.),
        ("inner-full", 0.16, 2.88),
        ("front-oblique", 0.6, -1.),
        ("fascia", 0., 2.88),
        ("side", 0.21, 1.53),
        ("raised", 0., -1.),
        ("transfer1", 0.92, 2.88),
        ("transfer2", 0.82, 2.88),
        ("release", 1.08, 1.6),
        ("return", 1.08, 4.95),
    ] {
        let v = View {
            view: if id.starts_with("front") { 0 } else { 5 },
            pitch,
            rack_inside: id.starts_with("inner"),
            yaw: if id.starts_with("inner") {
                std::f32::consts::PI
            } else if id == "front-oblique" {
                0.62
            } else if id == "side" {
                0.94
            } else if pitch > 0. {
                0.08
            } else {
                0.
            },
            rack_open: pitch > 0.6,
            ..Default::default()
        };
        let mut b = vec![0; 1024 * 720 * 4];
        r.draw(&job, start + dt, &v, 1024, 720, &mut b).unwrap();
        for p in b.chunks_exact_mut(4) {
            p.swap(0, 2)
        }
        std::fs::write(format!("../preview/{id}.rgba"), b).unwrap();
    }
}
