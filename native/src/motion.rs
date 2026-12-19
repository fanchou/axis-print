//! Bounded lookahead for blocks of consecutive G0-G3 moves.
//! All discontinuities and thermal commands end a block.
use super::Step;
use rayon::prelude::*;
pub const ACCEL: f32 = 25000.;
const JUNCTION_DEVIATION: f32 = 0.02;

fn junction_with_dirs(a: &Step, dir1: glam::Vec3, b: &Step, dir2: glam::Vec3) -> f32 {
    if a.mode != b.mode || a.tool != b.tool || a.mode == "回抽" {
        return 0.;
    }
    let cos = dir1.dot(dir2).clamp(-1., 1.);
    let limit = a.speed.min(b.speed);
    if cos >= 0.999999 {
        return limit;
    }
    let s = ((1. + cos) * 0.5).sqrt();
    limit.min((ACCEL * JUNCTION_DEVIATION * s / (1. - s)).sqrt())
}

pub fn plan(steps: &mut [Step], total: &mut f64) {
    let n = steps.len();
    if n == 0 {
        return;
    }
    let two_accel = 2. * ACCEL;
    let inv_two_accel = 1. / two_accel;
    if n >= 8192 {
        let last = n - 1;
        // Pass 0 (parallel): extract compact (jlim, len) so sequential lookahead stays in L1/L2.
        let mut jlim = vec![0f32; n];
        let mut lens = vec![0f32; n];
        jlim.par_iter_mut()
            .zip(lens.par_iter_mut())
            .enumerate()
            .for_each(|(i, (jl, ln))| {
                let a = &steps[i];
                *ln = a.length;
                if i == last {
                    return;
                }
                let b = &steps[i + 1];
                if a.mode != b.mode || a.tool != b.tool || a.mode == "回抽" {
                    return;
                }
                let d1 = a.b - a.a;
                let d2 = b.b - b.a;
                let l1 = d1.length_squared();
                let l2 = d2.length_squared();
                if l1 == 0. || l2 == 0. {
                    return;
                }
                let cos = (d1.dot(d2) * (l1 * l2).sqrt().recip()).clamp(-1., 1.);
                let limit = a.speed.min(b.speed);
                if cos >= 0.999999 {
                    *jl = limit;
                    return;
                }
                let s = ((1. + cos) * 0.5).sqrt();
                *jl = limit.min((ACCEL * JUNCTION_DEVIATION * s / (1. - s)).sqrt());
            });
        // Compact L2-resident sequential forward/backward lookahead (never touches 112B Step).
        let mut entries = vec![0f32; n];
        let mut entry = 0f32;
        for i in 0..last {
            entries[i] = entry;
            entry = jlim[i].min((entry * entry + two_accel * lens[i]).sqrt());
        }
        entries[last] = entry;
        let mut exits = vec![0f32; n];
        let mut exit = 0f32;
        for i in (0..n).rev() {
            exits[i] = exit;
            let e = entries[i].min((exit * exit + two_accel * lens[i]).sqrt());
            entries[i] = e;
            exit = e;
        }
        // Pass 2 (parallel by chunk): compute peak/dt, write entry/exit/speed, collect chunk sums.
        let chunk_sz = (n / rayon::current_num_threads().clamp(1, 32)).max(2048);
        let mut dts = vec![0f64; n];
        let chunk_sums: Vec<f64> = steps
            .par_chunks_mut(chunk_sz)
            .zip(dts.par_chunks_mut(chunk_sz))
            .enumerate()
            .map(|(ci, (sc, dc))| {
                let base = ci * chunk_sz;
                let mut sum = 0.0f64;
                for (k, (s, d_out)) in sc.iter_mut().zip(dc.iter_mut()).enumerate() {
                    let i = base + k;
                    let en = entries[i];
                    let ex = exits[i];
                    s.entry = en;
                    s.exit = ex;
                    let peak = (ACCEL * s.length + 0.5 * (en * en + ex * ex))
                        .sqrt()
                        .min(s.speed);
                    let rise = (peak - en).max(0.);
                    let fall = (peak - ex).max(0.);
                    let dt = f64::from(
                        ((s.length + (rise * rise + fall * fall) * inv_two_accel) / peak)
                            .max(0.000001),
                    );
                    s.speed = peak;
                    *d_out = dt;
                    sum += dt;
                }
                sum
            })
            .collect();
        let base_t = steps[0].start;
        let mut offsets = Vec::with_capacity(chunk_sums.len());
        let mut acc = base_t;
        for sum in chunk_sums {
            offsets.push(acc);
            acc += sum;
        }
        *total = acc;
        // Pass 3 (parallel by chunk): prefix-sum start/end timestamps per chunk.
        steps
            .par_chunks_mut(chunk_sz)
            .zip(dts.par_chunks(chunk_sz))
            .enumerate()
            .for_each(|(ci, (sc, dc))| {
                let mut t = offsets[ci];
                for (s, &dt) in sc.iter_mut().zip(dc.iter()) {
                    s.start = t;
                    t += dt;
                    s.end = t;
                }
            });
        return;
    }
    let mut entry = 0.;
    let mut cur_dir = {
        let d = steps[0].b - steps[0].a;
        let len2 = d.length_squared();
        if len2 > 0. {
            Some(d * len2.sqrt().recip())
        } else {
            None
        }
    };
    let last = n - 1;
    for i in 0..n {
        steps[i].entry = entry;
        let next_dir = if i < last {
            let ns = &steps[i + 1];
            let d = ns.b - ns.a;
            let len2 = d.length_squared();
            if len2 > 0. {
                Some(d * len2.sqrt().recip())
            } else {
                None
            }
        } else {
            None
        };
        let exit_v = if i < last {
            let jv = match (cur_dir, next_dir) {
                (Some(d1), Some(d2)) => junction_with_dirs(&steps[i], d1, &steps[i + 1], d2),
                _ => 0.,
            };
            jv.min((entry * entry + two_accel * steps[i].length).sqrt())
        } else {
            0.
        };
        steps[i].exit = exit_v;
        entry = exit_v;
        cur_dir = next_dir;
    }
    let mut exit = 0.;
    for s in steps.iter_mut().rev() {
        s.exit = exit;
        s.entry = s.entry.min((exit * exit + two_accel * s.length).sqrt());
        exit = s.entry;
    }
    *total = steps[0].start;
    for s in steps {
        let peak = (ACCEL * s.length + 0.5 * (s.entry * s.entry + s.exit * s.exit))
            .sqrt()
            .min(s.speed);
        let rise = (peak - s.entry).max(0.);
        let fall = (peak - s.exit).max(0.);
        let dt = (s.length + (rise * rise + fall * fall) * inv_two_accel) / peak;
        s.speed = peak;
        s.start = *total;
        *total += f64::from(dt.max(0.000001));
        s.end = *total;
    }
}

pub fn sample(s: Step, t: f32, dt: f32) -> (f32, f32) {
    if t <= 0. {
        return (0., s.entry);
    }
    if t >= dt {
        return (1., s.exit);
    }
    let remaining = dt - t;
    let rise = (s.speed - s.entry) / ACCEL;
    let fall = (s.speed - s.exit) / ACCEL;
    let (x, v) = if t < rise {
        (t * (s.entry + 0.5 * ACCEL * t), s.entry + ACCEL * t)
    } else if remaining < fall {
        (
            s.length - remaining * (s.exit + 0.5 * ACCEL * remaining),
            s.exit + ACCEL * remaining,
        )
    } else {
        (s.speed * t - 0.5 * ACCEL * rise * rise, s.speed)
    };
    ((x / s.length).clamp(0., 1.), v)
}
