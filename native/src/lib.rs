pub mod calibration;
mod execution;
mod recovery;
mod save;
use std::io::Write;
pub mod fdm;
pub mod generate;
mod inspect;
mod machine;
mod quality;
pub mod render;
mod support;
mod surface;
pub mod threemf;
mod walls;
use fdm::Job;
use generate::Profile;
use render::{Renderer, View};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ffi::{c_char, CStr, CString},
    fs,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, LazyLock, Mutex, Weak,
    },
};

#[derive(Clone)]
pub(crate) struct PlateMesh {
    pub name: String,
    pub bytes: Vec<u8>,
    pub tool: u8,
    pub offset: Option<[f32; 2]>,
}

// Keep raw STL/3MF bytes in memory to avoid base64 encode/decode overhead on open and rebuild;
// serialize to JSON base64 only when writing .aprint project or recovery files.
pub(crate) enum InputSource {
    Json(Value),
    Stl(Vec<u8>),
    Plate(Vec<PlateMesh>),
}
impl InputSource {
    fn from_json(v: Value) -> Result<Self, String> {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        if let Some(arr) = v["plate"].as_array() {
            let mut items = Vec::with_capacity(arr.len());
            for item in arr {
                let b64 = item["stl"].as_str().ok_or("多件排盘数据损坏")?;
                let bytes = STANDARD.decode(b64).map_err(|_| "多件模型数据损坏")?;
                let name = item["name"].as_str().unwrap_or("模型").to_owned();
                let tool = item["tool"].as_u64().unwrap_or(0).min(8) as u8;
                let offset = item["offset"].as_array().and_then(|a| {
                    if a.len() == 2 {
                        Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32])
                    } else {
                        None
                    }
                });
                items.push(PlateMesh {
                    name,
                    bytes,
                    tool,
                    offset,
                });
            }
            Ok(Self::Plate(items))
        } else if let Some(b64) = v["stl"].as_str() {
            let bytes = STANDARD.decode(b64).map_err(|_| "STL 数据损坏")?;
            Ok(Self::Stl(bytes))
        } else {
            Ok(Self::Json(v))
        }
    }
    fn sample_id(&self) -> Option<usize> {
        match self {
            Self::Json(v) => v["id"]
                .as_u64()
                .filter(|i| *i < generate::SAMPLE_COUNT as u64)
                .map(|i| i as usize),
            Self::Stl(_) | Self::Plate(_) => None,
        }
    }
    fn is_stl(&self) -> bool {
        matches!(self, Self::Stl(_) | Self::Plate(_))
    }
    fn is_code(&self) -> bool {
        matches!(self, Self::Json(v) if v["code"].is_string())
    }
    pub(crate) fn to_json(&self) -> Value {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        match self {
            Self::Json(v) => v.clone(),
            Self::Stl(bytes) => json!({"stl": STANDARD.encode(bytes)}),
            Self::Plate(items) => json!({
                "plate": items.iter().map(|it| json!({
                    "name": it.name,
                    "stl": STANDARD.encode(&it.bytes),
                    "tool": it.tool,
                    "offset": it.offset,
                })).collect::<Vec<_>>()
            }),
        }
    }
}

// Let replacement workers reuse the exact imported bytes without blocking
// the UI, reading a changed file or sending the mesh through Dart.
static INPUTS: LazyLock<Mutex<HashMap<u64, Weak<InputSource>>>> = LazyLock::new(Default::default);
static NEXT_INPUT: AtomicU64 = AtomicU64::new(1);
static GPU_POOL: LazyLock<Mutex<Option<Renderer>>> = LazyLock::new(Default::default);
static GPU_WARMING: LazyLock<Mutex<Option<std::thread::JoinHandle<()>>>> =
    LazyLock::new(Default::default);

