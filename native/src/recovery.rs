//! One local recovery slot. Publish a small record only after the corresponding
//! immutable source has been synced. Never infer execution from an .aprint.
use crate::{execution::Run, fdm::Job, save, Engine};
use serde_json::{json, Value};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::Path,
};
const VERSION: &str = "AXIS-RECOVERY-1.7.0";
const BAD: &str = "续打记录与任务不一致或损坏，已拒绝恢复";
fn checksum(data: &[u8]) -> String {
    // Detect accidental damage, not an authenticity check.
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    format!("{:016x}", h.finish())
}
fn read(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    if path.metadata().map_err(|_| BAD)?.len() > limit {
        return Err(BAD.into());
    }
    fs::read(path).map_err(|_| BAD.into())
}
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    save::replace(path, |f| f.write_all(bytes)).map_err(|e| e.to_string())
}
fn signature(j: &Job, t: f64) -> Value {
    let s = j.stats(t);
    json!([
        j.total,
        j.steps.len(),
        s["i"],
        s["line"],
        s["tool"],
        s["pos"],
        s["used"],
        s["temp"],
        s["cycle"]
    ])
}
fn validate(j: &Job, run: &Run, extra: &Value) -> Result<(), String> {
    let t = run.through;
    if !(t > 0. && t < j.total) || j.blocked || j.incomplete || !run.changer.valid_at(j, t) {
        return Err(BAD.into());
    }
    let names: [String; 9] = serde_json::from_value(extra["stock"].clone()).map_err(|_| BAD)?;
    let grams: [f64; 9] = serde_json::from_value(extra["grams"].clone()).map_err(|_| BAD)?;
    let (i, f, _, _) = j.at(t);
    let used = j.used(i, f);
    for k in 0..9 {
        let density = match names[k].as_str() {
            "PLA" => 1.24,
            "PETG" => 1.27,
            "ABS" => 1.04,
            "ASA" => 1.07,
            "PA-CF" => 1.16,
            "PC" => 1.2,
            "PVA" => 1.23,
            "TPU" => 1.21,
            "TPU 75A" if k == 7 => 1.2,
            _ => return Err(BAD.into()),
        };
        if (names[k] == "TPU 75A") != (j.filaments[k] > 2.)
            || !(0.0..=5000.).contains(&grams[k])
            || used[k] * density / 1000. > grams[k] + 1e-6
        {
            return Err("续打材料或卷重与已执行用量不匹配".into());
        }
    }
    if run.empty.is_some_and(|k| k >= 9) {
        return Err(BAD.into());
    }
    Ok(())
}
fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|v| v.is_ascii_hexdigit())
}
fn previous(marker: &Path) -> Option<String> {
    let d: Value = serde_json::from_slice(&read(marker, 65536).ok()?).ok()?;
    let id = d["data"]["id"].as_str()?;
    valid_id(id).then(|| id.to_owned())
}

impl Engine {
    pub(super) fn checkpoint(&mut self, q: &Value, dir: &Path) -> Result<Value, String> {
        let j = self.job.as_ref().ok_or(BAD)?;
        let marker = dir.join("current.json");
        if self.run.through >= j.total {
            if let Some(id) = previous(&marker).filter(|id| Some(id) == self.recovery_id.as_ref()) {
                fs::remove_file(marker).map_err(|e| e.to_string())?;
                let _ = fs::remove_file(dir.join(format!("{id}.aprint")));
            }
            self.recovery_id = None;
            return Ok(json!({"finished":true}));
        }
        let extra = &q["extra"];
        validate(j, &self.run, extra)?;
        let old = previous(&marker);
        let id = if let Some(id) = self
            .recovery_id
            .as_ref()
            .filter(|id| dir.join(format!("{id}.aprint")).is_file())
        {
            id.clone()
        } else {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let doc = json!({"format":"AXIS-PRINT-1","name":self.name,"source":self.source.to_json(),"profile":self.profile,"time":0.0});
            let bytes = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
            if bytes.len() > 160 * 1024 * 1024 {
                return Err("超出续打容量".into());
            }
            let id = checksum(&bytes);
            write(&dir.join(format!("{id}.aprint")), &bytes)?;
            self.recovery_id = Some(id.clone());
            id
        };
        let data = json!({"version":VERSION,"id":id,"run":self.run,"extra":extra,"fault":q["fault"],
            "door":q["door"],"signature":signature(j,self.run.through)});
        let check = checksum(&serde_json::to_vec(&data).map_err(|_| BAD)?);
        let bytes = serde_json::to_vec(&json!({"check":check,"data":data})).map_err(|_| BAD)?;
        if bytes.len() > 65536 {
            return Err(BAD.into());
        }
        write(&marker, &bytes)?;
        if let Some(prev) = old.filter(|p| *p != id) {
            let _ = fs::remove_file(dir.join(format!("{prev}.aprint")));
        }
        Ok(json!({"saved":self.run.through}))
    }

