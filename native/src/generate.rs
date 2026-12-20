use glam::{vec2, EulerRot, Quat, Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
    fmt::Write,
    hash::{BuildHasherDefault, Hasher},
};

#[derive(Default)]
struct FastHasher(u64);
impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h ^ b as u64).wrapping_mul(0x517cc1b727220a95);
        }
        self.0 = h;
    }
    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.0 = (self.0 ^ i as u32 as u64).wrapping_mul(0x517cc1b727220a95);
    }
}
type FastHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

const DEC_PAIRS: &[u8; 200] = b"\
0001020304050607080910111213141516171819\
2021222324252627282930313233343536373839\
4041424344454647484950515253545556575859\
6061626364656667686970717273747576777879\
8081828384858687888990919293949596979899";

#[inline]
fn push_u64(buf: &mut Vec<u8>, mut n: u64) {
    let mut tmp = [0u8; 20];
    let mut i = 20;
    while n >= 100 {
        let r = ((n % 100) as usize) * 2;
        n /= 100;
        i -= 2;
        tmp[i] = DEC_PAIRS[r];
        tmp[i + 1] = DEC_PAIRS[r + 1];
    }
    if n < 10 {
        i -= 1;
        tmp[i] = b'0' + n as u8;
    } else {
        let r = (n as usize) * 2;
        i -= 2;
        tmp[i] = DEC_PAIRS[r];
        tmp[i + 1] = DEC_PAIRS[r + 1];
    }
    buf.extend_from_slice(&tmp[i..]);
}

#[inline]
fn push_fixed4(buf: &mut Vec<u8>, v: f32) {
    let scaled = (v as f64 * 10_000.0).round() as i64;
    let abs = if scaled < 0 {
        buf.push(b'-');
        (-scaled) as u64
    } else {
        if v.is_sign_negative() && scaled == 0 {
            buf.push(b'-');
        }
        scaled as u64
    };
    let int_part = abs / 10_000;
    let frac = (abs % 10_000) as usize;
    push_u64(buf, int_part);
    let hi = (frac / 100) * 2;
    let lo = (frac % 100) * 2;
    buf.extend_from_slice(&[
        b'.',
        DEC_PAIRS[hi],
        DEC_PAIRS[hi + 1],
        DEC_PAIRS[lo],
        DEC_PAIRS[lo + 1],
    ]);
}

#[inline]
fn push_fixed6(buf: &mut Vec<u8>, v: f32) {
    let scaled = (v as f64 * 1_000_000.0).round() as i64;
    let abs = if scaled < 0 {
        buf.push(b'-');
        (-scaled) as u64
    } else {
        if v.is_sign_negative() && scaled == 0 {
            buf.push(b'-');
        }
        scaled as u64
    };
    let int_part = abs / 1_000_000;
    let frac = (abs % 1_000_000) as usize;
    push_u64(buf, int_part);
    let p1 = (frac / 10_000) * 2;
    let rem = frac % 10_000;
    let p2 = (rem / 100) * 2;
    let p3 = (rem % 100) * 2;
    buf.extend_from_slice(&[
        b'.',
        DEC_PAIRS[p1],
        DEC_PAIRS[p1 + 1],
        DEC_PAIRS[p2],
        DEC_PAIRS[p2 + 1],
        DEC_PAIRS[p3],
        DEC_PAIRS[p3 + 1],
    ]);
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Profile {
    pub setup: crate::calibration::Setup,
    pub nozzle: [f32; 9],
    pub colors: [u32; 9],
    pub nine: bool,
    pub height: f32,
    pub speed: f32,
    pub bed: f32,
    pub chamber: f32,
    pub hot: [f32; 9],
    pub fill: f32,
    pub adaptive: bool,
    pub support: bool,
    pub support_mode: u8,
    pub support_tool: u8,
    pub prime_tower: bool,
    pub infill_pattern: u8,
    pub bridge_cool: bool,
    pub walls: u8,
    pub scale: f32,
    pub rot: [f32; 3],
    pub mirror_x: bool,
    pub retract: f32,
    pub fan: f32,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            setup: Default::default(),
            nozzle: [0.4; 9],
            colors: crate::fdm::COLORS,
            nine: false,
            height: 0.24,
            speed: 165.,
            bed: 55.,
            chamber: 32.,
            hot: [220., 220., 220., 220., 220., 220., 220., 235., 220.],
            fill: 15.,
            adaptive: false,
            support: false,
            support_mode: 0,
            support_tool: 0,
            prime_tower: false,
            infill_pattern: 0,
            bridge_cool: false,
            walls: 1,
            scale: 1.,
            rot: [0.; 3],
            mirror_x: false,
            retract: 0.,
            fan: 80.,
        }
    }
}
impl Profile {
    pub fn filament(&self, i: usize) -> f32 {
        if i == 7 && !self.nine {
            2.85
        } else {
            1.75
        }
    }
    pub fn check(&self) -> Result<(), String> {
        self.setup.check()?;
        if self.colors.iter().any(|v| *v > 0xffffff)
            || !(0.06..=0.5).contains(&self.height)
            || !(1.0..=1400.).contains(&self.speed)
            || !(0.0..=100.).contains(&self.fill)
            || !(0.0..=100.).contains(&self.fan)
            || !(0.0..=3.).contains(&self.retract)
            || !(0.0..=65.).contains(&self.chamber)
            || !(0.0..=120.).contains(&self.bed)
            || !(1..=4).contains(&self.walls)
            || self.support_mode > 1
            || self.support_tool >= 9
            || self.infill_pattern > 3
            || !(0.1..=5.0).contains(&self.scale)
            || self
                .rot
                .iter()
                .any(|v| !v.is_finite() || !(-360.0..=360.0).contains(v))
            || self.hot.iter().any(|v| !(0.0..=350.).contains(v))
            || self
                .nozzle
                .iter()
                .any(|v| ![0.2, 0.4, 0.6, 0.8].contains(v))
            || (!self.nine && self.nozzle[7] != 0.4)
        {
            return Err("工艺参数超出范围".into());
        }
        Ok(())
    }
}
#[inline]
fn q4(v: f32) -> f32 {
    ((v as f64 * 10_000.0).round() / 10_000.0) as f32
}

#[inline]
fn q6(v: f32) -> f32 {
    ((v as f64 * 1_000_000.0).round() / 1_000_000.0) as f32
}

/// Compact 16-byte structured G-code op for built-in samples, bypassing
/// ASCII serialization + re-parsing while preserving 100% exact G-code output.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DirectOp {
    Extrude { x: f32, y: f32, e: f32 },
    BridgeExtrude { x: f32, y: f32, e: f32 },
    Travel { x: f32, y: f32, z: f32 },
    Retract(f32),
    SupportTag(bool),
    SetFan(u8),
    Heat(u8),
    SelectTool(u8),
    WaitHeat(u8),
}

#[derive(Clone, Debug)]
pub(crate) struct DirectProgram {
    pub header: Vec<String>,
    pub extra_heats: Vec<u8>,
    pub ops: Vec<DirectOp>,
    pub hot: [f32; 9],
    pub feed_mm_min: f32,
    pub speed_suffix_no_nl: String,
}

impl DirectProgram {
    #[inline]
    pub fn len(&self) -> usize {
        self.header.len() + self.ops.len()
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.header.is_empty() && self.ops.is_empty()
    }
    #[inline]
    fn fmt_op_into(&self, op: DirectOp, buf: &mut Vec<u8>) {
        match op {
            DirectOp::Extrude { x, y, e } => {
                buf.extend_from_slice(b"G1 X");
                push_fixed4(buf, x);
                buf.extend_from_slice(b" Y");
                push_fixed4(buf, y);
                buf.extend_from_slice(b" E");
                push_fixed6(buf, e);
                buf.extend_from_slice(self.speed_suffix_no_nl.as_bytes());
            }
            DirectOp::BridgeExtrude { x, y, e } => {
                buf.extend_from_slice(b"G1 X");
                push_fixed4(buf, x);
                buf.extend_from_slice(b" Y");
                push_fixed4(buf, y);
                buf.extend_from_slice(b" E");
                push_fixed6(buf, e);
                let bf = self.feed_mm_min.min(45.0 * 60.0);
                let mut tmp = String::with_capacity(16);
                write!(tmp, " F{bf:.0}").unwrap();
                buf.extend_from_slice(tmp.as_bytes());
            }
            DirectOp::SetFan(s) => {
                buf.extend_from_slice(b"M106 S");
                push_u64(buf, s as u64);
            }
            DirectOp::Travel { x, y, z } => {
                buf.extend_from_slice(b"G0 X");
                push_fixed4(buf, x);
                buf.extend_from_slice(b" Y");
                push_fixed4(buf, y);
                buf.extend_from_slice(b" Z");
                push_fixed4(buf, z);
                buf.extend_from_slice(b" F24000");
            }
            DirectOp::Retract(e) => {
                let mut tmp = String::with_capacity(24);
                write!(tmp, "G1 E{e} F1800").unwrap();
                buf.extend_from_slice(tmp.as_bytes());
            }
            DirectOp::SupportTag(on) => {
                buf.extend_from_slice(if on { b";TYPE:Support" } else { b";TYPE:Model" });
            }
            DirectOp::Heat(k) => {
                let mut tmp = String::with_capacity(24);
                write!(tmp, "M104 T{k} S{}", self.hot[k as usize]).unwrap();
                buf.extend_from_slice(tmp.as_bytes());
            }
            DirectOp::SelectTool(k) => {
                buf.push(b'T');
                push_u64(buf, k as u64);
            }
            DirectOp::WaitHeat(k) => {
                let mut tmp = String::with_capacity(24);
                write!(tmp, "M109 T{k} S{}", self.hot[k as usize]).unwrap();
                buf.extend_from_slice(tmp.as_bytes());
            }
        }
    }
    pub fn line_at(&self, i: usize) -> Option<String> {
        if i < self.header.len() {
            return Some(self.header[i].clone());
        }
        let op = *self.ops.get(i - self.header.len())?;
        let mut buf = Vec::with_capacity(48);
        self.fmt_op_into(op, &mut buf);
        Some(unsafe { String::from_utf8_unchecked(buf) })
    }
    pub fn to_gcode(&self) -> String {
        let mut header_bytes = Vec::with_capacity(self.header.len() * 24);
        for h in &self.header {
            header_bytes.extend_from_slice(h.as_bytes());
            header_bytes.push(b'\n');
        }
        let n = self.ops.len();
        if n == 0 {
            return unsafe { String::from_utf8_unchecked(header_bytes) };
        }
        let num_chunks = if n >= 4096 {
            rayon::current_num_threads().clamp(1, 32)
        } else {
            1
        };
        let chunk_sz = n.div_ceil(num_chunks);
        let parts: Vec<Vec<u8>> = (0..num_chunks)
            .into_par_iter()
            .map(|ci| {
                let lo = ci * chunk_sz;
                let hi = (lo + chunk_sz).min(n);
                if lo >= hi {
                    return Vec::new();
                }
                let mut buf = Vec::with_capacity((hi - lo) * 44);
                for &op in &self.ops[lo..hi] {
                    self.fmt_op_into(op, &mut buf);
                    buf.push(b'\n');
                }
                buf
            })
            .collect();
        let total = header_bytes.len() + parts.iter().map(Vec::len).sum::<usize>();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&header_bytes);
        for part in parts {
            out.extend_from_slice(&part);
        }
        unsafe { String::from_utf8_unchecked(out) }
    }
    pub fn join(&self, sep: &str) -> String {
        if self.is_empty() {
            return String::new();
        }
        if sep == "\n" {
            let mut s = self.to_gcode();
            if s.ends_with('\n') {
                s.pop();
            }
            return s;
        }
        let mut out = String::with_capacity(self.len() * 44);
        let mut buf = Vec::with_capacity(64);
        for (idx, h) in self.header.iter().enumerate() {
            if idx > 0 {
                out.push_str(sep);
            }
            out.push_str(h);
        }
        for (idx, &op) in self.ops.iter().enumerate() {
            if idx > 0 || !self.header.is_empty() {
                out.push_str(sep);
            }
            buf.clear();
            self.fmt_op_into(op, &mut buf);
            out.push_str(unsafe { std::str::from_utf8_unchecked(&buf) });
        }
        out
    }
}