fn warm_gpu_async() {
    if let Ok(mut guard) = GPU_WARMING.lock() {
        if guard.is_none() && GPU_POOL.lock().is_ok_and(|p| p.is_none()) {
            *guard = Some(std::thread::spawn(|| {
                if let Some(r) = Renderer::new() {
                    if let Ok(mut pool) = GPU_POOL.lock() {
                        if pool.is_none() {
                            *pool = Some(r);
                        }
                    }
                }
            }));
        }
    }
}

fn take_or_create_gpu() -> Option<Renderer> {
    if let Ok(mut pool) = GPU_POOL.lock() {
        if let Some(r) = pool.take() {
            return Some(r);
        }
    }
    let handle = GPU_WARMING.lock().ok().and_then(|mut g| g.take());
    if let Some(h) = handle {
        let _ = h.join();
    }
    if let Ok(mut pool) = GPU_POOL.lock() {
        if let Some(r) = pool.take() {
            return Some(r);
        }
    }
    Renderer::new()
}
struct PooledGpu(Option<Renderer>);
impl Drop for PooledGpu {
    fn drop(&mut self) {
        if let Some(mut gpu) = self.0.take() {
            gpu.clear();
            if let Ok(mut pool) = GPU_POOL.lock() {
                if pool.is_none() {
                    *pool = Some(gpu);
                }
            }
        }
    }
}
pub struct Engine {
    gpu: PooledGpu,
    job: Option<Job>,
    profile: Profile,
    source: Arc<InputSource>,
    name: String,
    run: execution::Run,
    recovery_id: Option<String>,
    budget: Option<([f64; 9], Option<(f64, usize)>)>,
}
impl Engine {
    fn new() -> Self {
        Self {
            gpu: PooledGpu(None),
            job: None,
            profile: Profile::default(),
            source: Arc::new(InputSource::Json(Value::Null)),
            name: String::new(),
            run: Default::default(),
            recovery_id: None,
            budget: None,
        }
    }
    fn load(&mut self, q: &Value) -> Result<Value, String> {
        let mut p: Profile = if q["profile"].is_null() {
            q["source"]["id"]
                .as_u64()
                .map_or_else(Profile::default, |n| generate::preset(n as usize))
        } else {
            serde_json::from_value(q["profile"].clone()).map_err(|e| e.to_string())?
        };
        let mut name = q["name"].as_str().unwrap_or("未命名").to_owned();
        let mut loaded_source: Option<InputSource> = if q["source"].is_null() {
            None
        } else {
            Some(InputSource::from_json(q["source"].clone())?)
        };
        let mut time = q["time"].as_f64();
        let mut extra = Value::Null;
        if let Some(path) = q["open"].as_str() {
            let file = fs::File::open(path).map_err(|e| e.to_string())?;
            if file.metadata().map_err(|e| e.to_string())?.len()
                > if path.to_lowercase().ends_with(".aprint") {
                    160
                } else {
                    64
                } * 1024
                    * 1024
            {
                return Err("文件体积过大".into());
            }
            let data = fs::read(path).map_err(|e| e.to_string())?;
            let lower = path.to_lowercase();
            if lower.ends_with(".aprint") {
                let doc: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
                if doc["format"] != "AXIS-PRINT-1" {
                    return Err("工程版本不兼容".into());
                }
                name = doc["name"].as_str().unwrap_or("未命名").into();
                loaded_source = Some(InputSource::from_json(doc["source"].clone())?);
                p = serde_json::from_value(doc["profile"].clone()).map_err(|e| e.to_string())?;
                time = doc["time"].as_f64();
                extra = doc["extra"].clone();
            } else if lower.ends_with(".stl") || lower.ends_with(".3mf") {
                loaded_source = Some(InputSource::Stl(data));
            } else {
                loaded_source = Some(InputSource::Json(
                    json!({"code":String::from_utf8(data).map_err(|_|"仅支持 UTF-8 文本 G-code")?}),
                ));
            }
        }
        let base_source = if let Some(key) = q["snapshot"].as_u64() {
            INPUTS
                .lock()
                .unwrap()
                .get(&key)
                .and_then(Weak::upgrade)
                .ok_or("源任务已释放，请重新打开文件")?
        } else if let Some(src) = loaded_source {
            Arc::new(src)
        } else {
            name = self.name.clone();
            self.source.clone()
        };

        // Optional multi-model plate operations: append file, auto-arrange, set tool, remove.
        let mut source = base_source;
        let is_plate_mutation = q["append"].is_string() || q["plateOp"].is_string();
        if is_plate_mutation {
            let mut items: Vec<PlateMesh> = match source.as_ref() {
                InputSource::Plate(v) => v.clone(),
                InputSource::Stl(bytes) => vec![PlateMesh {
                    name: q["baseName"]
                        .as_str()
                        .unwrap_or(&name)
                        .to_owned(),
                    bytes: bytes.clone(),
                    tool: 0,
                    offset: None,
                }],
                InputSource::Json(_) => Vec::new(),
            };
            if let Some(append_path) = q["append"].as_str() {
                let file = fs::File::open(append_path).map_err(|e| e.to_string())?;
                if file.metadata().map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024 {
                    return Err("文件体积过大".into());
                }
                let lower = append_path.to_lowercase();
                if !lower.ends_with(".stl") && !lower.ends_with(".3mf") {
                    return Err("多件排盘仅支持追加 STL 或 3MF 模型".into());
                }
                let data = fs::read(append_path).map_err(|e| e.to_string())?;
                let used: [bool; 9] = {
                    let mut u = [false; 9];
                    for it in &items {
                        u[(it.tool as usize).min(8)] = true;
                    }
                    u
                };
                let next_tool = q["tool"]
                    .as_u64()
                    .map(|t| t.min(8) as u8)
                    .unwrap_or_else(|| {
                        used.iter()
                            .position(|&b| !b)
                            .unwrap_or(items.len() % 9) as u8
                    });
                let item_name = q["appendName"]
                    .as_str()
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        std::path::Path::new(append_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("新增模型")
                            .to_owned()
                    });
                // Clear offsets so all items auto-arrange cleanly together.
                for it in &mut items {
                    it.offset = None;
                }
                items.push(PlateMesh {
                    name: item_name,
                    bytes: data,
                    tool: next_tool,
                    offset: None,
                });
                name = format!("多件排盘 ({} 件)", items.len());
            }
            if let Some(op) = q["plateOp"].as_str() {
                match op {
                    "auto_arrange" => {
                        for it in &mut items {
                            it.offset = None;
                        }
                    }
                    "set_tool" => {
                        if let (Some(idx), Some(t)) = (q["index"].as_u64(), q["tool"].as_u64()) {
                            if let Some(it) = items.get_mut(idx as usize) {
                                it.tool = t.min(8) as u8;
                            }
                        }
                    }
                    "remove" => {
                        if let Some(idx) = q["index"].as_u64() {
                            if (idx as usize) < items.len() && items.len() > 1 {
                                items.remove(idx as usize);
                                for it in &mut items {
                                    it.offset = None;
                                }
                                name = if items.len() == 1 {
                                    items[0].name.clone()
                                } else {
                                    format!("多件排盘 ({} 件)", items.len())
                                };
                            }
                        }
                    }
                    _ => {}
                }
            }
            if items.is_empty() {
                return Err("排盘列表为空".into());
            }
            source = Arc::new(InputSource::Plate(items));
        }

