//! Comparative process screening, not a material certification or a stress solver.
//! A deposited line exchanges heat with the previous surface and chamber.
//! The coefficients are simulator assumptions, not calibrated material constants.
use crate::fdm::{Job, Step, PHASES};
use rayon::prelude::*;
use serde_json::{json, Value};

#[derive(Clone, Copy)]
struct Material {
    lo: f32,
    hi: f32,
    bed: f32,
    cooling: f32,
    shrink: f32,
    ooze: f32,
}
fn material(name: &str) -> Material {
    let (lo, hi, bed, cooling, shrink, ooze) = match name {
        "PETG" => (230., 260., 70., 0.87, 0.42, 1.35),
        "ABS" => (240., 280., 95., 1.0, 1.05, 0.78),
        "ASA" => (240., 280., 95., 0.98, 0.98, 0.84),
        "PC" => (260., 280., 105., 0.89, 1.1, 0.8),
        "PA-CF" => (260., 300., 85., 0.85, 0.65, 1.15),
        "PVA" => (190., 220., 50., 1., 0.32, 1.18),
        "TPU" | "TPU 75A" => (220., 240., 45., 0.78, 0.24, 1.48),
        _ => (190., 230., 55., 1., 0.30, 0.85),
    };
    Material {
        lo,
        hi,
        bed,
        cooling,
        shrink,
        ooze,
    }
}
fn score(v: f32) -> f32 {
    (100. * v.clamp(0., 1.)).round()
}