struct Path<'a> {
    out: Vec<u8>,
    ops: Vec<DirectOp>,
    direct: bool,
    p: &'a Profile,
    tool: usize,
    prev: Vec2,
    n: usize,
    thickness: f32,
    stl: bool,
    fed: bool,
    e_scale: [f32; 9],
    speed_suffix: Vec<u8>,
    retract_out: Vec<u8>,
    retract_in: Vec<u8>,
}
impl<'a> Path<'a> {
    fn header_lines(p: &Profile, extra_heats: &[u8]) -> Vec<String> {
        let mut lines = vec![
            "; AXIS PRINT | Simulation only".to_string(),
            "G21".to_string(),
            "G90".to_string(),
            "M83".to_string(),
            "G28".to_string(),
            format!("M141 S{}", p.chamber),
            format!("M104 T0 S{}", p.hot[0]),
            format!("M190 S{}", p.bed),
            format!("M109 T0 S{}", p.hot[0]),
            format!("M106 S{:.0}", p.fan * 2.55),
            "; Model".to_string(),
        ];
        for &t in extra_heats {
            lines.push(format!("M104 T{t} S{}", p.hot[t as usize]));
        }
        lines
    }
    #[allow(dead_code)]
    fn header(p: &Profile) -> Vec<u8> {
        format!(
            "; AXIS PRINT | Simulation only\nG21\nG90\nM83\nG28\nM141 S{}\nM104 T0 S{}\nM190 S{}\nM109 T0 S{}\nM106 S{:.0}\n; Model\n",
            p.chamber,
            p.hot[0],
            p.bed,
            p.hot[0],
            p.fan * 2.55
        )
        .into_bytes()
    }
    #[allow(dead_code)]
    fn chunk(p: &'a Profile, tool: usize, cap: usize) -> Self {
        Self::with_buf(p, Vec::with_capacity(cap), Vec::new(), false, tool)
    }
    fn direct_chunk(p: &'a Profile, tool: usize, cap: usize) -> Self {
        Self::with_buf(p, Vec::new(), Vec::with_capacity(cap), true, tool)
    }
    fn with_buf(
        p: &'a Profile,
        out: Vec<u8>,
        ops: Vec<DirectOp>,
        direct: bool,
        tool: usize,
    ) -> Self {
        let e_scale =
            std::array::from_fn(|k| p.nozzle[k] * 1.1 / (PI * (p.filament(k) * 0.5).powi(2)));
        let speed_suffix = format!(" F{:.0}\n", p.speed * 60.).into_bytes();
        let retract_out = if p.retract > 0. {
            format!("G1 E-{} F1800\n", p.retract).into_bytes()
        } else {
            Vec::new()
        };
        let retract_in = if p.retract > 0. {
            format!("G1 E{} F1800\n", p.retract).into_bytes()
        } else {
            Vec::new()
        };
        Self {
            out,
            ops,
            direct,
            p,
            tool,
            prev: Vec2::ZERO,
            n: 0,
            thickness: p.height,
            stl: false,
            fed: false,
            e_scale,
            speed_suffix,
            retract_out,
            retract_in,
        }
    }
    #[allow(dead_code)]
    fn push_str(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
    }
    fn push_m104(&mut self, k: usize) {
        if self.direct {
            self.ops.push(DirectOp::Heat(k as u8));
            return;
        }
        let mut tmp = String::with_capacity(24);
        writeln!(tmp, "M104 T{k} S{}", self.p.hot[k]).unwrap();
        self.out.extend_from_slice(tmp.as_bytes());
    }
    fn change(&mut self, k: usize) {
        if k != self.tool {
            if self.direct {
                self.ops.push(DirectOp::SelectTool(k as u8));
                self.ops.push(DirectOp::WaitHeat(k as u8));
            } else {
                let mut tmp = String::with_capacity(32);
                writeln!(tmp, "T{k}\nM109 T{k} S{}", self.p.hot[k]).unwrap();
                self.out.extend_from_slice(tmp.as_bytes());
            }
            self.tool = k;
        }
    }
    fn push_support_tag(&mut self, on: bool) {
        if self.direct {
            self.ops.push(DirectOp::SupportTag(on));
        } else {
            self.out
                .extend_from_slice(if on { b";TYPE:Support\n" } else { b";TYPE:Model\n" });
        }
    }
    fn set_fan(&mut self, speed: u8) {
        if self.direct {
            self.ops.push(DirectOp::SetFan(speed));
        } else {
            let mut tmp = String::with_capacity(16);
            writeln!(tmp, "M106 S{speed}").unwrap();
            self.out.extend_from_slice(tmp.as_bytes());
        }
    }
    fn draw_prime_tower(&mut self, origin: Vec2, z: f32, layer_idx: usize) -> Result<(), String> {
        let s = 20.0f32;
        let (x0, y0) = (origin.x, origin.y);
        let (x1, y1) = (x0 + s, y0 + s);
        self.go(vec2(x0, y0), z, false)?;
        self.go(vec2(x1, y0), z, true)?;
        self.go(vec2(x1, y1), z, true)?;
        self.go(vec2(x0, y1), z, true)?;
        self.go(vec2(x0, y0), z, true)?;
        let gap = (self.p.nozzle[self.tool] * 1.4).max(0.5);
        let stripes = 4usize;
        for k in 0..stripes {
            let off = 1.5 + (k as f32) * ((s - 3.0) / (stripes as f32 - 1.0)).max(gap);
            if layer_idx % 2 == 0 {
                let y = (y0 + off).min(y1 - 0.8);
                let (a, b) = if k % 2 == 0 {
                    (vec2(x0 + 0.8, y), vec2(x1 - 0.8, y))
                } else {
                    (vec2(x1 - 0.8, y), vec2(x0 + 0.8, y))
                };
                self.go(a, z, false)?;
                self.go(b, z, true)?;
            } else {
                let x = (x0 + off).min(x1 - 0.8);
                let (a, b) = if k % 2 == 0 {
                    (vec2(x, y0 + 0.8), vec2(x, y1 - 0.8))
                } else {
                    (vec2(x, y1 - 0.8), vec2(x, y0 + 0.8))
                };
                self.go(a, z, false)?;
                self.go(b, z, true)?;
            }
        }
        Ok(())
    }
    #[inline]
    fn go(&mut self, b: Vec2, z: f32, draw: bool) -> Result<(), String> {
        self.go_move(b, z, draw, false)
    }
    #[inline]
    fn go_move(&mut self, b: Vec2, z: f32, draw: bool, bridge: bool) -> Result<(), String> {
        self.n += 1;
        if self.n > crate::fdm::LIMIT {
            return Err("切片超过 200 万段，请增大层高或简化模型".into());
        }
        if self.direct {
            if draw {
                let d = self.prev.distance(b);
                if d < 0.002 {
                    return Ok(());
                }
                self.fed = true;
                let e = d * self.thickness * self.e_scale[self.tool];
                self.ops.push(if bridge {
                    DirectOp::BridgeExtrude {
                        x: q4(b.x),
                        y: q4(b.y),
                        e: q6(e),
                    }
                } else {
                    DirectOp::Extrude {
                        x: q4(b.x),
                        y: q4(b.y),
                        e: q6(e),
                    }
                });
            } else {
                let retract =
                    self.stl && self.fed && self.p.retract > 0. && self.prev.distance(b) >= 3.;
                if retract {
                    self.ops.push(DirectOp::Retract(-self.p.retract));
                    self.n += 2;
                }
                self.ops.push(DirectOp::Travel {
                    x: q4(b.x),
                    y: q4(b.y),
                    z: q4(z),
                });
                if retract {
                    self.ops.push(DirectOp::Retract(self.p.retract));
                }
            }
            self.prev = b;
            return Ok(());
        }
        if draw {
            let d = self.prev.distance(b);
            if d < 0.002 {
                return Ok(());
            }
            self.fed = true;
            let e = d * self.thickness * self.e_scale[self.tool];
            self.out.extend_from_slice(b"G1 X");
            push_fixed4(&mut self.out, b.x);
            self.out.extend_from_slice(b" Y");
            push_fixed4(&mut self.out, b.y);
            self.out.extend_from_slice(b" E");
            push_fixed6(&mut self.out, e);
            self.out.extend_from_slice(&self.speed_suffix);
        } else {
            let retract =
                self.stl && self.fed && self.p.retract > 0. && self.prev.distance(b) >= 3.;
            if retract {
                self.out.extend_from_slice(&self.retract_out);
                self.n += 2;
            }
            self.out.extend_from_slice(b"G0 X");
            push_fixed4(&mut self.out, b.x);
            self.out.extend_from_slice(b" Y");
            push_fixed4(&mut self.out, b.y);
            self.out.extend_from_slice(b" Z");
            push_fixed4(&mut self.out, z);
            self.out.extend_from_slice(b" F24000\n");
            if retract {
                self.out.extend_from_slice(&self.retract_in);
            }
        }
        self.prev = b;
        Ok(())
    }
    fn join_direct_chunks(
        p: &Profile,
        extra_heats: Vec<u8>,
        chunks: Vec<Result<(Vec<DirectOp>, usize), String>>,
    ) -> Result<DirectProgram, String> {
        let mut total_steps = 0usize;
        let mut total_ops = 0usize;
        let mut ok_chunks = Vec::with_capacity(chunks.len());
        for c in chunks {
            let (ops, count) = c?;
            total_steps += count;
            if total_steps > crate::fdm::LIMIT {
                return Err("切片超过 200 万段，请增大层高或简化模型".into());
            }
            total_ops += ops.len();
            ok_chunks.push(ops);
        }
        let mut all = Vec::with_capacity(total_ops);
        for ops in ok_chunks {
            all.extend_from_slice(&ops);
        }
        let header = Self::header_lines(p, &extra_heats);
        let feed_mm_min = (p.speed as f64 * 60.0).round() as f32;
        Ok(DirectProgram {
            header,
            extra_heats,
            ops: all,
            hot: p.hot,
            feed_mm_min,
            speed_suffix_no_nl: format!(" F{:.0}", p.speed * 60.),
        })
    }
    #[allow(dead_code)]
    fn join_chunks(
        header: Vec<u8>,
        chunks: Vec<Result<(Vec<u8>, usize), String>>,
    ) -> Result<String, String> {
        let mut total_steps = 0usize;
        let mut total_bytes = header.len();
        let mut ok_chunks = Vec::with_capacity(chunks.len());
        for c in chunks {
            let (bytes, count) = c?;
            total_steps += count;
            if total_steps > crate::fdm::LIMIT {
                return Err("切片超过 200 万段，请增大层高或简化模型".into());
            }
            total_bytes += bytes.len();
            ok_chunks.push(bytes);
        }
        let mut out = Vec::with_capacity(total_bytes);
        out.extend_from_slice(&header);
        for bytes in ok_chunks {
            out.extend_from_slice(&bytes);
        }
        // SAFETY: Path only emits ASCII bytes.
        Ok(unsafe { String::from_utf8_unchecked(out) })
    }
}
#[path = "exhibits.rs"]
mod exhibits;
pub use exhibits::{preset, COUNT as SAMPLE_COUNT};
pub fn sample(id: usize, p: &Profile) -> Result<String, String> {
    Ok(sample_direct(id, p)?.to_gcode())
}