        if q["rebuild"] == true {
            p = serde_json::from_value(q["profile"].clone()).map_err(|e| e.to_string())?;
            extra = Value::Null;
            time = q["time"].as_f64();
        }
        p.check()?;
        let mut surface = None;
        let mut plate_info = Value::Null;
        let mut j = if let Some(id) = source.sample_id() {
            let prog = generate::sample_direct(id, &p)?;
            Job::simulation_direct(prog, &p)?
        } else {
            match source.as_ref() {
                InputSource::Stl(bytes) => {
                    let out = generate::slice_mesh_direct(bytes, &p, Some(&mut surface))?;
                    if q["rebuild"] != true && q["open"].is_string() {
                        for (k, c) in out.palette.into_iter().enumerate() {
                            if let Some(rgb) = c {
                                p.colors[k] = rgb;
                            }
                        }
                    }
                    plate_info = json!([{"name": name, "tool": 0, "offset": [165.0, 160.0]}]);
                    Job::simulation_direct(out.program, &p)?
                }
                InputSource::Plate(items) => {
                    let inputs: Vec<generate::PlateInput<'_>> = items
                        .iter()
                        .map(|it| generate::PlateInput {
                            bytes: &it.bytes,
                            tool_override: Some(it.tool),
                            offset: it.offset,
                        })
                        .collect();
                    let (out, offsets) =
                        generate::slice_plate_direct(&inputs, &p, Some(&mut surface))?;
                    let updated: Vec<PlateMesh> = items
                        .iter()
                        .zip(&offsets)
                        .map(|(it, &off)| PlateMesh {
                            name: it.name.clone(),
                            bytes: it.bytes.clone(),
                            tool: it.tool,
                            offset: Some(off),
                        })
                        .collect();
                    plate_info = json!(updated
                        .iter()
                        .map(|it| json!({"name": it.name, "tool": it.tool, "offset": it.offset}))
                        .collect::<Vec<_>>());
                    source = Arc::new(InputSource::Plate(updated));
                    Job::simulation_direct(out.program, &p)?
                }
                InputSource::Json(v) => {
                    let code = v["code"].as_str().ok_or("无效工程")?.to_owned();
                    Job::simulation_owned(code, &p)?
                }
            }
        };
        if let Some(mesh) = surface {
            mesh.attach(&mut j);
        }
        j.assess(if extra["stock"].is_array() {
            &extra["stock"]
        } else {
            &q["stock"]
        });
        let mut info = j.info();
        self.recovery_id = None;
        self.budget = None;
        self.run = Default::default();
        let program = info["programEnd"].as_f64().unwrap();
        if q["rebuild"] != true
            && q["open"].is_string()
            && extra.get("cycleVersion").is_none()
            && time.is_some_and(|t| t >= program - 0.0001)
        {
            time = Some(j.total);
        }
        info["profile"] = json!(p);
        info["name"] = json!(name);
        info["extra"] = extra;
        info["isStl"] = json!(source.is_stl());
        info["isCode"] = json!(source.is_code());
        if !plate_info.is_null() {
            info["plate"] = plate_info;
        }
        info["initial"] = json!(time
            .unwrap_or(if q["fraction"].as_f64() == Some(1.) {
                j.total
            } else {
                program * q["fraction"].as_f64().unwrap_or(0.)
            })
            .clamp(0., j.total));
        if (info["initial"].as_f64().unwrap() - j.total).abs() < 1e-8 {
            info["initial"] = json!(j.total);
        }
        info["initialStats"] = self.run.state(&j, info["initial"].as_f64().unwrap(), false);
        if let Some(g) = &mut self.gpu.0 {
            g.clear()
        }
        self.job = Some(j);
        self.name = name;
        let key = NEXT_INPUT.fetch_add(1, Ordering::Relaxed);
        {
            let mut inputs = INPUTS.lock().unwrap();
            inputs.retain(|_, v| v.strong_count() > 0);
            inputs.insert(key, Arc::downgrade(&source));
        }
        info["snapshot"] = json!(key);
        self.source = source;
        self.profile = p;
        Ok(info)
    }
    fn command(
        &mut self,
        q: Value,
        buf: *mut u8,
        sink: Option<&AxisTextureSink>,
    ) -> Result<Value, String> {
        if q["op"] == "checkpoint" || q["op"] == "recover" {
            let dir = std::path::Path::new(q["dir"].as_str().ok_or("缺少续打目录")?);
            return if q["op"] == "recover" {
                self.recover(dir)
            } else {
                self.checkpoint(&q, dir)
            };
        }
        if q["op"] == "load" {
            return self.load(&q);
        }
        if q["op"] == "material" {
            let j = self.job.as_mut().ok_or("请打开工程")?;
            if self.run.through > 0. {
                return Err("执行中不可修改材料".into());
            }
            j.assess(&q["stock"]);
            if let Some(g) = &mut self.gpu.0 {
                g.clear_colors();
            }
            return Ok(j.quality.clone());
        }
        let j = self.job.as_ref().ok_or("请打开工程")?;
        let mut t = q["time"].as_f64().unwrap_or(0.).clamp(0., j.total);
        // Dart's shortest round-trip decimal and existing saved projects
        // can land a few ulps below the last frame.
        if (t - j.total).abs() < 1e-8 {
            t = j.total;
        }
        let nr = |k: &str| q[k].as_u64().map(|v| v as usize);
        if let Some(i) = nr("layer") {
            t = j.steps[j.layers[i.clamp(1, j.layers.len()) - 1]].start
        }
        if let Some(i) = nr("step") {
            t = j.steps[i.min(j.steps.len() - 1)].start
        }
        if let Some(i) = nr("line") {
            t = j.steps[j
                .steps
                .partition_point(|a| a.line < i)
                .min(j.steps.len() - 1)]
            .start
        }
        if q["end"] == true {
            if let Some(line) = nr("line") {
                let k = j.steps.partition_point(|s| s.line <= line);
                if k > 0 && j.steps[k - 1].line == line {
                    let s = j.steps[k - 1];
                    t = s.start + 0.9999 * (s.end - s.start);
                }
            }
        }
        match q["op"].as_str() {
            Some("survey") => {
                let setup: calibration::Setup =
                    serde_json::from_value(q["setup"].clone()).map_err(|e| e.to_string())?;
                setup.check()?;
                Ok(setup.survey(j).0)
            }
            Some("changer") => self.run.control(j, &q),
            Some("save") => {
                let path = q["path"].as_str().ok_or("文件名为空")?;
                let data = match q["kind"].as_str() {
                    Some("code") => {
                        let used_mm3: f64 = j.usage.iter().sum();
                        let pat = ["Lines", "Grid", "Triangles", "Gyroid"]
                            [(self.profile.infill_pattern as usize).min(3)];
                        let sup = if !self.profile.support {
                            "none"
                        } else if self.profile.support_mode == 1 {
                            "everywhere"
                        } else {
                            "buildplate"
                        };
                        let meta = format!(
                            "; Generated by AXIS PRINT 2.0 (H3C Multi-Head Simulator)\n\
                             ; job_name = {}\n\
                             ; layers = {} | segments = {} | tool_changes = {}\n\
                             ; layer_height = {:.2} mm | walls = {} | infill = {:.0}% ({}) | support = {} (T{})\n\
                             ; bed_temp = {:.0} C | chamber_temp = {:.0} C | speed = {:.0} mm/s | fan = {:.0}%\n\
                             ; estimated_time_s = {:.1} | filament_used_mm3 = {:.1}\n",
                            self.name,
                            j.layers.len(),
                            j.steps.len(),
                            j.swaps.len(),
                            self.profile.height,
                            self.profile.walls,
                            self.profile.fill,
                            pat,
                            sup,
                            self.profile.support_tool,
                            self.profile.bed,
                            self.profile.chamber,
                            self.profile.speed,
                            self.profile.fan,
                            j.total,
                            used_mm3,
                        );
                        let mut bytes = meta.into_bytes();
                        bytes.extend_from_slice(j.code.join("\n").as_bytes());
                        bytes
                    }
                    Some("report") => serde_json::to_vec_pretty(
                        &self.run.report(j, t, &q, &self.name, &self.profile),
                    )
                    .map_err(|e| e.to_string())?,
                    _ => serde_json::to_vec(&json!({"format":"AXIS-PRINT-1","name":self.name,"profile":self.profile,"source":self.source.to_json(),"time":t,"extra":q["extra"]})).unwrap(),
                };
                if data.len() > 160 * 1024 * 1024 {
                    return Err("超出工程容量".into());
                }
                save::replace(path.as_ref(), |file| file.write_all(&data))
                    .map_err(|e| e.to_string())?;
                Ok(json!({"saved":true}))
            }
            Some("export_video") => {
                let path = q["path"].as_str().ok_or("输出路径为空")?;
                let w = (nr("w").unwrap_or(1280).clamp(320, 1920) / 64) * 64;
                let h = (nr("h").unwrap_or(720).clamp(240, 1080) / 2) * 2;
                let frames = nr("frames").unwrap_or(120).clamp(12, 600);
                let fps = nr("fps").unwrap_or(30).clamp(10, 60);
                let view: View = if q["camera"].is_object() {
                    serde_json::from_value(q["camera"].clone()).map_err(|e| e.to_string())?
                } else {
                    View {
                        view: 4,
                        ..View::default()
                    }
                };
                if self.gpu.0.is_none() {
                    self.gpu.0 = take_or_create_gpu();
                }
                let gpu = self.gpu.0.as_mut().ok_or("无法初始化 wgpu，请检查显卡驱动")?;
                let mut frame_buf = vec![0u8; w * h * 4];
                let end_t = j.tail.map(|n| j.steps[n].start).unwrap_or(j.total);

                // Try streaming raw RGBA frames straight into ffmpeg to encode H.264 MP4.
                let mut cmd = std::process::Command::new("ffmpeg");
                cmd.args([
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-s",
                    &format!("{w}x{h}"),
                    "-r",
                    &fps.to_string(),
                    "-i",
                    "-",
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    "20",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                    path,
                ])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());

                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
                }

                if let Ok(mut child) = cmd.spawn() {
                    let mut stdin = child.stdin.take().ok_or("无法打开 ffmpeg 输入流")?;
                    for k in 0..frames {
                        let frac = k as f64 / (frames - 1).max(1) as f64;
                        let ft = (end_t * frac).clamp(0., j.total);
                        gpu.draw(j, ft, &view, w as u32, h as u32, &mut frame_buf)?;
                        stdin
                            .write_all(&frame_buf)
                            .map_err(|e| format!("写入视频帧失败: {e}"))?;
                    }
                    drop(stdin);
                    let status = child.wait().map_err(|e| e.to_string())?;
                    if !status.success() {
                        return Err("ffmpeg 编码失败，请检查输出路径与权限".into());
                    }
                    Ok(json!({"saved": true, "mode": "mp4", "frames": frames, "path": path}))
                } else {
                    // Fallback when ffmpeg is absent: write clean numbered PPM frame sequence.
                    let out_dir = std::path::Path::new(path).with_extension("frames");
                    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
                    let hdr = format!("P6\n{w} {h}\n255\n");
                    let mut rgb = Vec::with_capacity(hdr.len() + w * h * 3);
                    for k in 0..frames {
                        let frac = k as f64 / (frames - 1).max(1) as f64;
                        let ft = (end_t * frac).clamp(0., j.total);
                        gpu.draw(j, ft, &view, w as u32, h as u32, &mut frame_buf)?;
                        rgb.clear();
                        rgb.extend_from_slice(hdr.as_bytes());
                        for px in frame_buf.chunks_exact(4) {
                            rgb.extend_from_slice(&px[..3]);
                        }
                        fs::write(out_dir.join(format!("frame_{k:04}.ppm")), &rgb)
                            .map_err(|e| e.to_string())?;
                    }
                    Ok(json!({
                        "saved": true,
                        "mode": "frames",
                        "frames": frames,
                        "path": out_dir.to_string_lossy()
                    }))
                }
            }
            Some("draw") => {
                let w = nr("w").unwrap_or_default();
                let h = nr("h").unwrap_or_default();
                if w == 0
                    || h == 0
                    || w % 64 != 0
                    || w > 4096
                    || h > 4096
                    || (buf.is_null() && sink.is_none())
                {
                    return Err("视口尺寸无效".into());
                }
                let mut empty = None;
                if let Ok(limits) = serde_json::from_value::<[f64; 9]>(q["budget"].clone()) {
                    if self.budget.is_none_or(|(b, _)| b != limits) {
                        self.budget = Some((limits, j.exhaustion(limits)));
                    }
                    if let Some((at, n)) =
                        self.budget.and_then(|(_, b)| b).filter(|(at, _)| *at <= t)
                    {
                        t = at;
                        empty = Some(n);
                    }
                }
                // Stage interlocks before rendering and commit only after a successful draw.
                let mut pending = self.run.clone();
                let at = pending.advance(j, &q, t, empty);
                if let Some(actual) = at {
                    t = actual;
                    if pending.changer.blocked() {
                        empty = None;
                    }
                }
                let mut view: View =
                    serde_json::from_value(q["camera"].clone()).map_err(|e| e.to_string())?;
                view.alarm_slot = pending.changer.indicator(t);
                if self.gpu.0.is_none() {
                    self.gpu.0 = take_or_create_gpu();
                }
                let gpu = self
                    .gpu
                    .0
                    .as_mut()
                    .ok_or("无法初始化 wgpu，请检查显卡驱动")?;
                let mut used_gpu_surface = false;
                if let Some(s) = sink {
                    #[cfg(target_os = "windows")]
                    if let Some(present_d3d12) = s.present_d3d12 {
                        used_gpu_surface = gpu.draw_d3d12(
                            j,
                            t,
                            &view,
                            w as u32,
                            h as u32,
                            |dev, queue, res| unsafe {
                                present_d3d12(s.ctx, dev, queue, res, w, h) != 0
                            },
                        )?;
                    }
                    #[cfg(target_os = "macos")]
                    if let Some(present_gpu) = s.present_d3d12 {
                        used_gpu_surface = gpu.draw_metal(
                            j,
                            t,
                            &view,
                            w as u32,
                            h as u32,
                            |dev, queue, tex| unsafe {
                                present_gpu(s.ctx, dev, queue, tex, w, h) != 0
                            },
                        )?;
                    }
                    if !used_gpu_surface {
                        let dst = unsafe { (s.acquire)(s.ctx, w, h) };
                        if dst.is_null() {
                            return Err("纹理缓冲区分配失败".into());
                        }
                        gpu.draw(j, t, &view, w as u32, h as u32, unsafe {
                            std::slice::from_raw_parts_mut(dst, w * h * 4)
                        })?;
                        unsafe { (s.present)(s.ctx, w, h) };
                    }
                } else {
                    gpu.draw(j, t, &view, w as u32, h as u32, unsafe {
                        std::slice::from_raw_parts_mut(buf, w * h * 4)
                    })?;
                }
                self.run = pending;
                let running = at.is_some();
                let mut stats = self.run.state(
                    j,
                    t,
                    running || (q["execution"] == true && !q["from"].is_number()),
                );
                stats["empty"] = json!(empty);
                if sink.is_some() {
                    stats["gpu"] = json!(used_gpu_surface);
                }
                Ok(stats)
            }
            _ => Ok(self.run.state(j, t, false)),
        }
    }
}
#[repr(C)]
pub struct AxisTextureSink {
    pub acquire: unsafe extern "C" fn(*mut std::ffi::c_void, usize, usize) -> *mut u8,
    pub present: unsafe extern "C" fn(*mut std::ffi::c_void, usize, usize),
    pub present_d3d12: Option<
        unsafe extern "C" fn(
            *mut std::ffi::c_void,
            *mut std::ffi::c_void,
            *mut std::ffi::c_void,
            *mut std::ffi::c_void,
            usize,
            usize,
        ) -> i32,
    >,
    pub ctx: *mut std::ffi::c_void,
}

