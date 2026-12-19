//! A timeline cursor is not a completion record. Only contiguous playback
//! with a material budget advances the current in-memory run.
use crate::{fdm::Job, generate::Profile};
use serde_json::{json, Value};

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Run {
    pub through: f64,
    pub changer: crate::fdm::Changer,
    pub empty: Option<usize>,
}

impl Run {
    pub fn control(&mut self, j: &Job, q: &Value) -> Result<Value, String> {
        self.changer.control(j, self.through, q)
    }
    pub fn advance(&mut self, j: &Job, q: &Value, t: f64, empty: Option<usize>) -> Option<f64> {
        let Some(from) = q["from"].as_f64() else {
            return None;
        };
        let Ok(budget) = serde_json::from_value::<[f64; 9]>(q["budget"].clone()) else {
            return None;
        };
        if j.blocked
            || j.incomplete
            || q["execution"] != true
            || budget.iter().any(|x| *x < 0. || !x.is_finite())
            || ["step", "layer", "line"]
                .iter()
                .any(|&key| q[key].is_number())
            || from < 0.
            || from > self.through + 1e-7
            || t - from > 0.12 * 512. + 1e-6
            || (t < from && empty.is_none())
        {
            return None;
        }
        let t = self.changer.limit(j, from, t);
        let empty = if self.changer.blocked() { None } else { empty };
        if from == 0. || empty.is_some() || self.changer.blocked() {
            self.through = t;
        } else {
            self.through = self.through.max(t);
        }
        self.empty = empty;
        Some(t)
    }

    pub fn state(&self, j: &Job, t: f64, execution: bool) -> Value {
        let mut state = j.stats(t);
        let active = execution && t <= self.through + 1e-7 && !j.blocked && !j.incomplete;
        let completed = active
            && t >= j.total
            && self.through >= j.total
            && self.empty.is_none()
            && !self.changer.blocked();
        state["changer"] = self.changer.status(j);
        state["executedThrough"] = json!(self.through);
        let (i, f, _, _) = j.at(self.through);
        state["executedUsed"] = json!(j.used(i, f));
        state["execution"] = json!(active);
        state["completed"] = json!(completed);
        if completed {
            state["mode"] = json!("已完成");
        }
        state
    }

    pub fn report(&self, j: &Job, t: f64, q: &Value, name: &str, profile: &Profile) -> Value {
        let extra = &q["extra"];
        let used = |time| {
            let (i, f, _, _) = j.at(time);
            j.used(i, f)
        };
        let amounts = used(self.through);
        let remaining = |spent: [f64; 9]| -> Option<[f64; 9]> {
            let grams = serde_json::from_value::<[f64; 9]>(extra["grams"].clone()).ok()?;
            let density = serde_json::from_value::<[f64; 9]>(q["density"].clone()).ok()?;
            if density.iter().any(|d| *d <= 0.) {
                return None;
            }
            Some(std::array::from_fn(|k| {
                grams[k] - spent[k] * density[k] / 1000.
            }))
        };
        let balance = remaining(amounts);
        let fault = q["fault"].as_str().unwrap_or("");
        let valid = balance.is_some_and(|left| left.iter().all(|x| *x >= -1e-7))
            && fault.is_empty()
            && q["door"] != true;
        let state = self.state(j, t, q["execution"] == true && valid);
        let kind = if j.blocked || j.incomplete {
            j.check_status()
        } else if !fault.is_empty()
            || q["door"] == true
            || self.empty.is_some()
            || self.changer.blocked()
        {
            "联锁暂停"
        } else if state["completed"] == true {
            "仿真完成"
        } else if state["execution"] == true {
            "执行中暂停"
        } else {
            "预览"
        };
        json!({"name":name,"profile":profile,"info":j.info(),"state":state,"extra":extra,
            "status":kind,"execution":{"through":self.through,"usedMm3":amounts,"remainingGrams":balance,
            "changer":self.changer.status(j),"emptyTool":self.empty,"fault":fault,"doorOpen":q["door"]==true},
            "projectedRemainingGrams":remaining(j.usage),"note":"离线仿真。state 为查看位置，execution 为本次连续执行记录。工艺重建或重开工程后需重新执行。"})
    }
}