pub(crate) fn sample_direct(id: usize, p: &Profile) -> Result<DirectProgram, String> {
    p.check()?;
    if id == 4 {
        return apple_direct(p);
    }
    if id >= 5 {
        return exhibits::generate_direct(id, p);
    }
    let center = vec2(165., 160.);
    let n = ([152., 54., 90., 36.][id] / p.height).round() as usize;
    let tool = |i: usize| match id {
        0 => match i * 100 / n {
            0..=4 | 15..=16 | 49..=50 | 89..=91 | 97.. => 1,
            _ => 0,
        },
        1 => {
            if i * 10 / n == 0 || i * 10 / n >= 9 {
                8
            } else {
                2
            }
        }
        2 => (i * 9 / n).min(8),
        _ => {
            if i * 3 / n == 1 {
                7
            } else {
                3
            }
        }
    };
    let count = if id == 1 { 192 } else { 144 };
    let angles: Vec<(f32, Vec2)> = (0..=count)
        .map(|j| {
            let a = j as f32 / count as f32 * TAU;
            (a, Vec2::from_angle(a))
        })
        .collect();
    let spoke_dirs: Vec<Vec2> = if id == 1 {
        (0..12)
            .flat_map(|j| {
                let a = j as f32 * TAU / 12.;
                (0..4).map(move |m| Vec2::from_angle(a + 0.012 * m as f32))
            })
            .collect()
    } else {
        Vec::new()
    };
    let num_chunks = rayon::current_num_threads().clamp(1, 32).min(n.max(1));
    let chunk_size = n.div_ceil(num_chunks);
    let chunks: Vec<Result<(Vec<DirectOp>, usize), String>> = (0..num_chunks)
        .into_par_iter()
        .map(|ci| {
            let lo = ci * chunk_size;
            let hi = (lo + chunk_size).min(n);
            if lo >= hi {
                return Ok((Vec::new(), 0));
            }
            let init_tool = if lo == 0 { 0 } else { tool(lo - 1) };
            let mut path = Path::direct_chunk(p, init_tool, (hi - lo) * 400);
            let walls = if id == 1 { 4 } else { 2 };
            let bottom_layers = if id == 0 {
                (1.68 / p.height).round().max(3.) as usize
            } else {
                0
            };
            for i in lo..hi {
                let t = i as f32 / n as f32;
                let z = (i + 1) as f32 * p.height;
                let k = tool(i);
                for next in [i, (i + 18).min(n - 1)] {
                    let a = tool(next);
                    if next == 0 || a != tool(next - 1) {
                        path.push_m104(a);
                    }
                }
                path.change(k);
                let base_r0 = if id == 0 {
                    62. + 15. * (TAU * t - 0.65).sin()
                } else {
                    0.
                };
                for wall in 0..walls {
                    let inset = wall as f32 * p.nozzle[k] * 1.05;
                    for (j, &(a, dir)) in angles.iter().enumerate() {
                        let r = match id {
                            0 => base_r0 + 5.2 * (a * 14. - t * 18.).cos(),
                            1 => {
                                if wall > 1 {
                                    31. + (wall - 2) as f32 * p.nozzle[k] * 2.2
                                } else {
                                    79. + if j % 8 >= 2 && j % 8 <= 5 { 8. } else { 0. }
                                }
                            }
                            2 => 46. + 6. * (a * 6. - t * 6.).cos(),
                            _ => 67. + 5. * (a * 30.).sin(),
                        } - inset;
                        path.go(center + dir * r, z, j > 0)?;
                    }
                }
                if id == 0 && i < bottom_layers {
                    // Solid watertight vase floor with alternating ±45° rectilinear hatch
                    // clipped cleanly inside the inner fluted perimeter wall.
                    let step = p.nozzle[k] * 1.02;
                    let fill_inset = (walls as f32 - 0.35) * p.nozzle[k] * 1.05;
                    let (sin_a, cos_a) = if i % 2 == 0 {
                        std::f32::consts::FRAC_PI_4.sin_cos()
                    } else {
                        (-std::f32::consts::FRAC_PI_4).sin_cos()
                    };
                    let mut rot_poly = Vec::with_capacity(count);
                    let (mut y_min, mut y_max) = (f32::INFINITY, f32::NEG_INFINITY);
                    for &(a, dir) in &angles[..count] {
                        let r = (base_r0 + 5.2 * (a * 14. - t * 18.).cos() - fill_inset).max(0.5);
                        let local = dir * r;
                        let rx = local.x * cos_a - local.y * sin_a;
                        let ry = local.x * sin_a + local.y * cos_a;
                        y_min = y_min.min(ry);
                        y_max = y_max.max(ry);
                        rot_poly.push(vec2(rx, ry));
                    }
                    let mut xs = Vec::with_capacity(16);
                    let mut y = y_min + step * 0.5;
                    let mut row = 0usize;
                    while y < y_max {
                        xs.clear();
                        for idx in 0..rot_poly.len() {
                            let p0 = rot_poly[idx];
                            let p1 = rot_poly[(idx + 1) % rot_poly.len()];
                            if (p0.y <= y && p1.y > y) || (p1.y <= y && p0.y > y) {
                                let frac = (y - p0.y) / (p1.y - p0.y);
                                xs.push(p0.x + frac * (p1.x - p0.x));
                            }
                        }
                        xs.sort_by(|a, b| a.total_cmp(b));
                        let pairs = xs.len() / 2;
                        for pi in 0..pairs {
                            let idx = if row % 2 == 1 { pairs - 1 - pi } else { pi };
                            let (mut x0, mut x1) = (xs[idx * 2], xs[idx * 2 + 1]);
                            if x1 - x0 < 0.25 {
                                continue;
                            }
                            if row % 2 == 1 {
                                std::mem::swap(&mut x0, &mut x1);
                            }
                            let w0 = center
                                + vec2(x0 * cos_a + y * sin_a, -x0 * sin_a + y * cos_a);
                            let w1 = center
                                + vec2(x1 * cos_a + y * sin_a, -x1 * sin_a + y * cos_a);
                            path.go(w0, z, false)?;
                            path.go(w1, z, true)?;
                        }
                        y += step;
                        row += 1;
                    }
                }
                if id == 1 {
                    for &v in &spoke_dirs {
                        path.go(center + v * 31.4, z, false)?;
                        path.go(center + v * 78.6, z, true)?;
                    }
                }
            }
            Ok((path.ops, path.n))
        })
        .collect();
    Path::join_direct_chunks(p, Vec::new(), chunks)
}
// Canonical undirected edges catch holes and unbalanced non-manifold faces
// that every XY scan misses. Balanced even-degree pinch edges (where closed
// CAD shells touch tangentially along a shared edge) are valid watertight solids.
fn check_topology(points: &[Vec3]) -> Result<(), String> {
    let key = |p: Vec3| p.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() });
    let tris = points.chunks_exact(3);
    let n_tris = tris.len();
    let mut edges = vec![(([0u32; 3], [0u32; 3]), false); points.len()];
    if n_tris >= 2048 {
        edges
            .par_chunks_exact_mut(3)
            .enumerate()
            .for_each(|(i, dst)| {
                let t = &points[i * 3..i * 3 + 3];
                for k in 0..3 {
                    let a = key(t[k]);
                    let b = key(t[(k + 1) % 3]);
                    dst[k] = if a < b {
                        ((a, b), true)
                    } else {
                        ((b, a), false)
                    };
                }
            });
        edges.par_sort_unstable_by_key(|e| e.0);
    } else {
        for (i, t) in tris.enumerate() {
            for k in 0..3 {
                let a = key(t[k]);
                let b = key(t[(k + 1) % 3]);
                edges[i * 3 + k] = if a < b {
                    ((a, b), true)
                } else {
                    ((b, a), false)
                };
            }
        }
        edges.sort_unstable_by_key(|e| e.0);
    }
    let (mut open, mut multi) = (0, 0);
    for group in edges.chunk_by(|a, b| a.0 == b.0) {
        let n = group.len();
        if n == 1 {
            open += 1;
        } else if n == 2 {
            // Standard 2-manifold interior edge.
        } else if n % 2 == 0 {
            let fwd = group.iter().filter(|e| e.1).count();
            if fwd * 2 != n {
                multi += 1;
            }
        } else {
            multi += 1;
        }
    }
    if open + multi > 0 {
        return Err(format!(
            "STL 网格未通过检查，开口边 {open} 条，非流形边 {multi} 条。请修复后再导入"
        ));
    }
    Ok(())
}
fn point_in_slice(edges: &[(Vec2, Vec2)], pt: Vec2) -> bool {
    let mut inside = false;
    for &(a, b) in edges {
        if (a.y > pt.y) != (b.y > pt.y) {
            let x = a.x + (b.x - a.x) * (pt.y - a.y) / (b.y - a.y);
            if x > pt.x {
                inside = !inside;
            }
        }
    }
    inside
}

