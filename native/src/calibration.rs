//! Offline bed and nozzle model. All distances are in mm. The stored program
//! stays nominal. Tool registration shifts XY, Z is a first-layer gap estimate.
use crate::fdm::Job;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub offsets: [[f32; 3]; 9],
    pub bed: [f32; 3],
    pub align: bool,
    pub level: bool,
}

fn measured(d: f32) -> f32 {
    (d * 200.).round() / 200.
}

impl Setup {
    pub fn check(&self) -> Result<(), String> {
        if self.bed.iter().any(|v| !v.is_finite() || v.abs() > 0.5)
            || self
                .offsets
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 1.)
        {
            return Err("偏移超出模拟范围".into());
        }
        Ok(())
    }
    fn residual(&self) -> [Vec3; 9] {
        self.offsets
            .map(|p| Vec3::from_array(p.map(|v| if self.align { v - measured(v) } else { v })))
    }
    fn surface(&self, x: f32, y: f32) -> f32 {
        let u = x / 165. - 1.;
        let v = y / 160. - 1.;
        self.bed[0] * u + self.bed[1] * v + self.bed[2] * (1. - u * u) * (1. - v * v)
    }
    fn grid(&self) -> [[f32; 5]; 5] {
        std::array::from_fn(|i| {
            std::array::from_fn(|k| measured(self.surface(k as f32 * 82.5, i as f32 * 80.)))
        })
    }
    fn corrected(&self, g: &[[f32; 5]; 5], p: Vec2) -> f32 {
        let bed = self.surface(p.x, p.y);
        if !self.level {
            return bed;
        }
        let x = (p.x / 82.5).clamp(0., 4.);
        let y = (p.y / 80.).clamp(0., 4.);
        let i = (x as usize).min(3);
        let k = (y as usize).min(3);
        let row = |a: [f32; 5]| a[i] + (x - i as f32) * (a[i + 1] - a[i]);
        bed - (row(g[k]) + (y - k as f32) * (row(g[k + 1]) - row(g[k])))
    }
    pub fn survey(&self, j: &Job) -> (Value, Vec<usize>, Option<usize>) {
        let g = self.grid();
        let d = self.residual();
        let tool_xy = d.map(|r| r.truncate().length());
        let tool_bad = std::array::from_fn::<bool, 9, _>(|k| tool_xy[k] > 0.1 || d[k].z.abs() > 0.05);
        let any_tool_bad = tool_bad.iter().any(|&b| b);
        let used = std::array::from_fn::<bool, 9, _>(|k| j.deposited[k] > 0.);
        let mut max_xy = 0f32;
        for k in 0..9 {
            if used[k] {
                max_xy = max_xy.max(tool_xy[k]);
            }
        }
        let mut gap = [f32::MAX, f32::MIN];
        let mut peak = 0f32;
        let mut end = 0.0;
        let mut misses = Vec::new();
        let mut count = 0;
        let mut limit = None;
        let step_range = if !any_tool_bad {
            if let Some(&first_l1) = j.layers.first() {
                let end_l1 = j.layers.get(1).copied().unwrap_or(j.steps.len());
                first_l1..end_l1
            } else {
                0..0
            }
        } else {
            0..j.steps.len()
        };
        for i in step_range {
            let s = &j.steps[i];
            if s.volume <= 0. {
                continue;
            }
            let r = d[s.tool];
            let mut bad = tool_bad[s.tool];
            if s.layer == 1 && limit.is_none() {
                end = s.end - (s.end - s.start) * 0.00001;
                let n = ((s.b - s.a).truncate().length() / 2.).ceil().max(1.) as usize;
                if count + n + 1 > 2_000_000 {
                    limit = Some(s.line);
                } else {
                    count += n + 1;
                    let inv_n = 1. / n as f32;
                    let shift = r.truncate() - j.applied[s.tool];
                    for k in 0..=n {
                        let p = s.a.lerp(s.b, k as f32 * inv_n);
                        let xy = p.truncate() + shift;
                        let error = r.z - self.corrected(&g, xy);
                        let actual = p.z + error;
                        gap[0] = gap[0].min(actual);
                        gap[1] = gap[1].max(actual);
                        peak = peak.max(error.abs());
                        bad |= actual <= 0. || error.abs() > s.height * 0.25 + 1e-6;
                    }
                }
            }
            if bad {
                misses.push(i);
            }
        }
        let first = misses.first().map(|&i| j.steps[i].line);
        let out = json!({"end":end,"grid":g,"residual":d.map(|r|r.to_array()),"used":used,
            "min":gap[0],"max":gap[1],"peak":peak,"xy":max_xy,"samples":count,
            "risk":misses.len(),"first":first,"complete":limit.is_none(),
            "pass":misses.is_empty() && limit.is_none()});
        (out, misses, limit)
    }
}