impl Job {
    pub fn assess(&mut self, stock: &Value) {
        let names: [&str; 9] = std::array::from_fn(|k| {
            if self.filaments[k] > 2. {
                "TPU 75A"
            } else {
                stock[k]
                    .as_str()
                    .filter(|s| {
                        matches!(
                            *s,
                            "PLA" | "PETG" | "ABS" | "ASA" | "PC" | "PA-CF" | "PVA" | "TPU"
                        )
                    })
                    .unwrap_or("PLA")
            }
        });
        let mats = names.map(material);
        let n_steps = self.steps.len();
        if n_steps >= 4096 {
            self.assess_parallel(&names, &mats);
            return;
        }
        let mut trace = vec![[0f32; 3]; n_steps];
        let mut prior = vec![(f64::NEG_INFINITY, 0f32, 0f32, 0f32); 166 * 161];
        let mut last = [false; 9];
        let mut counts = [0usize; 3];
        let mut peaks = [0f32; 3];
        let mut lines = [0usize; 3];
        let mut segments = [0usize; 9];
        let mut outside = [0usize; 9];
        let mut first_temp = None;
        let mut support = [0f64; 9];
        let mut contact = None;
        let mut support_n = 0;
        let mut support_seconds = 0.;

        let center = (self.span[0] + self.span[1]) * 0.5;
        let mut heat_idx = [0usize; 11];
        let mut swap_idx = 0usize;
        let n_swaps = self.swaps.len();
        let tail = self.tail;

        let mut cached_z = f32::NAN;
        let mut exp_z4 = 1f32;
        let mut exp_z12 = 1f32;

        let mut cached_key = (false, f32::NAN, usize::MAX, f32::NAN);
        let mut c_conduct = 0f32;
        let mut c_convection = 0f32;
        let mut c_rate = 1f32;
        let mut c_inv_rate = 1f32;
        let mut c_exp5 = 0f32;

        for (i, s) in self.steps.iter().enumerate() {
            let k = s.tool;
            let mat = mats[k];
            let point = (s.a + s.b) * 0.5;
            if s.support {
                support_seconds += s.end - s.start;
                if s.volume > 0. {
                    support_n += 1;
                    support[k] += s.volume as f64;
                    contact = Some(s.end - 0.000001);
                }
            }
            if s.volume > 0. {
                last[k] = true;
                segments[k] += 1;
                let hot = self.temp_cursor(k, s.start, &mut heat_idx[k]);
                let bed = self.temp_cursor(9, s.start, &mut heat_idx[9]);
                let air = self.temp_cursor(10, s.start, &mut heat_idx[10]);
                if hot < mat.lo - 0.01 || hot > mat.hi + 0.01 {
                    outside[k] += 1;
                    first_temp.get_or_insert(s.line);
                }
                if point.z != cached_z {
                    cached_z = point.z;
                    exp_z4 = (-point.z * 0.25).exp();
                    exp_z12 = (-point.z / 12.).exp();
                }
                let key = (s.layer == 1, s.fan, k, s.height);
                if key != cached_key {
                    cached_key = key;
                    c_conduct = if key.0 { 0.22 } else { 0.10 };
                    c_convection = (0.045 + 0.14 * s.fan * 0.01)
                        * mat.cooling
                        * (0.2 / s.height.max(0.04)).sqrt();
                    c_rate = c_conduct + c_convection;
                    c_inv_rate = 1. / c_rate;
                    c_exp5 = (-5. * c_rate).exp();
                }
                // A 2 mm cell retains the last bead's temperature and cooling rate.
                let cell = (point.x * 0.5).clamp(0., 165.) as usize
                    + 166 * (point.y * 0.5).clamp(0., 160.) as usize;
                let base = air + (bed - air) * exp_z4;
                let pr = prior[cell];
                let under = if pr.0 != f64::NEG_INFINITY && (point.z - pr.3).abs() <= s.height * 1.6
                {
                    let dt = (s.start - pr.0).max(0.) as f32;
                    let arg = -pr.2 * dt;
                    if arg < -20. {
                        base
                    } else {
                        base + (pr.1 - base) * arg.exp()
                    }
                } else {
                    base
                };
                let bath = (under * c_conduct + air * c_convection) * c_inv_rate;
                let t5 = bath + (hot - bath) * c_exp5;
                prior[cell] = (s.end, hot, c_rate, point.z);
                let reach = (point - center).truncate().length();
                let gradient = ((hot - t5) / 175.).clamp(0., 1.8);
                let adhesion = ((mat.bed - bed) / 65.).clamp(0., 1.);
                let distance = 0.35 + 0.65 * (reach / 85.).min(1.);
                let warp = score(
                    mat.shrink
                        * distance
                        * (0.76 * gradient + 0.5 * adhesion)
                        * (0.55 + 0.45 * exp_z12),
                );
                trace[i] = [t5, warp, 0.];
                if warp >= 60. {
                    counts[1] += 1;
                }
                counts[0] += 1;
            } else if !tail.is_some_and(|t_idx| i >= t_idx) && s.mode == "空移" && last[k] {
                let d = (s.b - s.a).truncate().length();
                if d >= 3. {
                    let hot = self.temp_cursor(k, s.start, &mut heat_idx[k]);
                    let heat = ((hot - mat.lo + 20.) / (mat.hi - mat.lo + 10.)).clamp(0., 1.7);
                    let travel = 1. - (-d / 17. - (s.end - s.start) as f32 * 1.4).exp();
                    let risk = score(mat.ooze * heat * travel * (-s.debt.max(0.) * 2.7).exp());
                    trace[i][2] = risk;
                    if risk >= 60. {
                        counts[2] += 1;
                    }
                }
            } else {
                while swap_idx < n_swaps && self.swaps[swap_idx] + crate::fdm::PHASES.len() <= i {
                    swap_idx += 1;
                }
                let in_swap = swap_idx < n_swaps && i >= self.swaps[swap_idx];
                if s.mode == "归零" || in_swap {
                    last[k] = false;
                }
            }
            let tr = trace[i];
            if tr[0] > peaks[0] {
                peaks[0] = tr[0];
                lines[0] = s.line;
            }
            if tr[1] > peaks[1] {
                peaks[1] = tr[1];
                lines[1] = s.line;
            }
            if tr[2] > peaks[2] {
                peaks[2] = tr[2];
                lines[2] = s.line;
            }
        }
        let slots: Vec<_> = (0..9)
            .map(|k| {
                json!({"name":names[k],"lo":mats[k].lo,"hi":mats[k].hi,
             "segments":segments[k],"outside":outside[k]})
            })
            .collect();
        self.quality = json!({"slots":slots,"counts":counts,"peaks":peaks,"lines":lines,
            "outside":outside.iter().sum::<usize>(),"firstTemp":first_temp,
            "support":support,"supportSegments":support_n,"supportSeconds":support_seconds,"supportEnd":contact,
            "note":"比较模型，温度为沉积 5 秒后估计。翘曲、拉丝为相对指数，不代表概率或实测形变。"});
        self.metrics = trace;
    }