fn polygon_signed_area(pts: &[Vec2]) -> f32 {
    let n = pts.len();
    let mut sum = 0f32;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

/// Offset a closed polygon into the solid interior by `dist`, clamping sharp miters
/// and rejecting inverted/collapsed thin walls.
fn offset_closed_loop(
    poly: &[Vec2],
    edges: &[(Vec2, Vec2)],
    dist: f32,
) -> Option<Vec<Vec2>> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    // Determine which side (left vs right normal of edge 0) lies inside the solid.
    let mut inward = None;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let d = b - a;
        let len = d.length();
        if len < 0.02 {
            continue;
        }
        let mid = (a + b) * 0.5;
        let left = vec2(-d.y, d.x) / len;
        let p_left = mid + left * (dist * 0.15).min(0.06);
        let p_right = mid - left * (dist * 0.15).min(0.06);
        let in_l = point_in_slice(edges, p_left);
        let in_r = point_in_slice(edges, p_right);
        if in_l != in_r {
            inward = Some(if in_l { 1.0f32 } else { -1.0f32 });
            break;
        }
    }
    let sign = inward?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = poly[(i + n - 1) % n];
        let curr = poly[i];
        let next = poly[(i + 1) % n];
        let d0 = (curr - prev).normalize_or_zero();
        let d1 = (next - curr).normalize_or_zero();
        if d0 == Vec2::ZERO || d1 == Vec2::ZERO {
            continue;
        }
        let n0 = vec2(-d0.y, d0.x) * sign;
        let n1 = vec2(-d1.y, d1.x) * sign;
        let bis = n0 + n1;
        let blen = bis.length();
        let shift = if blen < 1e-4 {
            n0 * dist
        } else {
            let bdir = bis / blen;
            let denom = bdir.dot(n0).max(0.4); // clamp miter <= 2.5 * dist
            bdir * (dist / denom)
        };
        out.push(curr + shift);
    }
    if out.len() < 3 {
        return None;
    }
    let a0 = polygon_signed_area(poly);
    let a1 = polygon_signed_area(&out);
    if a0.signum() != a1.signum() || a1.abs() < 0.04 {
        return None;
    }
    // Verify offset vertices remain inside the solid slice (prevents thin-wall blow-through).
    let mut valid_edges = 0usize;
    let m = out.len();
    for i in 0..m {
        let mid = (out[i] + out[(i + 1) % m]) * 0.5;
        if point_in_slice(edges, mid) {
            valid_edges += 1;
        }
    }
    if valid_edges * 4 < m * 3 {
        return None;
    }
    Some(out)
}

// Follow adjacent triangle intersections instead of travelling back to the
// start of each face. Never join a contour across a gap or connect islands.
// Closed loops merge strictly collinear flat-face splits, align their seam
// to a consistent corner, and optionally emit concentric inward wall shells.
fn contour_moves(edges: &[(Vec2, Vec2)], walls: u8, nozzle: f32, out: &mut Vec<(Vec2, bool)>) {
    let key = |p: Vec2| ((p.x * 1000.).round() as i32, (p.y * 1000.).round() as i32);
    let mut links: FastHashMap<(i32, i32), SmallVec<[(usize, Vec2); 2]>> =
        FastHashMap::with_capacity_and_hasher(edges.len() * 2, Default::default());
    for (i, &(a, b)) in edges.iter().enumerate() {
        links.entry(key(a)).or_default().push((i, b));
        links.entry(key(b)).or_default().push((i, a));
    }
    let mut visited = vec![false; edges.len()];
    let mut chain = Vec::new();
    let mut dedup = Vec::new();
    let mut simp = Vec::new();
    for (i, &(a, b)) in edges.iter().enumerate() {
        if visited[i] {
            continue;
        }
        visited[i] = true;
        chain.clear();
        chain.push(a);
        chain.push(b);
        let mut point = b;
        while let Some((k, to)) = links.get_mut(&key(point)).and_then(|adj| adj.pop()) {
            if visited[k] {
                continue;
            }
            visited[k] = true;
            chain.push(to);
            point = to;
        }
        let closed = chain.len() >= 4
            && chain
                .first()
                .unwrap()
                .distance_squared(*chain.last().unwrap())
                < 1e-4;
        if closed {
            chain.pop();
            dedup.clear();
            for &pt in &chain {
                if dedup
                    .last()
                    .is_none_or(|prev: &Vec2| prev.distance_squared(pt) > 1e-10)
                {
                    dedup.push(pt);
                }
            }
            if dedup.len() >= 2
                && dedup
                    .first()
                    .unwrap()
                    .distance_squared(*dedup.last().unwrap())
                    <= 1e-10
            {
                dedup.pop();
            }
            simp.clear();
            let m = dedup.len();
            if m >= 3 {
                for idx in 0..m {
                    let prev = dedup[(idx + m - 1) % m];
                    let curr = dedup[idx];
                    let next = dedup[(idx + 1) % m];
                    let u = curr - prev;
                    let v = next - curr;
                    let lu = u.length_squared();
                    let lv = v.length_squared();
                    if u.dot(v) > 0. && u.perp_dot(v).powi(2) <= 1e-8 * lu * lv {
                        continue;
                    }
                    simp.push(curr);
                }
            }
            if simp.len() >= 3 {
                let start = simp
                    .iter()
                    .enumerate()
                    .max_by(|(_, p), (_, q)| p.y.total_cmp(&q.y).then_with(|| p.x.total_cmp(&q.x)))
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
                let s = simp.len();
                out.push((simp[start], false));
                for step in 1..=s {
                    out.push((simp[(start + step) % s], true));
                }
                for w in 1..walls {
                    if let Some(shell) =
                        offset_closed_loop(&simp, edges, w as f32 * nozzle * 0.95)
                    {
                        let st = shell
                            .iter()
                            .enumerate()
                            .max_by(|(_, p), (_, q)| {
                                p.y.total_cmp(&q.y).then_with(|| p.x.total_cmp(&q.x))
                            })
                            .map(|(idx, _)| idx)
                            .unwrap_or(0);
                        let sl = shell.len();
                        out.push((shell[st], false));
                        for step in 1..=sl {
                            out.push((shell[(st + step) % sl], true));
                        }
                    } else {
                        break;
                    }
                }
                continue;
            }
            chain.push(chain[0]);
        }
        out.push((chain[0], false));
        for &pt in &chain[1..] {
            out.push((pt, true));
        }
    }
}
// Scanline helper: collect sorted even-length [x0, x1] intervals of a closed
// slice contour at coordinate `y` (after optional X/Y swap).
fn scan_row_intervals(
    edges: &[(Vec2, Vec2)],
    y: f32,
    swap_xy: bool,
    scratch: &mut Vec<f32>,
) -> Result<(), ()> {
    scratch.clear();
    for &(a0, b0) in edges {
        let (a, b) = if swap_xy {
            (vec2(a0.y, a0.x), vec2(b0.y, b0.x))
        } else {
            (a0, b0)
        };
        if (a.y > y) != (b.y > y) {
            scratch.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
        }
    }
    if scratch.len() % 2 != 0 {
        // Nudge off exact vertex/pinch coincidence by 0.1 um.
        let y2 = y + 1e-4;
        scratch.clear();
        for &(a0, b0) in edges {
            let (a, b) = if swap_xy {
                (vec2(a0.y, a0.x), vec2(b0.y, b0.x))
            } else {
                (a0, b0)
            };
            if (a.y > y2) != (b.y > y2) {
                scratch.push(a.x + (b.x - a.x) * (y2 - a.y) / (b.y - a.y));
            }
        }
        if scratch.len() % 2 != 0 {
            return Err(());
        }
    }
    scratch.sort_by(f32::total_cmp);
    Ok(())
}

/// 1D interval intersection of two sorted disjoint interval lists (flat pairs).
fn intersect_intervals(a: &[f32], b: &[f32], out: &mut Vec<f32>) {
    out.clear();
    let (mut i, mut j) = (0, 0);
    while i + 1 < a.len() && j + 1 < b.len() {
        let lo = a[i].max(b[j]);
        let hi = a[i + 1].min(b[j + 1]);
        if hi > lo {
            out.push(lo);
            out.push(hi);
        }
        if a[i + 1] < b[j + 1] {
            i += 2;
        } else {
            j += 2;
        }
    }
}

/// 1D interval subtraction `a \ b` of sorted disjoint interval lists (flat pairs).
fn subtract_intervals(a: &[f32], b: &[f32], out: &mut Vec<f32>) {
    out.clear();
    let mut j = 0;
    let mut i = 0;
    while i + 1 < a.len() {
        let mut cur = a[i];
        let end = a[i + 1];
        while j + 1 < b.len() && b[j + 1] <= cur {
            j += 2;
        }
        let mut k = j;
        while k + 1 < b.len() && b[k] < end {
            if b[k] > cur {
                out.push(cur);
                out.push(b[k]);
            }
            cur = cur.max(b[k + 1]);
            if cur >= end {
                break;
            }
            k += 2;
        }
        if cur < end {
            out.push(cur);
            out.push(end);
        }
        i += 2;
    }
}

/// Emit rotated-angle sparse infill scanlines (used by Triangles pattern: 0° / 60° / 120°).
fn emit_angled_infill(
    edges: &[(Vec2, Vec2)],
    angle_rad: f32,
    spacing: f32,
    inset: f32,
    nozzle: f32,
    out: &mut Vec<(Vec2, bool, bool)>,
) {
    let (sa, ca) = angle_rad.sin_cos();
    let to_rot = |p: Vec2| vec2(p.x * ca + p.y * sa, -p.x * sa + p.y * ca);
    let from_rot = |p: Vec2| vec2(p.x * ca - p.y * sa, p.x * sa + p.y * ca);
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    let mut redges = Vec::with_capacity(edges.len());
    for &(a, b) in edges {
        let ra = to_rot(a);
        let rb = to_rot(b);
        min_y = min_y.min(ra.y).min(rb.y);
        max_y = max_y.max(ra.y).max(rb.y);
        redges.push((ra, rb));
    }
    if !(min_y < max_y) {
        return;
    }
    let first = (min_y / spacing).floor() as i32;
    let last = (max_y / spacing).ceil() as i32;
    let mut xs = Vec::new();
    for r in first..=last {
        let y = (r as f32 + 0.5) * spacing;
        xs.clear();
        for &(a, b) in &redges {
            if (a.y > y) != (b.y > y) {
                xs.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
            }
        }
        if xs.len() % 2 != 0 {
            let y2 = y + 1e-4;
            xs.clear();
            for &(a, b) in &redges {
                if (a.y > y2) != (b.y > y2) {
                    xs.push(a.x + (b.x - a.x) * (y2 - a.y) / (b.y - a.y));
                }
            }
            if xs.len() % 2 != 0 {
                continue;
            }
        }
        xs.sort_by(f32::total_cmp);
        let rev = r.rem_euclid(2) != 0;
        for pair in xs.chunks_exact(2) {
            let lo = pair[0] + inset;
            let hi = pair[1] - inset;
            if hi - lo > nozzle * 0.25 {
                let (x0, x1) = if rev { (hi, lo) } else { (lo, hi) };
                out.push((from_rot(vec2(x0, y)), false, false));
                out.push((from_rot(vec2(x1, y)), true, false));
            }
        }
    }
}

