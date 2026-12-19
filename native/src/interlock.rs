//! Simulation-only feedback gates. Check the path interval, even when the
//! renderer skips an entire exchange. A seek never consumes a scheduled fault.
use super::{
    cycle::{mechanism, seat, CLEARANCE},
    Job,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Gate {
    Return,
    Identity,
    Lock,
    Thermal,
}

impl Gate {
    fn phase(self) -> usize {
        match self {
            Self::Return => 2,
            Self::Identity => 5,
            Self::Lock => 6,
            Self::Thermal => 7,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Return => "旧头未到位",
            Self::Identity => "目标头身份不符",
            Self::Lock => "锁销行程异常",
            Self::Thermal => "温度信号丢失",
        }
    }
}
const CHECKS: [Gate; 4] = [Gate::Return, Gate::Identity, Gate::Lock, Gate::Thermal];

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Check {
    index: usize,
    gate: Gate,
    time: f64,
    from: usize,
    to: usize,
    line: usize,
    injected: bool,
    restored: bool,
    attempts: u32,
}
impl Check {
    fn new(j: &Job, index: usize, gate: Gate) -> Self {
        let first = j.swaps[index];
        let step = j.steps[first + gate.phase()];
        // Verify the pin at half travel, before the carriage can depart.
        let time = if gate == Gate::Lock {
            step.start + (step.end - step.start) * 0.5
        } else {
            step.start
        };
        Self {
            index,
            gate,
            time,
            from: j.steps[first].tool,
            to: j.steps[first + 6].tool,
            line: step.line,
            injected: false,
            restored: false,
            attempts: 0,
        }
    }
    fn tool(self) -> usize {
        if self.gate == Gate::Return {
            self.from
        } else {
            self.to
        }
    }
    fn ok(self, j: &Job) -> bool {
        let (i, f, p, _) = j.at(self.time);
        let step = j.steps[i];
        let (pin, rack) = mechanism(step, f);
        let mut target = seat(self.tool()).truncate() + glam::vec2(165., 160.);
        if self.gate == Gate::Identity {
            target.y += CLEARANCE;
        }
        if rack < 0.999 || p.truncate().distance(target) > 0.001 {
            return false;
        }
        let failed = self.injected && !self.restored;
        match self.gate {
            Gate::Return => !failed && step.tool == self.from && pin >= 0.999,
            Gate::Identity => self.read_id() == self.to && pin <= 0.001,
            Gate::Lock => !failed && step.tool == self.to && (pin - 0.5).abs() < 0.001,
            Gate::Thermal => {
                !failed
                    && step.tool == self.to
                    && pin >= 0.999
                    && j.temp(step.tool, self.time).iter().all(|x| x.is_finite())
            }
        }
    }
    fn read_id(self) -> usize {
        if self.injected && !self.restored {
            self.from
        } else {
            self.to
        }
    }
    fn detail(self, j: &Job) -> Value {
        let (i, f, _, _) = j.at(self.time);
        let (pin, rack) = mechanism(j.steps[i], f);
        let mut v = json!(self);
        v["label"] = json!(self.gate.label());
        v["tool"] = json!(self.tool());
        v["pin"] = json!(pin);
        v["rack"] = json!(rack);
        v["signalOk"] = json!(self.ok(j));
        if self.gate == Gate::Identity {
            v["readId"] = json!(self.read_id());
        }
        if self.gate == Gate::Thermal && self.ok(j) {
            v["temperature"] = json!(j.temp(self.to, self.time));
        }
        v
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Changer {
    armed: Option<Check>,
    hold: Option<Check>,
    last: Option<Check>,
    recovered: u32,
}
impl Changer {
    pub fn valid_at(&self, j: &Job, t: f64) -> bool {
        let valid = |c: Check| {
            if c.index >= j.swaps.len() {
                return false;
            }
            let real = Check::new(j, c.index, c.gate);
            c.time == real.time && c.from == real.from && c.to == real.to && c.line == real.line
        };
        !(self.armed.is_some() && self.hold.is_some())
            && self
                .armed
                .is_none_or(|c| valid(c) && c.time >= t && c.injected)
            && self.hold.is_none_or(|c| valid(c) && c.time == t)
            && self
                .last
                .is_none_or(|c| valid(c) && c.time <= t && c.attempts > 0 && c.restored)
    }
    pub fn blocked(&self) -> bool {
        self.hold.is_some()
    }
    pub fn indicator(&self, t: f64) -> Option<usize> {
        self.hold
            .filter(|c| (c.time - t).abs() < 1e-7)
            .map(Check::tool)
    }
    pub fn status(&self, j: &Job) -> Value {
        json!({"armed":self.armed,"hold":self.hold.map(|c|c.detail(j)),
            "recovered":self.recovered,"last":self.last})
    }
    pub fn control(&mut self, j: &Job, through: f64, q: &Value) -> Result<Value, String> {
        if q["door"] != false {
            return Err("请先关闭前门".into());
        }
        match q["action"].as_str() {
            Some("arm")
                if self.hold.is_none() && self.armed.is_none() && !j.blocked && !j.incomplete =>
            {
                let gate: Gate =
                    serde_json::from_value(q["gate"].clone()).map_err(|_| "未知换头故障")?;
                let index = j.swaps.partition_point(|&i| j.steps[i].start < through);
                if index == j.swaps.len() {
                    return Err("本次执行已无后续换头，请从头打印或重新载入任务".into());
                }
                let mut c = Check::new(j, index, gate);
                c.injected = true;
                self.armed = Some(c);
            }
            Some("cancel") if self.armed.is_some() => self.armed = None,
            Some("restore") if self.hold.is_some() => {
                let c = self.hold.as_mut().unwrap();
                if !c.injected {
                    return Err("机构位置异常，请重新检查任务".into());
                }
                c.restored = true;
            }
            Some("retry") if self.hold.is_some() => {
                let c = self.hold.as_mut().unwrap();
                c.attempts = c.attempts.saturating_add(1);
                if c.ok(j) {
                    self.last = self.hold.take();
                    self.recovered = self.recovered.saturating_add(1);
                }
            }
            _ => return Err("当前换头状态不支持此操作".into()),
        }
        Ok(self.status(j))
    }
    pub fn limit(&mut self, j: &Job, from: f64, to: f64) -> f64 {
        if let Some(c) = self.hold {
            return c.time;
        }
        if from == 0. {
            self.last = None;
            self.recovered = 0;
        }
        let first = j.swaps.partition_point(|&i| j.steps[i + 8].end <= from);
        for index in first..j.swaps.len() {
            if j.steps[j.swaps[index]].start > to {
                break;
            }
            for gate in CHECKS {
                let mut c = Check::new(j, index, gate);
                if c.time <= from {
                    continue;
                }
                if c.time > to {
                    return to;
                }
                if self
                    .armed
                    .is_some_and(|a| a.index == index && a.gate == gate)
                {
                    self.armed = None;
                    c.injected = true;
                }
                if !c.ok(j) {
                    self.hold = Some(c);
                    return c.time;
                }
            }
        }
        to
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::Profile;
    fn program() -> Job {
        Job::simulation(
            "M109 S210\nM83\nG0 X40 Y70 Z0.2\nG1 X50 E1 F1500\nT1\nT3\nT0\n",
            &Profile::default(),
        )
        .unwrap()
    }
    #[test]
    fn every_pair_passes_all_gates() {
        let mut code = String::from("M109 S210\nM83\nG0 X40 Y70 Z0.2\nG1 X50 E1 F1500\n");
        for i in 0..9 {
            for k in 0..9 {
                if i != k {
                    code += &format!("T{i}\nT{k}\n");
                }
            }
        }
        let j = Job::simulation(&code, &Profile::default()).unwrap();
        let mut c = Changer::default();
        assert_eq!(c.limit(&j, 0., j.total), j.total);
        assert!(!c.blocked());
    }
    #[test]
    fn arm_cancel_and_late_injection() {
        let j = program();
        let mut c = Changer::default();
        let q = json!({"action":"arm","gate":"lock","door":false});
        c.control(&j, 0., &q).unwrap();
        assert!(c.control(&j, 0., &q).is_err());
        c.control(&j, 0., &json!({"action":"cancel","door":false}))
            .unwrap();
        let mid = j.steps[j.swaps[0] + 3].start;
        assert_eq!(c.limit(&j, 0., mid), mid);
        c.control(&j, mid, &q).unwrap();
        assert_eq!(c.armed.unwrap().index, 1);
        let stop = c.limit(&j, mid, j.total);
        assert!(j.swap_end(0) < stop && stop < j.swap_end(1));
    }
    #[test]
    fn hold_requires_restoration_and_closed_door_recheck() {
        let j = program();
        for gate in CHECKS {
            let mut c = Changer::default();
            c.control(&j, 0., &json!({"action":"arm","gate":gate,"door":false}))
                .unwrap();
            let stop = c.limit(&j, 0., j.total);
            assert_eq!(stop, c.hold.unwrap().time);
            assert_eq!(c.limit(&j, 0., j.total), stop);
            assert_eq!(c.limit(&j, stop, j.total), stop);
            for action in ["cancel", "arm", "restore", "retry"] {
                assert!(c
                    .control(&j, stop, &json!({"action":action,"door":true}))
                    .is_err());
            }
            assert!(c
                .control(&j, stop, &json!({"action":"cancel","door":false}))
                .is_err());
            let retry = json!({"action":"retry","door":false});
            c.control(&j, stop, &retry).unwrap();
            assert!(c.blocked());
            c.control(&j, stop, &json!({"action":"restore","door":false}))
                .unwrap();
            assert_eq!(c.limit(&j, stop, j.total), stop);
            c.control(&j, stop, &retry).unwrap();
            assert_eq!(c.last.unwrap().attempts, 2);
            assert_eq!(c.limit(&j, stop, j.total), j.total);
            assert_eq!(c.recovered, 1);
        }
    }
    #[test]
    fn actual_misalignment_cannot_be_cleared_as_a_drill() {
        let mut j = program();
        let i = j.swaps[0] + 2;
        j.steps[i].a.x += 1.;
        let mut c = Changer::default();
        let stop = c.limit(&j, 0., j.total);
        assert!(c.blocked() && !c.hold.unwrap().injected);
        assert!(c
            .control(&j, stop, &json!({"action":"restore","door":false}))
            .is_err());
        c.control(&j, stop, &json!({"action":"retry","door":false}))
            .unwrap();
        assert!(c.blocked());
    }
}