    fn assess_parallel(&mut self, names: &[&str; 9], mats: &[Material; 9]) {
        let steps = &self.steps;
        let n_steps = steps.len();
        let tail = self.tail;
        let swaps = &self.swaps;
        let n_swaps = swaps.len();
        let center = (self.span[0] + self.span[1]) * 0.5;

        // Lightweight sequential dependency-index pass (104 KB L2-resident grid, ~1 ms for 668k steps).
        // `prev_idx[i]`:
        //   - for extrusion steps: index of previous extrusion touching same 2 mm cell, or u32::MAX if none.
        //   - for active travel steps (`!tail && mode=="空移" && last[k]`): u32::MAX - 1.
        //   - otherwise: u32::MAX.
        const TRAVEL_MARK: u32 = u32::MAX - 1;
        let mut last_visit = vec![u32::MAX; 166 * 161];
        let mut prev_idx = vec![u32::MAX; n_steps];
        let mut last = [false; 9];
        let mut swap_idx = 0usize;
        for i in 0..n_steps {
            let s = &steps[i];
            let k = s.tool;
            if s.volume > 0. {
                last[k] = true;
                let px = (s.a.x + s.b.x) * 0.5;
                let py = (s.a.y + s.b.y) * 0.5;
                let cell = (px * 0.5).clamp(0., 165.) as usize
                    + 166 * (py * 0.5).clamp(0., 160.) as usize;
                prev_idx[i] = last_visit[cell];
                last_visit[cell] = i as u32;
            } else if !tail.is_some_and(|t_idx| i >= t_idx) && s.mode == "空移" && last[k] {
                prev_idx[i] = TRAVEL_MARK;
            } else {
                while swap_idx < n_swaps && swaps[swap_idx] + PHASES.len() <= i {
                    swap_idx += 1;
                }
                if s.mode == "归零" || (swap_idx < n_swaps && i >= swaps[swap_idx]) {
                    last[k] = false;
                }
            }
        }

        let mut trace = vec![[0f32; 3]; n_steps];
        let chunk_size = (n_steps / (rayon::current_num_threads().clamp(1, 32) * 2)).max(2048);

        #[derive(Default)]
        struct ChunkStats {
            counts: [usize; 3],
            peaks: [f32; 3],
            lines: [usize; 3],
            segments: [usize; 9],
            outside: [usize; 9],
            first_temp: Option<usize>,
            support: [f64; 9],
            contact: Option<f64>,
            support_n: usize,
            support_seconds: f64,
        }

        #[inline]
        fn step_rate(s: &Step, mat: Material) -> f32 {
            let conduct = if s.layer == 1 { 0.22 } else { 0.10 };
            let convection =
                (0.045 + 0.14 * s.fan * 0.01) * mat.cooling * (0.2 / s.height.max(0.04)).sqrt();
            conduct + convection
        }

        let partials: Vec<ChunkStats> = trace
            .par_chunks_mut(chunk_size)
            .enumerate()
            .map(|(ci, tr_chunk)| {
                let lo = ci * chunk_size;
                let hi = lo + tr_chunk.len();
                let mut st = ChunkStats::default();
                let mut heat_idx = [0usize; 11];
                let mut cached_z = f32::NAN;
                let mut exp_z4 = 1f32;
                let mut exp_z12 = 1f32;
                let mut cached_key = (false, f32::NAN, usize::MAX, f32::NAN);
                let mut c_conduct = 0f32;
                let mut c_convection = 0f32;
                let mut c_rate = 1f32;
                let mut c_inv_rate = 1f32;
                let mut c_exp5 = 0f32;

                for off in 0..(hi - lo) {
                    let i = lo + off;
                    let s = &steps[i];
                    let k = s.tool;
                    let mat = mats[k];
                    if s.support {
                        st.support_seconds += s.end - s.start;
                        if s.volume > 0. {
                            st.support_n += 1;
                            st.support[k] += s.volume as f64;
                            st.contact = Some(s.end - 0.000001);
                        }
                    }
                    let mut tr = [0f32; 3];
                    if s.volume > 0. {
                        let point = (s.a + s.b) * 0.5;
                        st.segments[k] += 1;
                        let hot = self.temp_cursor(k, s.start, &mut heat_idx[k]);
                        let bed = self.temp_cursor(9, s.start, &mut heat_idx[9]);
                        let air = self.temp_cursor(10, s.start, &mut heat_idx[10]);
                        if hot < mat.lo - 0.01 || hot > mat.hi + 0.01 {
                            st.outside[k] += 1;
                            st.first_temp.get_or_insert(s.line);
                        }
                        if point.z != cached_z {
                            cached_z = point.z;
                            exp_z4 = (-point.z * 0.25).exp();
                            exp_z12 = (-point.z / 12.).exp();
                        }
                        let key = (s.layer == 1, s.fan, k, s.height);
                        if key != cached_key {
                            cached_key = key;
                            c_conduct = if key.0 { 0.22 } else { 0.10 };
                            c_convection = (0.045 + 0.14 * s.fan * 0.01)
                                * mat.cooling
                                * (0.2 / s.height.max(0.04)).sqrt();
                            c_rate = c_conduct + c_convection;
                            c_inv_rate = 1. / c_rate;
                            c_exp5 = (-5. * c_rate).exp();
                        }
                        let base = air + (bed - air) * exp_z4;
                        let pi = prev_idx[i];
                        let under = if pi < TRAVEL_MARK {
                            let ps = &steps[pi as usize];
                            let pz = (ps.a.z + ps.b.z) * 0.5;
                            if (point.z - pz).abs() <= s.height * 1.6 {
                                let prate = if (ps.layer == 1, ps.fan, ps.tool, ps.height) == key {
                                    c_rate
                                } else {
                                    step_rate(ps, mats[ps.tool])
                                };
                                let dt = (s.start - ps.end).max(0.) as f32;
                                let arg = -prate * dt;
                                if arg < -20. {
                                    base
                                } else {
                                    let phot = self.temp(ps.tool, ps.start)[0];
                                    base + (phot - base) * arg.exp()
                                }
                            } else {
                                base
                            }
                        } else {
                            base
                        };
                        let bath = (under * c_conduct + air * c_convection) * c_inv_rate;
                        let t5 = bath + (hot - bath) * c_exp5;
                        let reach = (point - center).truncate().length();
                        let gradient = ((hot - t5) / 175.).clamp(0., 1.8);
                        let adhesion = ((mat.bed - bed) / 65.).clamp(0., 1.);
                        let distance = 0.35 + 0.65 * (reach / 85.).min(1.);
                        let warp = score(
                            mat.shrink
                                * distance
                                * (0.76 * gradient + 0.5 * adhesion)
                                * (0.55 + 0.45 * exp_z12),
                        );
                        tr = [t5, warp, 0.];
                        if warp >= 60. {
                            st.counts[1] += 1;
                        }
                        st.counts[0] += 1;
                    } else if prev_idx[i] == TRAVEL_MARK {
                        let d = (s.b - s.a).truncate().length();
                        if d >= 3. {
                            let hot = self.temp_cursor(k, s.start, &mut heat_idx[k]);
                            let heat =
                                ((hot - mat.lo + 20.) / (mat.hi - mat.lo + 10.)).clamp(0., 1.7);
                            let travel = 1. - (-d / 17. - (s.end - s.start) as f32 * 1.4).exp();
                            let risk =
                                score(mat.ooze * heat * travel * (-s.debt.max(0.) * 2.7).exp());
                            tr[2] = risk;
                            if risk >= 60. {
                                st.counts[2] += 1;
                            }
                        }
                    }
                    tr_chunk[off] = tr;
                    if tr[0] > st.peaks[0] {
                        st.peaks[0] = tr[0];
                        st.lines[0] = s.line;
                    }
                    if tr[1] > st.peaks[1] {
                        st.peaks[1] = tr[1];
                        st.lines[1] = s.line;
                    }
                    if tr[2] > st.peaks[2] {
                        st.peaks[2] = tr[2];
                        st.lines[2] = s.line;
                    }
                }
                st
            })
            .collect();

        let mut counts = [0usize; 3];
        let mut peaks = [0f32; 3];
        let mut lines = [0usize; 3];
        let mut segments = [0usize; 9];
        let mut outside = [0usize; 9];
        let mut first_temp = None;
        let mut support = [0f64; 9];
        let mut contact = None;
        let mut support_n = 0;
        let mut support_seconds = 0.;
        for st in partials {
            for m in 0..3 {
                counts[m] += st.counts[m];
                if st.peaks[m] > peaks[m] {
                    peaks[m] = st.peaks[m];
                    lines[m] = st.lines[m];
                }
            }
            for k in 0..9 {
                segments[k] += st.segments[k];
                outside[k] += st.outside[k];
                support[k] += st.support[k];
            }
            if first_temp.is_none() {
                first_temp = st.first_temp;
            }
            if st.contact.is_some() {
                contact = st.contact;
            }
            support_n += st.support_n;
            support_seconds += st.support_seconds;
        }
        let slots: Vec<_> = (0..9)
            .map(|k| {
                json!({"name":names[k],"lo":mats[k].lo,"hi":mats[k].hi,
             "segments":segments[k],"outside":outside[k]})
            })
            .collect();
        self.quality = json!({"slots":slots,"counts":counts,"peaks":peaks,"lines":lines,
            "outside":outside.iter().sum::<usize>(),"firstTemp":first_temp,
            "support":support,"supportSegments":support_n,"supportSeconds":support_seconds,"supportEnd":contact,
            "note":"比较模型，温度为沉积 5 秒后估计。翘曲、拉丝为相对指数，不代表概率或实测形变。"});
        self.metrics = trace;
    }
}