pub fn apply(j: &mut Job) {
    let setup = j.setup;
    let (out, misses, limit) = setup.survey(j);
    j.survey = out;
    if let Some(line) = limit {
        j.incomplete = true;
        j.warn(line, "首层检查达到采样上限");
    }
    if let Some(&i) = misses.first() {
        j.block(
            j.steps[i].line,
            "工具偏移或首层间隙超过模拟容差，请在诊断页校准",
        );
        for m in misses {
            j.steps[m].risk = true;
        }
    }
    j.applied = setup.residual().map(|r| r.truncate());
    if j.applied.iter().all(|v| *v == Vec2::ZERO) {
        return;
    }
    let mut outside = None;
    let mut swap = 0;
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    let no_park = j
        .tail
        .is_some_and(|first| j.steps[first + 2].mode == "原位保持");
    for (i, s) in j.steps.iter_mut().enumerate() {
        let d = j.applied[s.tool].extend(0.);
        if j.tail.is_some_and(|k| i >= k) {
            if i < j.tail.unwrap() + 3 || no_park {
                s.a += d;
            }
            if i < j.tail.unwrap() + 2 || no_park {
                s.b += d;
            }
            continue;
        }
        // Taper registration at the lift. Never move a rack seat or handoff.
        if let Some(&k) = j.swaps.get(swap).filter(|&&k| i >= k) {
            if i == k {
                s.a += d;
            }
            if i == k + 8 {
                s.b += d;
                swap += 1;
            }
            continue;
        }
        s.a += d;
        s.b += d;
        if s.volume > 0. {
            lo = lo.min(s.a.min(s.b) - Vec3::Z * s.height);
            hi = hi.max(s.a).max(s.b);
            if [s.a, s.b]
                .iter()
                .any(|p| p.x < 0. || p.y < 0. || p.x > 330. || p.y > 320.)
            {
                outside.get_or_insert(s.line);
                s.risk = true;
            }
        }
    }
    j.span = [lo, hi];
    if let Some(line) = outside {
        j.block(line, "校准后的沉积路径超出成型范围");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::Profile;
    const CODE: &str =
        "M109 S210\nM109 T1 S210\nM83\nG0 X20 Y25 Z0.2\nG1 X300 E10 F2400\nT1\nG1 Y290 E10\n";
    fn build(setup: Setup) -> Job {
        Job::simulation(
            CODE,
            &Profile {
                setup,
                ..Default::default()
            },
        )
        .unwrap()
    }
    #[test]
    fn nozzle_and_bed_corrections_are_independent() {
        let nominal = build(Setup::default());
        let mut setup = Setup {
            bed: [0.12, -0.09, 0.08],
            ..Default::default()
        };
        setup.offsets[1] = [0.292, -0.151, 0.082];
        let bad = build(setup);
        assert!(bad.blocked);
        assert!(bad.survey["xy"].as_f64().unwrap() > 0.3);
        let i = bad.swaps[0];
        assert_eq!(bad.steps[i + 5].b, nominal.steps[i + 5].b);
        assert!((bad.steps[i + 9].b.x - 300.292).abs() < 0.0001);
        assert_eq!(bad.span[0].z, 0.);
        setup.align = true;
        let shifted = build(setup);
        assert!(shifted.blocked);
        assert!(shifted.survey["peak"].as_f64().unwrap() > 0.05);
        setup.level = true;
        let good = build(setup);
        assert!(!good.blocked && good.survey["pass"] == true);
        assert!(good.survey["peak"].as_f64().unwrap() < 0.015);
        assert!(good.survey["xy"].as_f64().unwrap() < 0.004);
        assert_eq!(nominal.total, good.total);
        assert_eq!(nominal.usage, good.usage);
        assert_eq!(nominal.code, good.code);
    }
    #[test]
    fn samples_interior_and_rejects_bad_range() {
        let mut setup = Setup::default();
        setup.bed[2] = 0.1;
        let job = Job::simulation(
            "M109 S210\nM83\nG0 X1 Y160 Z0.2\nG1 X329 E10 F2400",
            &Profile {
                setup,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(job.blocked);
        assert!(job.survey["peak"].as_f64().unwrap() > 0.099);
        setup.offsets[3][0] = 1.2;
        assert!(setup.check().is_err());
    }
    #[test]
    fn edge_crossing_after_small_shift_is_blocked() {
        let mut setup = Setup::default();
        setup.offsets[0][0] = 0.06;
        let job = Job::simulation(
            "M109 S210\nM83\nG0 X321 Y160 Z0.2\nG1 X330 E0.3 F1200",
            &Profile {
                setup,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(job.blocked && job.survey["pass"] == true);
    }
}