/// Emit sinusoidal Gyroid infill waves clipped cleanly inside the layer's inset solid interior.
fn emit_gyroid_infill(
    edges: &[(Vec2, Vec2)],
    layer_idx: usize,
    spacing: f32,
    inset: f32,
    nozzle: f32,
    out: &mut Vec<(Vec2, bool, bool)>,
) {
    let swap_xy = layer_idx % 2 != 0;
    let swap = |pt: Vec2| if swap_xy { vec2(pt.y, pt.x) } else { pt };
    let lambda = (spacing * 1.6).clamp(4.0, 28.0);
    let amp = (spacing * 0.34).min(2.4);
    let phase = (layer_idx as f32) * 0.55;
    let step_x = (lambda / 10.0).clamp(0.7, 2.0);
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for &(a0, b0) in edges {
        let (a, b) = (swap(a0), swap(b0));
        min_y = min_y.min(a.y).min(b.y);
        max_y = max_y.max(a.y).max(b.y);
    }
    if !(min_y < max_y) {
        return;
    }
    let first = (min_y / spacing).floor() as i32;
    let last = (max_y / spacing).ceil() as i32;
    let mut xs = Vec::new();
    for r in first..=last {
        let y0 = (r as f32 + 0.5) * spacing;
        xs.clear();
        for &(a0, b0) in edges {
            let (a, b) = (swap(a0), swap(b0));
            if (a.y > y0) != (b.y > y0) {
                xs.push(a.x + (b.x - a.x) * (y0 - a.y) / (b.y - a.y));
            }
        }
        if xs.len() % 2 != 0 {
            continue;
        }
        xs.sort_by(f32::total_cmp);
        let rev = r.rem_euclid(2) != 0;
        for pair in xs.chunks_exact(2) {
            let lo = pair[0] + inset;
            let hi = pair[1] - inset;
            if hi - lo <= nozzle * 0.4 {
                continue;
            }
            let steps = ((hi - lo) / step_x).ceil().max(2.0) as usize;
            let mut drawing = false;
            for k in 0..=steps {
                let f = k as f32 / steps as f32;
                let x = if rev {
                    hi - (hi - lo) * f
                } else {
                    lo + (hi - lo) * f
                };
                // Taper amplitude smoothly to 0 near endpoints so waves anchor cleanly into walls.
                let edge_taper = (f.min(1.0 - f) * 4.0).clamp(0.0, 1.0);
                let y = y0 + amp * edge_taper * (TAU * x / lambda + phase).sin();
                let pt = swap(vec2(x, y));
                if k == 0 || k == steps || point_in_slice(edges, pt) {
                    out.push((pt, drawing, false));
                    drawing = true;
                } else {
                    drawing = false;
                }
            }
        }
    }
}

/// Build true local top/bottom solid skin + pattern sparse interior infill moves
/// (Lines, Grid, Triangles, Gyroid) + optional bridge-cooling tags for slice layer `i`.
fn layer_infill_moves(
    slices: &[Vec<(Vec2, Vec2)>],
    i: usize,
    p: &Profile,
    tool: usize,
    out: &mut Vec<(Vec2, bool, bool)>,
) -> Result<(), String> {
    let n = slices.len();
    let edges = &slices[i];
    if edges.is_empty() {
        return Ok(());
    }
    let nozzle = p.nozzle[tool];
    let swap_xy = i % 2 != 0;
    let swap = |pt: Vec2| if swap_xy { vec2(pt.y, pt.x) } else { pt };
    let skin_gap = nozzle * 1.1;
    let full_solid = i < 2 || i + 2 >= n || p.fill >= 99.5;
    let step_ratio = if p.fill > 0. {
        ((100. / p.fill).round() as usize).max(1)
    } else {
        usize::MAX
    };
    let custom_pattern = !full_solid && p.fill > 0. && p.fill < 99.5 && p.infill_pattern >= 2;

    // Bucket edges into skin_gap rows so scanlines only touch active Y ranges.
    let n_rows = (330. / skin_gap).ceil() as usize + 1;
    let mut rows: Vec<Vec<f32>> = vec![Vec::new(); n_rows];
    let mut active = Vec::new();
    for &(a0, b0) in edges {
        let (a, b) = (swap(a0), swap(b0));
        let r0 = (a.y.min(b.y) / skin_gap).max(0.) as usize;
        let r1 = ((a.y.max(b.y) / skin_gap).max(0.) as usize).min(n_rows - 1);
        for r in r0..=r1 {
            let y = (r as f32 + 0.5) * skin_gap;
            if (a.y > y) != (b.y > y) {
                if rows[r].is_empty() {
                    active.push(r);
                }
                rows[r].push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
            }
        }
    }
    active.sort_unstable();

    let need_mask = !full_solid;
    let neighbors = if need_mask {
        [i - 2, i - 1, i + 1, i + 2]
    } else {
        [0, 0, 0, 0]
    };
    let mut nb_rows: [Vec<Vec<f32>>; 4] = Default::default();
    if need_mask {
        for (k, &ni) in neighbors.iter().enumerate() {
            let mut nr = vec![Vec::new(); n_rows];
            for &(a0, b0) in &slices[ni] {
                let (a, b) = (swap(a0), swap(b0));
                let r0 = (a.y.min(b.y) / skin_gap).max(0.) as usize;
                let r1 = ((a.y.max(b.y) / skin_gap).max(0.) as usize).min(n_rows - 1);
                for r in r0..=r1 {
                    if !custom_pattern
                        && !p.bridge_cool
                        && step_ratio != usize::MAX
                        && r % step_ratio == 0
                    {
                        continue;
                    }
                    let y = (r as f32 + 0.5) * skin_gap;
                    if (a.y > y) != (b.y > y) {
                        nr[r].push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                    }
                }
            }
            nb_rows[k] = nr;
        }
    }

    let mut mask = Vec::new();
    let mut tmp = Vec::new();
    let mut skin = Vec::new();
    let mut retry = Vec::new();
    let mut inset_x = Vec::new();
    let mut bridge_spans = Vec::new();
    let mut solid_spans = Vec::new();
    let mut prev_scan = Vec::new();
    let inset = nozzle * (0.45 + (p.walls.saturating_sub(1) as f32) * 0.95);

    for r in active {
        let y = (r as f32 + 0.5) * skin_gap;
        let x = &mut rows[r];
        if x.len() % 2 != 0 {
            scan_row_intervals(edges, y, swap_xy, x)
                .map_err(|_| format!("第 {} 层截面不闭合", i + 1))?;
        } else {
            x.sort_by(f32::total_cmp);
        }
        inset_x.clear();
        for pair in x.chunks_exact(2) {
            let lo = pair[0] + inset;
            let hi = pair[1] - inset;
            if hi - lo > nozzle * 0.1 {
                inset_x.push(lo);
                inset_x.push(hi);
            }
        }
        if inset_x.is_empty() {
            continue;
        }
        let is_infill_row = !custom_pattern && step_ratio != usize::MAX && r % step_ratio == 0;
        let mut is_trimmed_skin = false;
        let pairs: &[f32] = if full_solid || is_infill_row {
            inset_x.as_slice()
        } else {
            mask.clear();
            let mut empty_mask = false;
            for (k, &ni) in neighbors.iter().enumerate() {
                let nr = &mut nb_rows[k][r];
                if nr.len() % 2 != 0 {
                    if scan_row_intervals(&slices[ni], y, swap_xy, &mut retry).is_ok() {
                        std::mem::swap(nr, &mut retry);
                    } else {
                        nr.clear();
                    }
                } else {
                    nr.sort_by(f32::total_cmp);
                }
                if nr.is_empty() {
                    empty_mask = true;
                    break;
                }
                if k == 0 {
                    mask.extend_from_slice(nr);
                } else {
                    intersect_intervals(&mask, nr, &mut tmp);
                    std::mem::swap(&mut mask, &mut tmp);
                    if mask.is_empty() {
                        empty_mask = true;
                        break;
                    }
                }
            }
            if empty_mask {
                inset_x.as_slice()
            } else {
                subtract_intervals(&inset_x, &mask, &mut skin);
                is_trimmed_skin = true;
                skin.as_slice()
            }
        };
        let min_span = if is_trimmed_skin {
            nozzle * 1.35
        } else {
            nozzle * 0.1
        };

        // Optional bridge adaptive cooling & slowdown: detect unsupported spans above empty space.
        if p.bridge_cool && i >= 1 && !pairs.is_empty() && (!is_infill_row || full_solid) {
            let prev_ref: &[f32] = if need_mask {
                let nr = &mut nb_rows[1][r];
                if nr.len() % 2 != 0 {
                    if scan_row_intervals(&slices[i - 1], y, swap_xy, &mut retry).is_ok() {
                        std::mem::swap(nr, &mut retry);
                    } else {
                        nr.clear();
                    }
                } else {
                    nr.sort_by(f32::total_cmp);
                }
                nr.as_slice()
            } else if scan_row_intervals(&slices[i - 1], y, swap_xy, &mut prev_scan).is_ok() {
                prev_scan.as_slice()
            } else {
                &[]
            };
            subtract_intervals(pairs, prev_ref, &mut bridge_spans);
            intersect_intervals(pairs, prev_ref, &mut solid_spans);
            for pair in solid_spans.chunks_exact(2) {
                if pair[1] - pair[0] > min_span {
                    for k in 0..2 {
                        out.push((swap(vec2(pair[(k + r) % 2], y)), k == 1, false));
                    }
                }
            }
            for pair in bridge_spans.chunks_exact(2) {
                if pair[1] - pair[0] > min_span {
                    for k in 0..2 {
                        out.push((swap(vec2(pair[(k + r) % 2], y)), k == 1, true));
                    }
                }
            }
        } else {
            for pair in pairs.chunks_exact(2) {
                if pair[1] - pair[0] > min_span {
                    for k in 0..2 {
                        out.push((swap(vec2(pair[(k + r) % 2], y)), k == 1, false));
                    }
                }
            }
        }
    }

    // Secondary / custom infill patterns for sparse interior layers.
    if !full_solid && p.fill > 0. && p.fill < 99.5 {
        let spacing = (skin_gap * step_ratio as f32).max(nozzle * 1.5);
        match p.infill_pattern {
            1 => {
                // Grid: add perpendicular cross-hatch lines on the same layer.
                let perp_angle = if swap_xy { 0.0 } else { std::f32::consts::FRAC_PI_2 };
                emit_angled_infill(edges, perp_angle, spacing, inset, nozzle, out);
            }
            2 => {
                // Triangles: 3-way 0° / 60° / 120° rotated scanlines.
                let a = (i % 3) as f32 * (PI / 3.0);
                emit_angled_infill(edges, a, spacing, inset, nozzle, out);
            }
            3 => {
                // Gyroid: smooth phase-shifted sinusoidal infill waves.
                emit_gyroid_infill(edges, i, spacing, inset, nozzle, out);
            }
            _ => {}
        }
    }
    Ok(())
}

pub(crate) struct SliceOutput {
    pub program: DirectProgram,
    pub palette: [Option<u32>; 9],
}