#[no_mangle]
pub extern "C" fn print_create() -> *mut Engine {
    warm_gpu_async();
    Box::into_raw(Box::new(Engine::new()))
}
/// # Safety
/// Caller supplies a live engine on a single thread, NUL-terminated JSON and w*h*4 writable bytes for draw.
#[no_mangle]
pub unsafe extern "C" fn print_request(
    ptr: *mut Engine,
    input: *const c_char,
    buf: *mut u8,
) -> *mut c_char {
    let r = catch_unwind(AssertUnwindSafe(|| {
        let q: Value =
            serde_json::from_slice(CStr::from_ptr(input).to_bytes()).map_err(|e| e.to_string())?;
        (*ptr).command(q, buf, None)
    }))
    .unwrap_or_else(|_| Err("仿真内核异常，请重新加载任务".into()))
    .unwrap_or_else(|e| json!({"error":e}));
    CString::new(r.to_string()).unwrap().into_raw()
}
/// # Safety
/// Caller supplies a live engine on a single thread, NUL-terminated JSON, and a valid AxisTextureSink pointer.
#[no_mangle]
pub unsafe extern "C" fn print_request_sink(
    ptr: *mut Engine,
    input: *const c_char,
    sink: *const AxisTextureSink,
) -> *mut c_char {
    let r = catch_unwind(AssertUnwindSafe(|| {
        let q: Value =
            serde_json::from_slice(CStr::from_ptr(input).to_bytes()).map_err(|e| e.to_string())?;
        let sink_ref = if sink.is_null() { None } else { Some(&*sink) };
        (*ptr).command(q, std::ptr::null_mut(), sink_ref)
    }))
    .unwrap_or_else(|_| Err("仿真内核异常，请重新加载任务".into()))
    .unwrap_or_else(|e| json!({"error":e}));
    CString::new(r.to_string()).unwrap().into_raw()
}
/// # Safety
/// Free each string returned by print_request exactly once.
#[no_mangle]
pub unsafe extern "C" fn print_free(p: *mut c_char) {
    drop(CString::from_raw(p))
}
/// # Safety
/// Destroy the handle returned by print_create once after the last request.
#[no_mangle]
pub unsafe extern "C" fn print_destroy(p: *mut Engine) {
    drop(Box::from_raw(p))
}

