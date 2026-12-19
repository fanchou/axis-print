//! Synthetic motion for the changer and the end of a simulation. All phases
//! live on the same seekable clock. Never rewrite imported G-code.
use super::{Job, Step, LIMIT};
use glam::{vec3, Vec3};
use serde_json::{json, Value};

pub const PHASES: [&str; 9] = [
    "抬升避让",
    "归还打印头",
    "解除锁定",
    "滑车退出",
    "挂架换位",
    "接入新头",
    "锁定打印头",
    "恢复定位",
    "下降就位",
];
const DURATIONS: [f64; 9] = [0.35, 0.95, 0.55, 0.4, 1.25, 0.4, 0.55, 1.15, 0.4];
pub const END_PHASES: [&str; 5] = ["末端回抽", "平台避让", "喷头停靠", "平台下降", "降温等待"];
// The nine seats open toward +Y. Share the bed-to-machine transform
// with the mesh so that the two tool poses coincide at hand-off.
pub(crate) fn seat(k: usize) -> Vec3 {
    vec3((k as f32 - 4.) * 38., -202., 0.)
}
pub(super) const CLEARANCE: f32 = 61.;
const ALIGN: f32 = 0.68;
fn smooth(u: f32) -> f32 {
    u * u * (3. - 2. * u)
}

/// Approach the slot straight-on. A direct diagonal from the bed would
/// sweep the attached head through its neighbours near the end of travel.
pub(crate) fn waypoint(s: Step) -> Option<Vec3> {
    let dock = if s.mode == PHASES[1] {
        s.b
    } else if s.mode == PHASES[7] {
        s.a
    } else {
        return None;
    };
    Some(dock + Vec3::Y * CLEARANCE)
}
pub(super) fn approach(s: Step, u: f32, dt: f32) -> (Vec3, f32) {
    let incoming = s.mode == PHASES[1];
    let (work, dock, t) = if incoming {
        (s.a, s.b, u)
    } else {
        (s.b, s.a, 1. - u)
    };
    let aligned = waypoint(s).unwrap();
    let (a, b, start, span) = if t < ALIGN {
        (work, aligned, 0., ALIGN)
    } else {
        (aligned, dock, ALIGN, 1. - ALIGN)
    };
    let r = ((t - start) / span).clamp(0., 1.);
    (
        a.lerp(b, smooth(r)),
        a.distance(b) * 6. * r * (1. - r) / (dt * span),
    )
}

/// Normalised tool lock and rack travel. Neither depends on frame history.
pub(crate) fn mechanism(s: Step, f: f32) -> (f32, f32) {
    let lock = if s.mode == PHASES[2] {
        1. - f
    } else if PHASES[3..6].contains(&s.mode) {
        0.
    } else if s.mode == PHASES[6] {
        f
    } else {
        1.
    };
    let down = (s.lift[0] + (s.lift[1] - s.lift[0]) * f) / smooth(ALIGN);
    (lock, smooth(down.clamp(0., 1.)))
}

pub struct Exchange {
    pub index: usize,
    pub phase: usize,
    pub from: usize,
    pub to: usize,
}
impl Exchange {
    pub fn empty(&self) -> bool {
        (3..=5).contains(&self.phase)
    }
}

impl Job {
    pub(super) fn exchange(&mut self, mut step: Step, new: usize) -> Result<(), String> {
        if self.steps.len() + PHASES.len() > LIMIT {
            return Err("换头运动超过程序容量".into());
        }
        let pos = step.a;
        // Account for already printed islands even if the source lowered Z elsewhere.
        let high = pos.z.max(self.span[1].z);
        let z = (high + 2.4).min(325.);
        if z - high < 0.5 {
            return Err(format!("第 {} 行换头避让高度不足，无法安全换头", step.line));
        }
        let safe = vec3(pos.x, pos.y, z);
        let dock = |k: usize| seat(k) + vec3(165., 160., z);
        let old = dock(step.tool);
        let next = dock(new);
        let retreat = Vec3::Y * CLEARANCE;
        let targets = [
            safe,
            old,
            old,
            old + retreat,
            next + retreat,
            next,
            next,
            safe,
            pos,
        ];
        let lift = [0., 0., 1., 1., 1., 1., 1., 1., 0., 0.];
        self.swaps.push(self.steps.len());
        for k in 0..PHASES.len() {
            if k == 6 {
                step.tool = new;
            }
            step.mode = PHASES[k];
            step.b = targets[k];
            step.lift = [lift[k], lift[k + 1]];
            step.speed = step.a.distance(step.b) / DURATIONS[k] as f32;
            self.push(step, DURATIONS[k]);
            step.a = step.b;
        }
        Ok(())
    }
    pub fn exchange_at(&self, i: usize) -> Option<Exchange> {
        let index = self.swaps.partition_point(|k| *k <= i).checked_sub(1)?;
        let first = self.swaps[index];
        let phase = i - first;
        (phase < PHASES.len()).then(|| Exchange {
            index,
            phase,
            from: self.steps[first].tool,
            to: self.steps[first + PHASES.len() - 1].tool,
        })
    }
    pub fn swap_end(&self, index: usize) -> f64 {
        self.steps[self.swaps[index] + PHASES.len() - 1].end
    }
    pub fn cycle_info(&self, i: usize, t: f64) -> Value {
        if let Some(x) = self.exchange_at(i) {
            let start = self.steps[self.swaps[x.index]].start;
            let end = self.swap_end(x.index);
            let (_, f, _, _) = self.at(t);
            let (lock, down) = mechanism(self.steps[i], f);
            return json!({"lock":lock,"down":down,"kind":"swap","index":x.index,"phase":x.phase,"from":x.from,"to":x.to,"empty":x.empty(),"progress":(t-start)/(end-start),"left":end-t});
        }
        if let Some(first) = self.tail.filter(|&a| i >= a) {
            let start = self.steps[first].start;
            return json!({"kind":if t>=self.total{"done"}else{"finish"},"phase":i-first,"progress":(t-start)/(self.total-start),"left":self.total-t});
        }
        Value::Null
    }