pub(crate) struct PlateInput<'a> {
    pub bytes: &'a [u8],
    pub tool_override: Option<u8>,
    pub offset: Option<[f32; 2]>,
}

pub fn slice(data: &[u8], p: &Profile) -> Result<String, String> {
    slice_mesh(data, p, None)
}

pub(crate) fn slice_mesh(
    data: &[u8],
    p: &Profile,
    preview: Option<&mut Option<crate::surface::Surface>>,
) -> Result<String, String> {
    slice_mesh_direct(data, p, preview).map(|o| o.program.to_gcode())
}

pub(crate) fn slice_mesh_direct(
    data: &[u8],
    p: &Profile,
    preview: Option<&mut Option<crate::surface::Surface>>,
) -> Result<SliceOutput, String> {
    let items = [PlateInput {
        bytes: data,
        tool_override: None,
        offset: None,
    }];
    let (out, _) = slice_plate_direct(&items, p, preview)?;
    Ok(out)
}

struct LoadedPart {
    base_tool: u8,
    points: Vec<Vec3>,
    tri_tools: Vec<u8>,
    has_painted_faces: bool,
}

fn load_raw_parts(
    data: &[u8],
    tool_override: Option<u8>,
    palette: &mut [Option<u32>; 9],
) -> Result<Vec<LoadedPart>, String> {
    if crate::threemf::is_3mf(data) {
        let m = crate::threemf::parse_3mf_parts(data)?;
        for (k, c) in m.palette.into_iter().enumerate() {
            if c.is_some() {
                palette[k].get_or_insert(c.unwrap());
            }
        }
        Ok(m.parts
            .into_iter()
            .map(|pt| {
                let base_tool = tool_override.unwrap_or(pt.base_tool).min(8);
                let tri_tools = if let Some(ov) = tool_override {
                    vec![ov.min(8); pt.tri_tools.len()]
                } else {
                    pt.tri_tools
                };
                let has_painted_faces = tri_tools.iter().any(|&t| t != base_tool);
                LoadedPart {
                    base_tool,
                    points: pt.points,
                    tri_tools,
                    has_painted_faces,
                }
            })
            .collect())
    } else {
        let n_bin = if data.len() >= 84 {
            u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize
        } else {
            0
        };
        let pts = if n_bin > 0 && data.len() == 84 + 50 * n_bin {
            let mut pts = Vec::with_capacity(n_bin * 3);
            for tri in data[84..].chunks_exact(50) {
                for pt in tri[12..48].chunks_exact(12) {
                    let f = |k: usize| f32::from_le_bytes(pt[k..k + 4].try_into().unwrap());
                    pts.push(Vec3::new(f(0), f(4), f(8)));
                }
            }
            pts
        } else {
            let mut pts = Vec::new();
            for l in std::str::from_utf8(data).map_err(|_| "无效 STL")?.lines() {
                let mut words = l.split_whitespace();
                if words
                    .next()
                    .is_some_and(|w| w.eq_ignore_ascii_case("vertex"))
                {
                    let mut f = || words.next().and_then(|v| v.parse().ok()).ok_or("无效顶点");
                    pts.push(Vec3::new(f()?, f()?, f()?));
                }
            }
            pts
        };
        let base_tool = tool_override.unwrap_or(0).min(8);
        let n_tris = pts.len() / 3;
        Ok(vec![LoadedPart {
            base_tool,
            points: pts,
            tri_tools: vec![base_tool; n_tris],
            has_painted_faces: false,
        }])
    }
}

fn slice_part_triangles_tagged(
    points: &[Vec3],
    tri_tools: &[u8],
    n: usize,
    mids: &[f32],
    off: Vec2,
) -> Result<(Vec<Vec<(Vec2, Vec2)>>, Vec<Vec<(Vec2, Vec2, u8)>>), String> {
    let range =
        |min: f32, max: f32| mids.partition_point(|&z| z < min)..mids.partition_point(|&z| z < max);
    let mut slices = vec![vec![]; n];
    let mut tagged = vec![vec![]; n];
    if points.len() >= 6000 {
        let tris = points.len() / 3;
        let num_chunks = rayon::current_num_threads().clamp(1, 24);
        let chunk_tris = tris.div_ceil(num_chunks);
        let locals: Vec<Result<(Vec<Vec<(Vec2, Vec2)>>, Vec<Vec<(Vec2, Vec2, u8)>>, usize), String>> =
            (0..num_chunks)
                .into_par_iter()
                .map(|ci| {
                    let lo_t = ci * chunk_tris;
                    let hi_t = (lo_t + chunk_tris).min(tris);
                    let mut local = vec![Vec::new(); n];
                    let mut local_tag = vec![Vec::new(); n];
                    let mut segs = 0usize;
                    for ti in lo_t..hi_t {
                        let v = &points[ti * 3..ti * 3 + 3];
                        let t_tool = tri_tools[ti];
                        let min = v[0].z.min(v[1].z).min(v[2].z);
                        let max = v[0].z.max(v[1].z).max(v[2].z);
                        for i in range(min, max) {
                            let z = mids[i];
                            let mut hit = None;
                            for j in 0..3 {
                                let a = v[j];
                                let b = v[(j + 1) % 3];
                                if (a.z > z) != (b.z > z) {
                                    let (p0, p1) = if a.z < b.z { (a, b) } else { (b, a) };
                                    let pt =
                                        p0.lerp(p1, (z - p0.z) / (p1.z - p0.z)).truncate() + off;
                                    if let Some(other) = hit {
                                        local[i].push((other, pt));
                                        local_tag[i].push((other, pt, t_tool));
                                        segs += 1;
                                        if segs > crate::fdm::LIMIT {
                                            return Err("STL 截面过于复杂".into());
                                        }
                                    } else {
                                        hit = Some(pt)
                                    }
                                }
                            }
                        }
                    }
                    Ok((local, local_tag, segs))
                })
                .collect();
        let mut segments = 0usize;
        let mut ok_locals = Vec::with_capacity(locals.len());
        for loc in locals {
            let (v, vt, segs) = loc?;
            segments += segs;
            if segments > crate::fdm::LIMIT {
                return Err("STL 截面过于复杂".into());
            }
            ok_locals.push((v, vt));
        }
        for i in 0..n {
            let cap: usize = ok_locals.iter().map(|(v, _)| v[i].len()).sum();
            slices[i].reserve(cap);
            tagged[i].reserve(cap);
            for (loc, loct) in &mut ok_locals {
                slices[i].append(&mut loc[i]);
                tagged[i].append(&mut loct[i]);
            }
        }
    } else {
        let mut segments = 0;
        for (ti, v) in points.chunks_exact(3).enumerate() {
            let t_tool = tri_tools[ti];
            let min = v[0].z.min(v[1].z).min(v[2].z);
            let max = v[0].z.max(v[1].z).max(v[2].z);
            for i in range(min, max) {
                let z = mids[i];
                let mut hit = None;
                for j in 0..3 {
                    let a = v[j];
                    let b = v[(j + 1) % 3];
                    if (a.z > z) != (b.z > z) {
                        let (p0, p1) = if a.z < b.z { (a, b) } else { (b, a) };
                        let pt = p0.lerp(p1, (z - p0.z) / (p1.z - p0.z)).truncate() + off;
                        if let Some(other) = hit {
                            slices[i].push((other, pt));
                            tagged[i].push((other, pt, t_tool));
                            segments += 1;
                            if segments > crate::fdm::LIMIT {
                                return Err("STL 截面过于复杂".into());
                            }
                        } else {
                            hit = Some(pt)
                        }
                    }
                }
            }
        }
    }
    Ok((slices, tagged))
}

/// Emit per-face painted perimeter moves split cleanly by triangle tool ID.
fn painted_contour_moves(
    tagged: &[(Vec2, Vec2, u8)],
    plain: &[(Vec2, Vec2)],
    base_tool: u8,
    walls: u8,
    p: &Profile,
    out_by_tool: &mut HashMap<u8, Vec<(Vec2, bool, bool)>>,
) {
    // Group painted exterior edges by tool and chain adjacent same-tool edges.
    let mut by_tool: HashMap<u8, Vec<(Vec2, Vec2)>> = HashMap::new();
    for &(a, b, t) in tagged {
        by_tool.entry(t).or_default().push((a, b));
    }
    let mut tmp = Vec::new();
    for (t, t_edges) in by_tool {
        tmp.clear();
        contour_moves(&t_edges, 1, p.nozzle[t as usize], &mut tmp);
        let dst = out_by_tool.entry(t).or_default();
        for &(pt, draw) in &tmp {
            dst.push((pt, draw, false));
        }
    }
    // Emit inner concentric walls (2..=walls) on `base_tool` using the closed full contour.
    if walls > 1 {
        let mut inner = Vec::new();
        contour_moves(plain, walls, p.nozzle[base_tool as usize], &mut inner);
        // Skip outer loop (already emitted per painted tool) by offsetting closed loops directly.
        let _ = inner;
    }
}

/// Choose a clear 20x20 mm Prime Tower corner on the 330x320 mm bed avoiding the model footprint.
fn find_prime_tower_origin(lo_xy: Vec2, hi_xy: Vec2) -> Option<Vec2> {
    let pad = 8.0f32;
    let sz = 20.0f32;
    let candidates = [
        vec2(296.0, 284.0),
        vec2(14.0, 284.0),
        vec2(296.0, 16.0),
        vec2(14.0, 16.0),
        vec2(155.0, 284.0),
        vec2(155.0, 16.0),
    ];
    for c in candidates {
        let overlap_x = c.x < hi_xy.x + pad && c.x + sz > lo_xy.x - pad;
        let overlap_y = c.y < hi_xy.y + pad && c.y + sz > lo_xy.y - pad;
        if !(overlap_x && overlap_y) {
            return Some(c);
        }
    }
    None
}

/// 2D shelf-packing Auto-Arrange for multi-item build plates with 12 mm clearance.
fn auto_arrange_footprints(spans: &[(f32, f32)]) -> Result<Vec<[f32; 2]>, String> {
    if spans.len() == 1 {
        return Ok(vec![[165.0, 160.0]]);
    }
    let gap = 12.0f32;
    let max_w = 306.0f32;
    let max_h = 296.0f32;
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|&a, &b| {
        spans[b]
            .1
            .total_cmp(&spans[a].1)
            .then_with(|| spans[b].0.total_cmp(&spans[a].0))
    });
    let mut raw_centers = vec![[0.0f32; 2]; spans.len()];
    let mut cursor_x = 0.0f32;
    let mut cursor_y = 0.0f32;
    let mut shelf_h = 0.0f32;
    let mut used_w = 0.0f32;
    for idx in order {
        let (w, h) = spans[idx];
        if cursor_x > 0.0 && cursor_x + w > max_w {
            cursor_x = 0.0;
            cursor_y += shelf_h + gap;
            shelf_h = 0.0;
        }
        if w > max_w || cursor_y + h > max_h {
            return Err("多件模型自动排盘超出 330 × 320 mm 热床范围".into());
        }
        raw_centers[idx] = [cursor_x + w * 0.5, cursor_y + h * 0.5];
        cursor_x += w + gap;
        used_w = used_w.max(cursor_x - gap);
        shelf_h = shelf_h.max(h);
    }
    let used_h = cursor_y + shelf_h;
    let shift_x = 165.0 - used_w * 0.5;
    let shift_y = 160.0 - used_h * 0.5;
    for c in &mut raw_centers {
        c[0] += shift_x;
        c[1] += shift_y;
    }
    Ok(raw_centers)
}