#[cfg(test)]
mod direct_parity_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn direct_sample_matches_text_pipeline() {
        let mut total_direct_ms = 0.0f64;
        for id in 0..generate::SAMPLE_COUNT {
            let p = generate::preset(id);
            let t0 = Instant::now();
            let prog = generate::sample_direct(id, &p).unwrap();
            let direct = Job::simulation_direct(prog, &p).unwrap();
            total_direct_ms += t0.elapsed().as_secs_f64() * 1000.0;

            let text_code = generate::sample(id, &p).unwrap();
            let parsed = Job::simulation_owned(text_code, &p).unwrap();

            assert_eq!(direct.steps.len(), parsed.steps.len(), "sample {id} steps");
            assert_eq!(
                direct.layers.len(),
                parsed.layers.len(),
                "sample {id} layers"
            );
            assert_eq!(direct.swaps.len(), parsed.swaps.len(), "sample {id} swaps");
            assert_eq!(direct.code.len(), parsed.code.len(), "sample {id} code len");
            assert_eq!(direct.blocked, parsed.blocked, "sample {id} blocked");
            assert_eq!(direct.warn_count, parsed.warn_count, "sample {id} warns");
            assert!(
                (direct.total - parsed.total).abs() < 1e-3,
                "sample {id} total: {} vs {}",
                direct.total,
                parsed.total
            );
            for k in 0..9 {
                assert!(
                    (direct.usage[k] - parsed.usage[k]).abs() < 1e-2,
                    "sample {id} usage[{k}]"
                );
                assert!(
                    (direct.deposited[k] - parsed.deposited[k]).abs() < 1e-2,
                    "sample {id} deposited[{k}]"
                );
            }
            let mid = direct.code.len() / 2;
            assert_eq!(
                direct.code.slice(mid..mid + 7),
                parsed.code.slice(mid..mid + 7),
                "sample {id} code slice"
            );
        }
        eprintln!("ALL 12 SAMPLES DIRECT (gen+sim): {total_direct_ms:.2}ms");
    }
}
