//! Record one uncut chamber pass through an actual job. Requires ffmpeg.
use axis_print_engine::{
    fdm::Job,
    generate::{preset, sample},
    render::{Renderer, View},
};
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn main() {
    let p = preset(4);
    let job = Job::simulation(&sample(4, &p).unwrap(), &p).unwrap();
    let mut gpu = Renderer::new().unwrap();
    let start = job.steps[job.swaps[40]].start;
    let full = std::env::args().nth(2).as_deref() == Some("--machine");
    let view = if full {
        View {
            view: 1,
            yaw: 0.27,
            pitch: 0.07,
            zoom: 1.78,
            dy: 0.006,
            ..View::default()
        }
    } else {
        View::default()
    };
    let dst = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "../preview/chamber.mp4".into());
    let mut encoder = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-n",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            "1280x720",
            "-r",
            "30",
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            &dst,
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = encoder.stdin.take().unwrap();
    let mut pixels = vec![0; 1280 * 720 * 4];
    let mut phases = [0; 9];
    for frame in 0..240 {
        let t = start - 1. + frame as f64 / 30.;
        let i = job.at(t).0;
        if let Some(c) = job.exchange_at(i) {
            if c.index == 40 {
                phases[c.phase] += 1;
            }
        }
        gpu.draw(&job, t, &view, 1280, 720, &mut pixels).unwrap();
        pipe.write_all(&pixels).unwrap();
    }
    drop(pipe);
    assert!(encoder.wait().unwrap().success());
    assert!(phases.iter().all(|&x| x > 0));
    println!("Recorded {dst} --- frames per phase {phases:?}");
}