    pub(super) fn recover(&mut self, dir: &Path) -> Result<Value, String> {
        let doc: Value =
            serde_json::from_slice(&read(&dir.join("current.json"), 65536)?).map_err(|_| BAD)?;
        let data = &doc["data"];
        let id = data["id"].as_str().filter(|s| valid_id(s)).ok_or(BAD)?;
        if data["version"] != VERSION
            || doc["check"] != checksum(&serde_json::to_vec(data).map_err(|_| BAD)?)
        {
            return Err(BAD.into());
        }
        let bytes = read(&dir.join(format!("{id}.aprint")), 160 * 1024 * 1024)?;
        if checksum(&bytes) != id {
            return Err(BAD.into());
        }
        let project: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        let run: Run = serde_json::from_value(data["run"].clone()).map_err(|_| BAD)?;
        let mut next = Engine::new();
        let mut info=next.load(&json!({"source":project["source"],"name":project["name"],"profile":project["profile"],"stock":data["extra"]["stock"]}))?;
        let j = next.job.as_ref().ok_or(BAD)?;
        validate(j, &run, &data["extra"])?;
        let t = run.through;
        if signature(j, t) != data["signature"] {
            return Err(BAD.into());
        }
        info["initial"] = json!(t);
        info["initialStats"] = run.state(j, t, true);
        info["extra"] = data["extra"].clone();
        let s = &info["initialStats"];
        info["recovery"] = json!({"door":data["door"],"fault":data["fault"],"empty":run.empty,
            "line":s["line"],"layer":s["layer"],"position":s["pos"],"tool":s["tool"],
            "bare":s["cycle"]["empty"]==true,"mode":s["mode"]});
        next.run = run;
        next.recovery_id = Some(id.to_owned());
        *self = next;
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "axis-resume-{}-{}-{}",
            std::process::id(),
            id,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    fn fixture() -> (Engine, Value) {
        let mut e = Engine::new();
        e.load(&json!({"name":"恢复用例","source":{"code":"M109 S210\nM83\nG0 X10 Y10 Z0.2\nG1 X160 E5 F1200\nT1\n"}})).unwrap();
        let mut stock = ["PLA"; 9];
        stock[7] = "TPU 75A";
        (
            e,
            json!({"door":false,"fault":"","extra":{"stock":stock,"grams":vec![1000.;9],"dry":[0,0]}}),
        )
    }
    fn cleanup(dir: &Path) {
        let path = dir.join("current.json");
        if let Some(id) = previous(&path) {
            let _ = fs::remove_file(dir.join(format!("{id}.aprint")));
        }
        let _ = fs::remove_file(path);
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn interrupted_phases_and_ordinary_open() {
        let (mut e, mut q) = fixture();
        let dir = temp();
        assert!(e.checkpoint(&q, &dir).is_err());
        let j = e.job.as_ref().unwrap();
        let start = j.steps[j.swaps[0]].start;
        let total = j.total;
        for t in [start - 1., start + 2.6, total - 1.] {
            e.run.through = t;
            q["door"] = json!(true);
            q["fault"] = json!("前门打开");
            e.checkpoint(&q, &dir).unwrap();
            let mut new = Engine::new();
            let info = new.recover(&dir).unwrap();
            assert_eq!(info["initial"], t);
            assert_eq!(info["recovery"]["door"], true);
            assert_eq!(info["recovery"]["fault"], "前门打开");
            assert_eq!(info["initialStats"]["completed"], false);
            assert_eq!(
                info["initialStats"]["used"],
                info["initialStats"]["executedUsed"]
            );
            let file = dir.join(format!("{}.aprint", new.recovery_id.unwrap()));
            let reopened = Engine::new().load(&json!({"open":file})).unwrap();
            assert_eq!(reopened["initialStats"]["executedThrough"], 0.);
        }
        e.run.through = total;
        e.checkpoint(&q, &dir).unwrap();
        assert!(!dir.join("current.json").exists());
        cleanup(&dir);
    }
    #[test]
    fn out_of_stock_survives_and_corruption_fails_closed() {
        let (mut e, mut q) = fixture();
        let dir = temp();
        let (at, n) = e.job.as_ref().unwrap().exhaustion([0.; 9]).unwrap();
        e.run.through = at;
        e.run.empty = Some(n);
        q["extra"]["grams"][0] = json!(0.);
        e.checkpoint(&q, &dir).unwrap();
        let mut new = Engine::new();
        assert_eq!(new.recover(&dir).unwrap()["recovery"]["empty"], 0);
        let file = dir.join("current.json");
        let original = fs::read(&file).unwrap();
        let mut d: Value = serde_json::from_slice(&original).unwrap();
        d["data"]["run"]["through"] = json!(100.);
        fs::write(&file, serde_json::to_vec(&d).unwrap()).unwrap();
        assert!(new.recover(&dir).is_err());
        assert_eq!(new.run.through, at);
        fs::write(&file, original).unwrap();
        let source = dir.join(format!("{}.aprint", e.recovery_id.unwrap()));
        fs::write(source, b"bad data").unwrap();
        assert!(new.recover(&dir).is_err());
        cleanup(&dir);
    }
}