    /// Keep the exact last line/time of the source for exports and old projects.
    pub fn simulation(code: &str, p: &crate::generate::Profile) -> Result<Self, String> {
        Self::finish_simulation(Self::program(code, p)?)
    }
    pub fn simulation_owned(code: String, p: &crate::generate::Profile) -> Result<Self, String> {
        let j = if code.starts_with('\u{feff}') {
            Self::program(code.trim_start_matches('\u{feff}'), p)?
        } else {
            Self::program_owned(code, p)?
        };
        Self::finish_simulation(j)
    }
    pub(crate) fn simulation_direct(
        prog: crate::generate::DirectProgram,
        p: &crate::generate::Profile,
    ) -> Result<Self, String> {
        Self::finish_simulation(Self::from_direct(prog, p)?)
    }
    fn finish_simulation(mut j: Self) -> Result<Self, String> {
        let last = *j.steps.last().unwrap();
        let pos = last.b;
        let mut s = Step {
            a: pos,
            b: pos,
            line: j.code.len(),
            layer: j.layers.len(),
            tool: last.tool,
            ..Step::default()
        };
        let high = pos.z.max(j.span[1].z);
        let z = (high + 5.).min(325.).max(pos.z);
        let drop = (high + 35.).min(325.).max(z);
        let clear = z - high >= 0.5;
        let park = if clear {
            vec3(24., 298., z)
        } else {
            vec3(pos.x, pos.y, z)
        };
        if !clear {
            j.block(s.line, "剩余 Z 行程不足，收尾时保持 XY 位置");
        }
        let mut cool = 0.0_f64;
        for n in 0..11 {
            let now = j.temp(n, j.total)[0];
            let threshold = match n {
                9 => 40.,
                10 => 35.,
                _ => 50.,
            };
            cool = cool.max(((now - threshold) / Self::rate(n, false)) as f64);
            j.heat[n].push((j.total, now, 0.));
        }
        j.tail = Some(j.steps.len());
        let begin = j.total;
        for (k, to) in [
            pos,
            vec3(pos.x, pos.y, z),
            park,
            vec3(park.x, park.y, drop),
            vec3(park.x, park.y, drop),
        ]
        .into_iter()
        .enumerate()
        {
            let d = s.a.distance(to);
            let dt = match k {
                0 => 0.45,
                1 | 3 => (d / 12.).max(0.25) as f64,
                2 => (d / 200.).max(0.25) as f64,
                _ => (cool + begin - j.total).max(0.25),
            };
            s.b = to;
            s.mode = if k == 2 && !clear {
                "原位保持"
            } else {
                END_PHASES[k]
            };
            s.speed = d / dt as f32;
            j.push(s, dt);
            s.a = to;
        }
        crate::inspect::audit(&mut j);
        Ok(j)
    }

    // Invert the same acceleration profile as at(), including partial segments.
    // This lets high playback rates stop exactly at the first empty spool.
    pub fn exhaustion(&self, budget: [f64; 9]) -> Option<(f64, usize)> {
        let mut first = None;
        for (tool, limit) in budget.into_iter().enumerate() {
            let track = &self.tracks[tool];
            let k = track.partition_point(|&(_, v)| v <= limit);
            if let Some(&(idx, _)) = track.get(k) {
                let step = self.steps[idx];
                let mut low = step.start;
                let mut high = step.end;
                for _ in 0..32 {
                    let m = (low + high) * 0.5;
                    let (i, f, _, _) = self.at(m);
                    if self.used(i, f)[tool] <= limit {
                        low = m
                    } else {
                        high = m
                    }
                }
                if first.is_none_or(|(t, _)| low < t) {
                    first = Some((low, tool));
                }
            }
        }
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pair_docks_straight_and_locks_before_leaving() {
        for from in 0..9 {
            for to in 0..9 {
                if from == to {
                    continue;
                }
                let mut j = Job::default();
                let pos = vec3(if from < 4 { 330. } else { 0. }, 0., 40.);
                j.exchange(
                    Step {
                        a: pos,
                        b: pos,
                        tool: from,
                        ..Step::default()
                    },
                    to,
                )
                .unwrap();
                for tick in 0..=600 {
                    let (i, f, p, speed) = j.at(tick as f64 / 100.);
                    let s = j.steps[i];
                    let (lock, down) = mechanism(s, f);
                    let c = j.exchange_at(i).unwrap();
                    let head = p - vec3(165., 160., p.z);
                    let target = seat(if i < 5 { from } else { to });
                    assert!(speed.is_finite() && speed >= 0.);
                    // Both the floor of the magnetic seat and the head must
                    // agree before the pin slides, even when scrubbing.
                    if matches!(i, 2 | 6) {
                        assert!(head.distance(target) < 0.001);
                        assert_eq!(down, 1.);
                        assert_eq!(speed, 0.);
                    } else {
                        assert_eq!(lock, if c.empty() { 0. } else { 1. });
                    }
                    if head.y < target.y + 41. {
                        assert!((head.x - target.x).abs() < 0.001);
                        assert_eq!(down, 1.);
                    }
                    if i == 4 {
                        assert!(head.y >= target.y + CLEARANCE - 0.001);
                    }
                }
            }
        }
    }
}