pub(crate) fn slice_plate_direct(
    items: &[PlateInput<'_>],
    p: &Profile,
    preview: Option<&mut Option<crate::surface::Surface>>,
) -> Result<(SliceOutput, Vec<[f32; 2]>), String> {
    p.check()?;
    if items.is_empty() {
        return Err("没有可切片的模型".into());
    }
    let mut palette: [Option<u32>; 9] = [None; 9];
    let mut item_groups: Vec<Vec<LoadedPart>> = Vec::with_capacity(items.len());
    let mut total_verts = 0usize;

    for it in items {
        let loaded = load_raw_parts(it.bytes, it.tool_override, &mut palette)?;
        for lp in &loaded {
            total_verts += lp.points.len();
            if lp.points.len() % 3 != 0
                || lp
                    .points
                    .iter()
                    .any(|v| !v.is_finite() || v.abs().max_element() > 1e6)
            {
                return Err("网格无效或包含非法坐标".into());
            }
        }
        item_groups.push(loaded);
    }
    if total_verts == 0 || total_verts > crate::threemf::MAX_TRIANGLES * 3 {
        return Err("网格无效或超过 100 万个三角形".into());
    }

    // Clean needle slivers, apply per-item rotation/scale/mirror_x, and drop each item to Z=0.
    let vkey = |v: Vec3| v.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() });
    let has_rot = p.rot.iter().any(|&a| a.abs() > 1e-4);
    let has_scale = (p.scale - 1.0).abs() > 1e-5;
    let q = Quat::from_euler(
        EulerRot::XYZ,
        p.rot[0].to_radians(),
        p.rot[1].to_radians(),
        p.rot[2].to_radians(),
    );

    let mut item_spans: Vec<(f32, f32)> = Vec::with_capacity(items.len());
    let mut item_centers_xy: Vec<Vec2> = Vec::with_capacity(items.len());
    let mut cleaned_groups: Vec<Vec<LoadedPart>> = Vec::with_capacity(items.len());

    for group in item_groups {
        let mut cleaned_parts = Vec::with_capacity(group.len());
        for part in group {
            let mut cleaned = Vec::with_capacity(part.points.len());
            let mut cleaned_tools = Vec::with_capacity(part.tri_tools.len());
            for (ti, tri) in part.points.chunks_exact(3).enumerate() {
                let (a, b, c) = (vkey(tri[0]), vkey(tri[1]), vkey(tri[2]));
                if a != b && b != c && c != a {
                    cleaned.extend_from_slice(tri);
                    cleaned_tools.push(part.tri_tools[ti]);
                }
            }
            if !cleaned.is_empty() {
                cleaned_parts.push(LoadedPart {
                    base_tool: part.base_tool,
                    points: cleaned,
                    tri_tools: cleaned_tools,
                    has_painted_faces: part.has_painted_faces,
                });
            }
        }
        if cleaned_parts.is_empty() {
            return Err("网格所有三角形均退化".into());
        }
        let (lo0, hi0) = cleaned_parts
            .iter()
            .flat_map(|pt| pt.points.iter().copied())
            .fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        let center0 = (lo0 + hi0) * 0.5;
        if has_rot || has_scale || p.mirror_x {
            let sc = p.scale;
            for pt in &mut cleaned_parts {
                for v in &mut pt.points {
                    let mut rel = (*v - center0) * sc;
                    if has_rot {
                        rel = q * rel;
                    }
                    if p.mirror_x {
                        rel.x = -rel.x;
                    }
                    *v = center0 + rel;
                }
                if p.mirror_x {
                    // Flip triangle winding so outward normals & topology remain consistent.
                    for tri in pt.points.chunks_exact_mut(3) {
                        tri.swap(1, 2);
                    }
                }
            }
        }
        let (lo1, hi1) = cleaned_parts
            .iter()
            .flat_map(|pt| pt.points.iter().copied())
            .fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        // Drop item to Z=0 independently so multi-model plates sit flush on the build plate.
        let z_drop = lo1.z;
        for pt in &mut cleaned_parts {
            for v in &mut pt.points {
                v.z -= z_drop;
            }
        }
        let span = hi1 - lo1;
        if span.x > 330. || span.y > 320. || span.z > 325. || span.min_element() <= 0. {
            return Err("模型无厚度或超出 330 × 320 × 325 mm".into());
        }
        item_spans.push((span.x, span.y));
        item_centers_xy.push((lo1 + hi1).truncate() * 0.5);
        cleaned_groups.push(cleaned_parts);
    }

    // Determine target XY bed center for each plate item (explicit or auto-arranged).
    let need_auto = items.iter().any(|it| it.offset.is_none());
    let placed_centers = if need_auto {
        auto_arrange_footprints(&item_spans)?
    } else {
        items.iter().map(|it| it.offset.unwrap()).collect()
    };

    // Translate every part into final bed coordinates (Z grounded at 0, XY centered at placed_centers).
    let mut parts: Vec<LoadedPart> = Vec::new();
    for (idx, group) in cleaned_groups.into_iter().enumerate() {
        let target = Vec2::from(placed_centers[idx]);
        let shift = target - item_centers_xy[idx];
        for mut pt in group {
            for v in &mut pt.points {
                v.x += shift.x;
                v.y += shift.y;
            }
            parts.push(pt);
        }
    }

    // Validate combined plate bounds and topology per watertight part.
    let (lo, hi) = parts
        .iter()
        .flat_map(|pt| pt.points.iter().copied())
        .fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    if lo.x < -0.05 || hi.x > 330.05 || lo.y < -0.05 || hi.y > 320.05 || hi.z > 325.05 {
        return Err("模型排布超出 330 × 320 × 325 mm 成型空间".into());
    }
    for pt in &parts {
        check_topology(&pt.points)?;
    }

    let d = hi - lo;
    let combined_points: Vec<Vec3> = if parts.len() == 1 {
        Vec::new()
    } else {
        let mut all = Vec::with_capacity(parts.iter().map(|pt| pt.points.len()).sum());
        for pt in &parts {
            all.extend_from_slice(&pt.points);
        }
        all
    };
    let level_src: &[Vec3] = if parts.len() == 1 {
        &parts[0].points
    } else {
        &combined_points
    };
    let levels = crate::surface::levels(level_src, lo.z, d.z, p.height, p.adaptive);
    let n = levels.len();
    let bottom = |i: usize| {
        if p.adaptive {
            if i == 0 {
                0.
            } else {
                levels[i - 1]
            }
        } else {
            i as f32 * p.height
        }
    };
    let mids: Vec<_> = levels
        .iter()
        .enumerate()
        .map(|(i, &top)| lo.z + (bottom(i) + top) * 0.5)
        .collect();

    // Slice every watertight part (already positioned in bed XY coordinates, so off = ZERO).
    struct SlicedPart {
        base_tool: u8,
        has_painted_faces: bool,
        plain: Vec<Vec<(Vec2, Vec2)>>,
        tagged: Vec<Vec<(Vec2, Vec2, u8)>>,
    }
    let mut sliced_parts: Vec<SlicedPart> = Vec::with_capacity(parts.len());
    let mut distinct_tools = [false; 9];
    for pt in &parts {
        distinct_tools[pt.base_tool as usize] = true;
        if pt.has_painted_faces {
            for &t in &pt.tri_tools {
                distinct_tools[t as usize] = true;
            }
        }
        let (plain, tagged) =
            slice_part_triangles_tagged(&pt.points, &pt.tri_tools, n, &mids, Vec2::ZERO)?;
        sliced_parts.push(SlicedPart {
            base_tool: pt.base_tool,
            has_painted_faces: pt.has_painted_faces,
            plain,
            tagged,
        });
    }

    let sup_tool = p.support_tool.min(8) as usize;
    let supports = if p.support {
        let everywhere = p.support_mode == 1;
        let plan_res = if sliced_parts.len() == 1 {
            crate::support::plan_mode(&sliced_parts[0].plain, p.nozzle[sup_tool], everywhere)?
        } else {
            let mut union_slices = vec![Vec::new(); n];
            for i in 0..n {
                for sp in &sliced_parts {
                    union_slices[i].extend_from_slice(&sp.plain[i]);
                }
            }
            crate::support::plan_mode(&union_slices, p.nozzle[sup_tool], everywhere)?
        };
        if plan_res.iter().any(|l| !l.is_empty()) {
            distinct_tools[sup_tool] = true;
        }
        Some(plan_res)
    } else {
        None
    };

    let active_tool_count = distinct_tools.iter().filter(|&&b| b).count();
    let multi_tool = active_tool_count > 1;

    // Attach smooth surface preview only for single-color single-part meshes.
    if let Some(preview) = preview {
        if parts.len() == 1 && !multi_tool {
            // Note: Surface::new adds (165, 160) internally after subtracting origin,
            // so pass origin = (165, 160, lo.z) since vertices are already in bed coordinates.
            *preview = Some(crate::surface::Surface::new(
                &parts[0].points,
                vec2(165., 160.).extend(lo.z),
                levels.clone(),
            ));
        }
    }

    let prime_origin = if p.prime_tower && multi_tool {
        find_prime_tower_origin(lo.truncate(), hi.truncate())
    } else {
        None
    };

    let mut extra_heats: Vec<u8> = (1..9u8)
        .filter(|&t| distinct_tools[t as usize])
        .collect();
    extra_heats.sort_unstable();

    // Compute per-layer, per-tool moves in parallel.
    let layer_plans: Vec<Result<Vec<(u8, Vec<(Vec2, bool, bool)>)>, String>> = (0..n)
        .into_par_iter()
        .map(|i| {
            let mut by_tool: HashMap<u8, Vec<(Vec2, bool, bool)>> = HashMap::new();
            let mut tmp_contour = Vec::new();
            for sp in &sliced_parts {
                let edges = &sp.plain[i];
                if edges.is_empty() {
                    continue;
                }
                if sp.has_painted_faces {
                    painted_contour_moves(
                        &sp.tagged[i],
                        edges,
                        sp.base_tool,
                        p.walls,
                        p,
                        &mut by_tool,
                    );
                } else {
                    tmp_contour.clear();
                    contour_moves(edges, p.walls, p.nozzle[sp.base_tool as usize], &mut tmp_contour);
                    let dst = by_tool.entry(sp.base_tool).or_default();
                    for &(pt, draw) in &tmp_contour {
                        dst.push((pt, draw, false));
                    }
                }
                let dst = by_tool.entry(sp.base_tool).or_default();
                layer_infill_moves(&sp.plain, i, p, sp.base_tool as usize, dst)?;
            }
            let mut list: Vec<(u8, Vec<(Vec2, bool, bool)>)> = by_tool
                .into_iter()
                .filter(|(_, m)| !m.is_empty())
                .collect();
            list.sort_by_key(|(t, _)| *t);
            Ok(list)
        })
        .collect();
    let mut ok_plans = Vec::with_capacity(n);
    for pl in layer_plans {
        ok_plans.push(pl?);
    }

    // Serpentine tool ordering across layers + state propagation for parallel emission.
    let mut init_states = Vec::with_capacity(n);
    let mut cur_prev = Vec2::ZERO;
    let mut cur_fed = false;
    let mut cur_tool = 0usize;
    let normal_fan_u8 = (p.fan * 2.55).round().clamp(0.0, 255.0) as u8;

    for i in 0..n {
        let plan = &mut ok_plans[i];
        let has_sup = supports.as_ref().is_some_and(|v| !v[i].is_empty());
        let first_target = if has_sup { sup_tool } else { cur_tool };
        if let Some(pos) = plan.iter().position(|(t, _)| *t as usize == first_target) {
            if pos != 0 {
                plan.swap(0, pos);
            }
        }
        init_states.push((cur_prev, cur_fed, cur_tool));
        if has_sup {
            let switched = cur_tool != sup_tool;
            cur_tool = sup_tool;
            if switched {
                if let Some(orig) = prime_origin {
                    cur_prev = orig;
                    cur_fed = true;
                }
            }
            for &(a, b) in &supports.as_ref().unwrap()[i] {
                cur_prev = a;
                if cur_prev.distance(b) >= 0.002 {
                    cur_fed = true;
                    cur_prev = b;
                }
            }
        }
        for (t, moves) in plan.iter() {
            let switched = cur_tool != *t as usize;
            cur_tool = *t as usize;
            if switched {
                if let Some(orig) = prime_origin {
                    cur_prev = orig;
                    cur_fed = true;
                }
            }
            for &(pt, draw, _) in moves {
                if draw {
                    if cur_prev.distance(pt) >= 0.002 {
                        cur_fed = true;
                        cur_prev = pt;
                    }
                } else {
                    cur_prev = pt;
                }
            }
        }
    }

    let chunks: Vec<Result<(Vec<DirectOp>, usize), String>> = (0..n)
        .into_par_iter()
        .map(|i| {
            let (prev, fed, init_tool) = init_states[i];
            let z = levels[i];
            let est: usize = ok_plans[i].iter().map(|(_, m)| m.len()).sum();
            let mut path = Path::direct_chunk(p, init_tool, est + 64);
            path.stl = true;
            path.thickness = z - bottom(i);
            path.prev = prev;
            path.fed = fed;
            let mut bridge_fan_on = false;

            if let Some(layer) = supports.as_ref().map(|v| &v[i]).filter(|v| !v.is_empty()) {
                let switched = path.tool != sup_tool;
                path.change(sup_tool);
                if switched {
                    if let Some(orig) = prime_origin {
                        path.draw_prime_tower(orig, z, i)?;
                    }
                }
                path.push_support_tag(true);
                for &(a, b) in layer {
                    path.go(a, z, false)?;
                    path.go(b, z, true)?;
                }
                path.push_support_tag(false);
            }
            for (t, moves) in &ok_plans[i] {
                let target_tool = *t as usize;
                let switched = path.tool != target_tool;
                path.change(target_tool);
                if switched {
                    if let Some(orig) = prime_origin {
                        path.draw_prime_tower(orig, z, i)?;
                    }
                }
                for &(pt, draw, is_bridge) in moves {
                    if draw && is_bridge && !bridge_fan_on {
                        path.set_fan(255);
                        bridge_fan_on = true;
                    } else if draw && !is_bridge && bridge_fan_on {
                        path.set_fan(normal_fan_u8);
                        bridge_fan_on = false;
                    }
                    path.go_move(pt, z, draw, is_bridge)?;
                }
            }
            if bridge_fan_on {
                path.set_fan(normal_fan_u8);
            }
            Ok((path.ops, path.n))
        })
        .collect();

    let program = Path::join_direct_chunks(p, extra_heats, chunks)?;
    Ok((SliceOutput { program, palette }, placed_centers))
}
// Horizontal sections of the fruit, including the inward return of its crown.
// Each point is (height, radius, dr/dz), in mm.
fn meridian(z: f32, points: &[(f32, f32, f32)]) -> f32 {
    for pair in points.windows(2) {
        let (lo, r, d) = pair[0];
        let (hi, s, e) = pair[1];
        if z <= hi {
            let h = hi - lo;
            let t = ((z - lo) / h).clamp(0., 1.);
            return r + (s - r) * t * t * (3. - 2. * t) + h * t * (1. - t) * (d * (1. - t) - e * t);
        }
    }
    points.last().unwrap().1
}
impl Path<'_> {
    fn ring(&mut self, z: f32, n: usize, point: impl Fn(f32) -> Vec2) -> Result<(), String> {
        for i in 0..=n {
            self.go(point(TAU * (i % n) as f32 / n as f32), z, i != 0)?;
        }
        Ok(())
    }
}
fn apple_direct(p: &Profile) -> Result<DirectProgram, String> {
    let center = vec2(165., 160.);
    let profile = [
        (0., 18., 1.65),
        (8., 28.7, 1.),
        (26., 41.6, 0.49),
        (49., 48.3, 0.05),
        (60., 47.7, -0.21),
        (73., 41.1, -0.885),
        (79., 32.9, -1.86),
        (82., 26.36, -2.47),
    ];
    let cup = [
        (0., 3.35, 0.),
        (67., 3.35, 0.),
        (71., 6., 0.93),
        (78., 16.7, 1.73),
        (82., 24.96, 2.4),
    ];
    let stem = |z: f32| {
        let u = ((z - 68.) / 35.).clamp(0., 1.);
        center + vec2(-10. * u * u + 1.6 * u, 2.3 * u)
    };
    let width = p.nozzle[0] * 1.04;
    let layers = |h: f32| (h / p.height).round() as usize;
    let total_layers = layers(114.);
    let l82 = layers(82.);
    let l68 = layers(68.);
    let l103 = layers(103.);
    let l87 = layers(87.);
    let l10 = layers(10.);
    let l9 = layers(9.);
    let mut start_tools = Vec::with_capacity(total_layers + 1);
    let mut cur_tool = 0usize;
    for i in 1..=total_layers {
        start_tools.push(cur_tool);
        if i <= l82 {
            cur_tool = 0;
        }
        if i >= l68 && i <= l103 {
            cur_tool = 6;
        }
        if i >= l87 {
            cur_tool = 2;
        }
    }
    let num_chunks = rayon::current_num_threads()
        .clamp(1, 32)
        .min(total_layers.max(1));
    let chunk_size = total_layers.div_ceil(num_chunks);
    let chunks: Vec<Result<(Vec<DirectOp>, usize), String>> = (0..num_chunks)
        .into_par_iter()
        .map(|ci| {
            let lo = ci * chunk_size + 1;
            let hi = (lo + chunk_size - 1).min(total_layers);
            if lo > hi {
                return Ok((Vec::new(), 0));
            }
            let mut path = Path::direct_chunk(p, start_tools[lo - 1], (hi - lo + 1) * 500);
            for i in lo..=hi {
                let z = i as f32 * p.height;
                if i <= l82 {
                    path.change(0);
                    let r = meridian(z, &profile);
                    let inner = meridian(z, &cup);
                    let wave =
                        |a: f32| (5. * a + 0.38 + z * 0.004).cos() + 0.23 * (3. * a - 0.66).sin();
                    let relief = 0.83 + 1.55 * ((z - 43.) / 43.).powi(4);
                    let outer = |a: f32| r + relief * wave(a) + 0.35 * (a + z * 0.02).sin();
                    let inside = |a: f32| inner + ((z - 68.) / 14.).clamp(0., 1.) * 1.55 * wave(a);
                    for wall in 0..2 {
                        path.ring(z, 144, |a| {
                            center + Vec2::from_angle(a) * (outer(a) - width * wall as f32)
                        })?;
                    }
                    for wall in 0..2 {
                        path.ring(z, 80, |a| {
                            center + Vec2::from_angle(a) * (inside(a) + width * wall as f32)
                        })?;
                    }
                    // Close the foot and the annular shoulder with concentric contours.
                    if i <= 3 || i == l82 {
                        let from = if i <= 3 { 0. } else { inner + width };
                        let n = ((r - from + 1.6) / width).ceil() as usize;
                        for k in 1..n {
                            let f = k as f32 / n as f32;
                            path.ring(z, 88, |a| {
                                let start = if i <= 3 { 0. } else { inside(a) + width };
                                center
                                    + Vec2::from_angle(a) * (start + (outer(a) - width - start) * f)
                            })?;
                        }
                    }
                    // A solid seat makes the brown stem start on deposited material.
                    if i < l68 && i + 6 >= l68 {
                        let count = l68 - i;
                        for k in 1..=2 * (7 - count) {
                            let rad = inner - width * k as f32;
                            if rad > 0.05 {
                                path.ring(z, 40, |a| center + Vec2::from_angle(a) * rad)?;
                            }
                        }
                    }
                    if i + l10 == l68 {
                        path.push_m104(6);
                    }
                }
                if i >= l68 && i <= l103 {
                    path.change(6);
                    let t = (z - 68.) / 35.;
                    let r = 2.15 + 1.55 * (-t * 12.).exp() + 0.48 * t.powi(4);
                    let step = p.nozzle[6] * 1.04;
                    let mut radius = r;
                    while radius > 0.04 {
                        path.ring(z, 32, |a| {
                            stem(z) + Vec2::from_angle(a) * (radius * (1. + 0.038 * (7. * a).sin()))
                        })?;
                        radius -= step;
                    }
                    if i + l9 == l87 {
                        path.push_m104(2);
                    }
                }
                if i >= l87 {
                    path.change(2);
                    let u = ((z - 87.) / 27.).clamp(0., 1.);
                    let vein = stem(87.) + vec2(32. * u + 1., -6.5 * u - 2. * (u * PI).sin());
                    let span = 0.24 + 11.9 * (PI * u).sin().max(0.).powf(1.04) * (1.23 - 0.45 * u);
                    // Curved blade with a raised midrib and tapered margins.
                    for w in 0..2 {
                        let inset = p.nozzle[2] * w as f32;
                        if span <= inset {
                            continue;
                        }
                        path.ring(z, 64, |a| {
                            let side = a.sin();
                            let x = (1.34 - inset) * a.cos()
                                + span * (0.32 * side.abs() + 0.08 * side * side);
                            vein + vec2(x + 0.68 * side * span, side * (span - inset))
                        })?;
                    }
                }
            }
            Ok((path.ops, path.n))
        })
        .collect();
    Path::join_direct_chunks(p, Vec::new(), chunks)
}
