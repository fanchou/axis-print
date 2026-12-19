use glam::{vec2, vec3, Vec2, Vec3};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::f32::consts::PI;
#[path = "cycle.rs"]
mod cycle;
#[path = "interlock.rs"]
mod interlock;
pub(crate) use interlock::Changer;
#[path = "motion.rs"]
mod motion;
pub(crate) use cycle::{mechanism, seat, waypoint};
pub use cycle::{END_PHASES, PHASES};
pub const COLORS: [u32; 9] = [
    0xff7435, 0xf2e7cf, 0x25c4ba, 0x4688f7, 0xffca42, 0xe65365, 0x9761ee, 0x90cf47, 0x535e70,
];
pub const LIMIT: usize = 2_000_000;
#[derive(Clone, Copy, Default)]
pub struct Step {
    pub a: Vec3,
    pub b: Vec3,
    pub start: f64,
    pub end: f64,
    pub speed: f32,
    pub entry: f32,
    pub exit: f32,
    pub length: f32,
    pub consumed: f32,
    pub height: f32,
    pub width: f32,
    pub volume: f32,
    pub tool: usize,
    pub line: usize,
    pub layer: usize,
    pub mode: &'static str,
    pub lift: [f32; 2],
    pub fan: f32,
    pub risk: bool,
    pub support: bool,
    pub debt: f32,
}
#[derive(Clone, Debug)]
enum CodeStorage {
    Text {
        text: String,
        ranges: Vec<(u32, u32)>,
    },
    Direct(crate::generate::DirectProgram),
}
impl Default for CodeStorage {
    fn default() -> Self {
        Self::Text {
            text: String::new(),
            ranges: Vec::new(),
        }
    }
}
#[derive(Clone, Default, Debug)]
pub struct CodeLines {
    inner: CodeStorage,
}
impl PartialEq for CodeLines {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        match (&self.inner, &other.inner) {
            (
                CodeStorage::Text {
                    text: t1,
                    ranges: r1,
                },
                CodeStorage::Text {
                    text: t2,
                    ranges: r2,
                },
            ) => {
                if t1 == t2 && r1 == r2 {
                    return true;
                }
                r1.iter().zip(r2).all(|(&(a0, a1), &(b0, b1))| {
                    t1[a0 as usize..a1 as usize] == t2[b0 as usize..b1 as usize]
                })
            }
            _ => (0..self.len()).all(|i| self.get_cow(i) == other.get_cow(i)),
        }
    }
}
impl Eq for CodeLines {}
impl CodeLines {
    pub fn from_str(code: &str) -> Self {
        let base = code.as_ptr() as usize;
        let mut ranges = Vec::with_capacity(code.len() / 24 + 16);
        for line in code.lines() {
            let start = (line.as_ptr() as usize - base) as u32;
            ranges.push((start, start + line.len() as u32));
        }
        Self {
            inner: CodeStorage::Text {
                text: code.to_owned(),
                ranges,
            },
        }
    }
    pub(crate) fn from_direct(prog: crate::generate::DirectProgram) -> Self {
        Self {
            inner: CodeStorage::Direct(prog),
        }
    }
    #[inline]
    pub fn len(&self) -> usize {
        match &self.inner {
            CodeStorage::Text { ranges, .. } => ranges.len(),
            CodeStorage::Direct(p) => p.len(),
        }
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    #[inline]
    pub fn get(&self, i: usize) -> Option<&str> {
        match &self.inner {
            CodeStorage::Text { text, ranges } => {
                let &(a, b) = ranges.get(i)?;
                Some(&text[a as usize..b as usize])
            }
            CodeStorage::Direct(_) => None,
        }
    }
    #[inline]
    pub fn get_cow(&self, i: usize) -> Option<Cow<'_, str>> {
        match &self.inner {
            CodeStorage::Text { text, ranges } => {
                let &(a, b) = ranges.get(i)?;
                Some(Cow::Borrowed(&text[a as usize..b as usize]))
            }
            CodeStorage::Direct(p) => p.line_at(i).map(Cow::Owned),
        }
    }
    pub fn slice(&self, range: std::ops::Range<usize>) -> Vec<Cow<'_, str>> {
        match &self.inner {
            CodeStorage::Text { text, ranges } => ranges[range]
                .iter()
                .map(|&(a, b)| Cow::Borrowed(&text[a as usize..b as usize]))
                .collect(),
            CodeStorage::Direct(p) => range.filter_map(|i| p.line_at(i).map(Cow::Owned)).collect(),
        }
    }
    pub fn join(&self, sep: &str) -> String {
        match &self.inner {
            CodeStorage::Text { text, ranges } => {
                if ranges.is_empty() {
                    return String::new();
                }
                let total: usize = ranges.iter().map(|&(a, b)| (b - a) as usize).sum::<usize>()
                    + sep.len() * (ranges.len() - 1);
                let mut out = String::with_capacity(total);
                for (i, &(a, b)) in ranges.iter().enumerate() {
                    if i > 0 {
                        out.push_str(sep);
                    }
                    out.push_str(&text[a as usize..b as usize]);
                }
                out
            }
            CodeStorage::Direct(p) => p.join(sep),
        }
    }
}

#[derive(Default)]
pub struct Job {
    pub(crate) surface: Option<crate::surface::Surface>,
    pub setup: crate::calibration::Setup,
    pub applied: [Vec2; 9],
    pub survey: Value,
    pub quality: Value,
    pub metrics: Vec<[f32; 3]>,
    pub steps: Vec<Step>,
    pub layers: Vec<usize>,
    pub swaps: Vec<usize>,
    pub tail: Option<usize>,
    pub warnings: Vec<(usize, String)>,
    pub warn_count: usize,
    pub code: CodeLines,
    pub total: f64,
    pub usage: [f64; 9],
    pub deposited: [f64; 9],
    pub blocked: bool,
    pub incomplete: bool,
    pub samples: usize,
    pub peak: f32,
    pub span: [Vec3; 2],
    heat: [Vec<(f64, f32, f32)>; 11],
    tracks: [Vec<(usize, f64)>; 9],
    pub dia: f32,
    pub filaments: [f32; 9],
    pub colors: [u32; 9],
}
// Arc centres are relative to the start (G17). Keep the parent program line for every chord.
fn arc(
    start: Vec2,
    end: Vec2,
    ij: Vec2,
    radius: Option<f32>,
    cw: bool,
) -> Result<(Vec2, f32, usize), String> {
    let chord = end - start;
    let sign = if cw { -1. } else { 1. };
    let center = if let Some(r) = radius {
        let h = r * r - 0.25 * chord.length_squared();
        if h < -0.0001 || chord.length() < 0.0001 {
            return Err("R 圆弧无解".into());
        }
        (start + end) * 0.5 + chord.normalize().perp() * sign * r.signum() * h.max(0.).sqrt()
    } else {
        start + ij
    };
    let v = start - center;
    let w = end - center;
    let r = v.length();
    if !(0.0001..=5000.).contains(&r) || (r - w.length()).abs() > 0.05 {
        return Err("圆弧半径或圆心无效".into());
    }
    let mut angle = v.perp_dot(w).atan2(v.dot(w));
    if angle * sign <= 0. {
        angle += std::f32::consts::TAU * sign
    }
    let step = (2. * (1. - 0.02 / r).clamp(-1., 1.).acos()).min(0.12);
    let n = (angle.abs() / step).ceil() as usize;
    Ok((center, angle, n.max(1)))
}

const SLOT_E: usize = 3;
const SLOT_F: usize = 4;
const SLOT_I: usize = 5;
const SLOT_J: usize = 6;
const SLOT_R: usize = 7;
const SLOT_S: usize = 8;
const SLOT_P: usize = 9;
const SLOT_T: usize = 10;

#[inline]
fn letter_slot(c: u8) -> Option<usize> {
    match c {
        b'X' => Some(0),
        b'Y' => Some(1),
        b'Z' => Some(2),
        b'E' => Some(3),
        b'F' => Some(4),
        b'I' => Some(5),
        b'J' => Some(6),
        b'R' => Some(7),
        b'S' => Some(8),
        b'P' => Some(9),
        b'T' => Some(10),
        _ => None,
    }
}

struct ParsedLine {
    vals: [f32; 5],
    extra_idx: u32,
    cmd_num: i16,
    mask: u16,
    cmd_letter: u8,
    axes: u8,
    tag: u8,
    empty: bool,
}

const POW10: [f64; 10] = [1., 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9];

#[inline]
fn parse_f32_fast(bytes: &[u8]) -> Option<f32> {
    let len = bytes.len();
    if len == 0 {
        return None;
    }
    let mut i = 0;
    let neg = match bytes[0] {
        b'-' => {
            i = 1;
            true
        }
        b'+' => {
            i = 1;
            false
        }
        _ => false,
    };
    let mut mantissa = 0u64;
    let mut digits = 0u32;
    let mut sig = 0u32;
    let mut frac = 0usize;
    let mut seen_dot = false;
    while i < len {
        let b = bytes[i];
        if b.is_ascii_digit() {
            let d = (b - b'0') as u64;
            if mantissa != 0 || d != 0 {
                if sig < 8 {
                    mantissa = mantissa * 10 + d;
                    sig += 1;
                } else {
                    return std::str::from_utf8(bytes).ok()?.parse::<f32>().ok();
                }
            }
            if seen_dot {
                frac += 1;
            }
            digits += 1;
        } else if b == b'.' && !seen_dot {
            seen_dot = true;
        } else {
            return std::str::from_utf8(bytes).ok()?.parse::<f32>().ok();
        }
        i += 1;
    }
    if digits == 0 || frac >= POW10.len() {
        return std::str::from_utf8(bytes).ok()?.parse::<f32>().ok();
    }
    let v = (mantissa as f64 / POW10[frac]) as f32;
    Some(if neg { -v } else { v })
}

#[inline]
fn parse_line(line: &str, extras: &mut Vec<[f32; 6]>) -> Result<ParsedLine, String> {
    if line.len() > 8192 {
        return Err("过长".into());
    }
    let mut tag = 0u8;
    let raw = line.as_bytes();
    let mut first = 0;
    while first < raw.len() && raw[first].is_ascii_whitespace() {
        first += 1;
    }
    if raw[first..].starts_with(b";TYPE:") {
        let t = line[first + 6..].trim();
        tag = if t.eq_ignore_ascii_case("Support") {
            1
        } else {
            2
        };
    }
    // Fast path: no parenthesis comments (99.99% of lines).
    let mut has_paren = false;
    let mut end = raw.len();
    for (idx, &b) in raw.iter().enumerate() {
        if b == b'(' || b == b')' {
            has_paren = true;
            break;
        }
        if b == b';' || b == b'*' {
            end = idx;
            break;
        }
    }
    if has_paren {
        let mut depth = 0usize;
        let mut buf = Vec::with_capacity(raw.len());
        for &b in raw {
            match b {
                b'(' => {
                    depth += 1;
                    buf.push(b' ');
                }
                b')' if depth > 0 => depth -= 1,
                b')' => return Err("多余的注释结束符".into()),
                _ if depth > 0 => {}
                b';' | b'*' => break,
                _ => buf.push(b.to_ascii_uppercase()),
            }
        }
        if depth != 0 {
            return Err("括号注释未闭合".into());
        }
        return parse_words(line, &buf, tag, extras);
    }
    parse_words(line, &raw[..end], tag, extras)
}

#[inline]
fn parse_words(
    orig: &str,
    raw: &[u8],
    tag: u8,
    extras: &mut Vec<[f32; 6]>,
) -> Result<ParsedLine, String> {
    let mut lo = 0;
    let mut hi = raw.len();
    while lo < hi && raw[lo].is_ascii_whitespace() {
        lo += 1;
    }
    while hi > lo && raw[hi - 1].is_ascii_whitespace() {
        hi -= 1;
    }
    let bytes = &raw[lo..hi];
    if bytes.is_empty() || bytes == b"%" {
        return Ok(ParsedLine {
            vals: [0.; 5],
            extra_idx: u32::MAX,
            cmd_num: 0,
            mask: 0,
            cmd_letter: 0,
            axes: 0,
            tag,
            empty: true,
        });
    }
    let mut cmd_letter = 0u8;
    let mut cmd_num = 0i16;
    let mut axes = 0u8;
    let mut mask = 0u16;
    let mut vals = [0f32; 5];
    let mut extra_vals = [0f32; 6];
    let mut has_extra = false;
    let mut k = 0usize;
    let blen = bytes.len();
    while k < blen {
        let c = bytes[k].to_ascii_uppercase();
        k += 1;
        if !c.is_ascii_uppercase() {
            continue;
        }
        match c {
            b'X' => axes |= 1,
            b'Y' => axes |= 2,
            b'Z' => axes |= 4,
            _ => {}
        }
        let start = k;
        if k < blen && matches!(bytes[k], b'-' | b'+') {
            k += 1;
        }
        while k < blen && (bytes[k].is_ascii_digit() || bytes[k] == b'.') {
            k += 1;
        }
        if k == start {
            if matches!(c, b'X' | b'Y' | b'Z' | b'E') && !(cmd_letter == b'G' && cmd_num == 28) {
                return Err(format!("缺少 {} 的数值", c as char));
            }
            continue;
        }
        let n = parse_f32_fast(&bytes[start..k]).ok_or_else(|| "数字格式错误".to_string())?;
        if !n.is_finite() || n.abs() > 1e8 {
            return Err("数值异常".into());
        }
        if cmd_letter == 0 && matches!(c, b'M' | b'G' | b'T') {
            if n.fract() != 0. {
                return Err("不支持小数指令".into());
            }
            cmd_letter = c;
            cmd_num = n.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        } else {
            if matches!(c, b'G' | b'M')
                || (c == b'T' && !(cmd_letter == b'M' && matches!(cmd_num, 104 | 109)))
            {
                return Err(format!("包含多个指令，请分行：{orig}"));
            }
            if let Some(slot) = letter_slot(c) {
                mask |= 1u16 << slot;
                if slot < 5 {
                    vals[slot] = n;
                } else {
                    extra_vals[slot - 5] = n;
                    has_extra = true;
                }
            }
        }
    }
    let extra_idx = if has_extra {
        let idx = extras.len() as u32;
        extras.push(extra_vals);
        idx
    } else {
        u32::MAX
    };
    Ok(ParsedLine {
        vals,
        extra_idx,
        cmd_num,
        mask,
        cmd_letter,
        axes,
        tag,
        empty: false,
    })
}
impl Job {
    pub fn used(&self, i: usize, f: f32) -> [f64; 9] {
        let s = self.steps[i];
        std::array::from_fn(|n| {
            let a = &self.tracks[n];
            let k = a.partition_point(|v| v.0 < i);
            (if k == 0 { 0. } else { a[k - 1].1 })
                + if n == s.tool {
                    (f * s.consumed) as f64
                } else {
                    0.
                }
        })
    }

    pub(crate) fn warn(&mut self, line: usize, msg: &str) {
        self.warn_count += 1;
        if self.warnings.len() < 160 {
            self.warnings.push((line, msg.into()));
        }
    }
    pub(crate) fn block(&mut self, line: usize, msg: &str) {
        self.blocked = true;
        self.warn(line, msg);
    }
    pub fn check_status(&self) -> &'static str {
        if self.incomplete {
            "检查不完整"
        } else if self.blocked {
            "预检未通过"
        } else if self.warn_count > 0 {
            "有提示"
        } else {
            "通过"
        }
    }
    fn push(&mut self, mut s: Step, dt: f64) {
        s.start = self.total;
        self.total += dt.max(0.000001);
        s.end = self.total;
        if s.consumed > 0. {
            self.usage[s.tool] += s.consumed as f64;
            self.tracks[s.tool].push((self.steps.len(), self.usage[s.tool]));
        }
        if s.volume > 0. {
            self.deposited[s.tool] += s.volume as f64;
            self.span[0] = self.span[0].min(s.a.min(s.b) - Vec3::Z * s.height);
            self.span[1] = self.span[1].max(s.a.max(s.b));
        }
        self.steps.push(s)
    }
    fn rate(i: usize, heating: bool) -> f32 {
        match (i, heating) {
            (9, true) => 0.55,
            (10, true) => 0.18,
            (_, true) => 4.8,
            (9, false) => 0.12,
            (10, false) => 0.06,
            _ => 1.3,
        }
    }
    pub fn temp(&self, i: usize, t: f64) -> [f32; 2] {
        let a = &self.heat[i];
        let (start, from, to) = a[a.partition_point(|x| x.0 <= t).saturating_sub(1)];
        let diff = to.max(25.) - from;
        [
            from + diff.signum()
                * diff
                    .abs()
                    .min((t - start).max(0.) as f32 * Self::rate(i, diff > 0.)),
            to,
        ]
    }
    #[inline]
    pub(crate) fn temp_cursor(&self, i: usize, t: f64, cursor: &mut usize) -> f32 {
        let a = &self.heat[i];
        let mut idx = *cursor;
        while idx + 1 < a.len() && a[idx + 1].0 <= t {
            idx += 1;
        }
        *cursor = idx;
        let (start, from, to) = a[idx];
        let diff = to.max(25.) - from;
        if diff == 0. {
            return from;
        }
        from + diff.signum()
            * diff
                .abs()
                .min((t - start).max(0.) as f32 * Self::rate(i, diff > 0.))
    }
    pub fn parse(code: &str, profile: &crate::generate::Profile) -> Result<Self, String> {
        let mut j = Self::program(code, profile)?;
        crate::inspect::audit(&mut j);
        Ok(j)
    }
    fn program(code: &str, profile: &crate::generate::Profile) -> Result<Self, String> {
        Self::program_owned(code.to_owned(), profile)
    }
    pub(crate) fn program_owned(
        code_owned: String,
        profile: &crate::generate::Profile,
    ) -> Result<Self, String> {
        profile.check()?;
        let bytes = code_owned.as_bytes();
        let len = bytes.len();
        // Split into newline-aligned byte chunks and lex + record line ranges in parallel!
        let num_chunks = if len >= 65536 {
            rayon::current_num_threads().clamp(1, 32)
        } else {
            1
        };
        let mut splits = Vec::with_capacity(num_chunks + 1);
        splits.push(0usize);
        if num_chunks > 1 {
            let step = len / num_chunks;
            for c in 1..num_chunks {
                let mut p = c * step;
                while p < len && bytes[p] != b'\n' {
                    p += 1;
                }
                if p < len {
                    p += 1;
                }
                if p > *splits.last().unwrap() {
                    splits.push(p);
                }
            }
        }
        if *splits.last().unwrap() < len {
            splits.push(len);
        }
        let n_chunks = splits.len() - 1;

        // Single parallel pass: scan line ranges AND parse lines simultaneously.
        struct ChunkOut {
            ranges: Vec<(u32, u32)>,
            parsed: Result<Vec<ParsedLine>, (usize, String)>,
            extras: Vec<[f32; 6]>,
        }
        let code_str = code_owned.as_str();
        let parsed_chunks: Vec<ChunkOut> = (0..n_chunks)
            .into_par_iter()
            .map(|ci| {
                let start = splits[ci];
                let end = splits[ci + 1];
                let slice = &bytes[start..end];
                let est = slice.len() / 24 + 8;
                let mut ranges = Vec::with_capacity(est);
                let mut out = Vec::with_capacity(est);
                let mut extras = Vec::new();
                let mut err: Option<(usize, String)> = None;
                let mut pos = 0usize;
                let mut local_k = 0usize;
                while pos < slice.len() {
                    let line_start = pos;
                    while pos < slice.len() && slice[pos] != b'\n' {
                        pos += 1;
                    }
                    let mut line_end = pos;
                    if line_end > line_start && slice[line_end - 1] == b'\r' {
                        line_end -= 1;
                    }
                    let a = start + line_start;
                    let b = start + line_end;
                    ranges.push((a as u32, b as u32));
                    if err.is_none() {
                        match parse_line(&code_str[a..b], &mut extras) {
                            Ok(pl) => out.push(pl),
                            Err(e) => err = Some((local_k, e)),
                        }
                    }
                    local_k += 1;
                    if pos < slice.len() {
                        pos += 1;
                    }
                }
                ChunkOut {
                    ranges,
                    parsed: match err {
                        Some(e) => Err(e),
                        None => Ok(out),
                    },
                    extras,
                }
            })
            .collect();

        let n_lines: usize = parsed_chunks.iter().map(|c| c.ranges.len()).sum();
        if n_lines > 1_500_000 {
            return Err("程序过大，最多支持 80 万段运动".into());
        }

        let mut all_ranges = Vec::with_capacity(n_lines);
        let mut chunk_res = Vec::with_capacity(n_chunks);
        let mut base_ln = 0usize;
        for c in parsed_chunks {
            let cnt = c.ranges.len();
            all_ranges.extend_from_slice(&c.ranges);
            chunk_res.push((base_ln, c.parsed, c.extras));
            base_ln += cnt;
        }
        let code_lines = CodeLines {
            inner: CodeStorage::Text {
                text: code_owned,
                ranges: all_ranges,
            },
        };

        let mut j = Job {
            setup: profile.setup,
            dia: profile.nozzle[0],
            colors: profile.colors,
            filaments: std::array::from_fn(|i| profile.filament(i)),
            span: [Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)],
            code: code_lines,
            steps: Vec::with_capacity(n_lines.min(LIMIT)),
            ..Default::default()
        };
        j.tracks[0].reserve((n_lines / 2).min(LIMIT));
        for h in &mut j.heat {
            h.push((0., 25., 0.));
        }
        let filament_area: [f32; 9] =
            std::array::from_fn(|k| PI * (profile.filament(k) * 0.5f32).powi(2));
        let mut pos = vec3(0., 0., 0.);
        let (mut relative, mut erel) = (false, false);
        let (mut e, mut feed, mut z, mut h, mut fan) = (0f32, 100f32, 0f32, 0.2f32, 0f32);
        let mut offset = Vec3::ZERO;
        let mut tool = 0usize;
        let mut debt = [0f32; 9];
        let mut support = false;
        let mut pending = None;

        let mut idx = 0usize;
        for (chunk_base, chunk, extras) in chunk_res {
            let chunk = match chunk {
                Ok(v) => v,
                Err((local_k, e)) => return Err(format!("第 {} 行{e}", chunk_base + local_k + 1)),
            };
            for pl in chunk {
                let ln = idx + 1;
                if j.steps.len() >= LIMIT {
                    return Err("程序过大，最多支持 80 万段运动".into());
                }
                if pl.tag == 1 {
                    support = true;
                } else if pl.tag == 2 {
                    support = false;
                }
                if pl.empty {
                    idx += 1;
                    continue;
                }
                let cmd = if pl.cmd_letter != 0 {
                    Some((pl.cmd_letter, pl.cmd_num as i32))
                } else {
                    None
                };
                if !matches!(cmd, Some((b'G', 0..=3))) {
                    if let Some(first) = pending.take() {
                        motion::plan(&mut j.steps[first..], &mut j.total);
                    }
                }
                let get = |slot: usize| {
                    if (pl.mask & (1u16 << slot)) != 0 {
                        Some(if slot < 5 {
                            pl.vals[slot]
                        } else {
                            extras[pl.extra_idx as usize][slot - 5]
                        })
                    } else {
                        None
                    }
                };
                let val = |slot: usize| get(slot).unwrap_or(0.);
                let mut s = Step {
                    a: pos,
                    b: pos,
                    tool,
                    line: ln,
                    layer: j.layers.len(),
                    fan,
                    ..Default::default()
                };
                match cmd {
                    Some((b'G', 90)) => relative = false,
                    Some((b'G', 91)) => relative = true,
                    Some((b'M', 82)) => erel = false,
                    Some((b'M', 83)) => erel = true,
                    Some((b'G', 92)) => {
                        e = get(SLOT_E).unwrap_or(e);
                        for i in 0..3 {
                            if let Some(v) = get(i) {
                                offset[i] = pos[i] - v
                            }
                        }
                    }
                    Some((b'G', 28)) => {
                        s.mode = "归零";
                        let mut axes = [(pl.axes & 1) != 0, (pl.axes & 2) != 0, (pl.axes & 4) != 0];
                        if !axes.iter().any(|v| *v) {
                            axes.fill(true);
                        }
                        for axis in 0..3 {
                            if axes[axis] {
                                s.b[axis] = 0.;
                                offset[axis] = 0.;
                            }
                        }
                        pos = s.b;
                        j.push(s, 3.);
                    }
                    Some((b'M', 0 | 1 | 25 | 226 | 600)) => {
                        let line = j.code.get(idx).unwrap_or("");
                        return Err(format!(
                            "第 {ln} 行需要暂停或换料确认，当前无法自动执行：{line}"
                        ));
                    }
                    Some((b'G', 4)) => {
                        s.mode = "等待";
                        j.push(s, (val(SLOT_P) / 1000. + val(SLOT_S)) as f64)
                    }
                    Some((b'M', 106)) => fan = (get(SLOT_S).unwrap_or(255.) / 2.55).clamp(0., 100.),
                    Some((b'M', 107)) => fan = 0.,
                    Some((b'M', m @ (104 | 109 | 140 | 190 | 141 | 191))) => {
                        let i = match m {
                            140 | 190 => 9,
                            141 | 191 => 10,
                            _ => {
                                let n = get(SLOT_T).unwrap_or(tool as f32);
                                if n.fract() != 0. || !(0.0..=8.).contains(&n) {
                                    return Err(format!("第 {ln} 行喷头不存在"));
                                }
                                n as usize
                            }
                        };
                        let max = match i {
                            9 => 120.,
                            10 => 65.,
                            _ => 350.,
                        };
                        let target = get(SLOT_S).or(get(SLOT_R)).unwrap_or(0.);
                        if !(0.0..=max).contains(&target) {
                            j.block(ln, "设定温度越界，已限幅")
                        }
                        let target = target.clamp(0., max);
                        let from = j.temp(i, j.total)[0];
                        j.heat[i].push((j.total, from, target));
                        if matches!(m, 109 | 190 | 191) && (target > from || get(SLOT_R).is_some())
                        {
                            s.mode = match i {
                                9 => "热床预热",
                                10 => "腔体调温",
                                _ => "喷嘴调温",
                            };
                            j.push(
                                s,
                                ((target.max(25.) - from).abs() / Self::rate(i, target > from))
                                    as f64,
                            )
                        }
                    }
                    Some((b'T', t)) => {
                        if !(0..9).contains(&t) {
                            return Err(format!("第 {ln} 行仅支持 T0 – T8"));
                        }
                        if t as usize != tool {
                            j.exchange(s, t as usize)?;
                            tool = t as usize;
                        }
                    }
                    Some((b'G', motion @ 0..=3)) => {
                        if let Some(f) = get(SLOT_F) {
                            if f < 0.001 {
                                return Err(format!("第 {ln} 行进给速度无效"));
                            }
                            feed = f / 60.;
                            if feed > 1400. {
                                j.warn(ln, "速度超过 1400 mm/s，已限速");
                                feed = 1400.
                            }
                        }
                        for i in 0..3 {
                            if let Some(v) = get(i) {
                                s.b[i] = v + if relative { pos[i] } else { offset[i] };
                            }
                        }
                        let de = get(SLOT_E).map_or(0., |v| {
                            if erel {
                                e += v;
                                v
                            } else {
                                let d = v - e;
                                e = v;
                                d
                            }
                        });
                        let end = s.b;
                        let first = pos;
                        let (center, angle, n) = if motion >= 2 {
                            if (pos.z - end.z).abs() > 0.0001 {
                                return Err(format!("第 {ln} 行请将螺旋线离散为直线"));
                            }
                            arc(
                                first.truncate(),
                                end.truncate(),
                                vec2(val(SLOT_I), val(SLOT_J)),
                                get(SLOT_R),
                                motion == 2,
                            )
                            .map_err(|e| format!("第 {ln} 行{e}"))?
                        } else {
                            (Vec2::ZERO, 0., 1)
                        };
                        if j.steps.len() + n > LIMIT {
                            return Err("圆弧离散后超过 200 万段".into());
                        }
                        let de = de / n as f32;
                        let dia = profile.nozzle[tool];
                        let area = filament_area[tool];
                        for index in 1..=n {
                            s.volume = 0.;
                            s.risk = false;
                            s.a = pos;
                            s.b = if index == n {
                                end
                            } else {
                                (center
                                    + Vec2::from_angle(angle * index as f32 / n as f32)
                                        .rotate(first.truncate() - center))
                                .extend(end.z)
                            };
                            s.support = support;
                            s.debt = debt[tool];
                            let ext = (de - debt[tool]).max(0.);
                            debt[tool] = (debt[tool] - de).max(0.);
                            let diff = s.b - pos;
                            let d_xy2 = diff.x * diff.x + diff.y * diff.y;
                            let d_xy = d_xy2.sqrt();
                            let d = if diff.z == 0. {
                                d_xy
                            } else {
                                (d_xy2 + diff.z * diff.z).sqrt()
                            };
                            if d == 0. && de == 0. {
                                continue;
                            }
                            let outside = s.b.min_element() < 0.
                                || s.b.x > 330.
                                || s.b.y > 320.
                                || s.b.z > 325.;
                            if outside {
                                s.risk = true;
                                j.block(ln, "运动超出成型空间，仅可预览");
                                if s.b.abs().max_element() > 5000. {
                                    return Err(format!("第 {ln} 行运动量异常"));
                                }
                            }
                            if de.abs() > 10000. {
                                return Err(format!("第 {ln} 行运动量异常"));
                            }
                            s.mode = if de < 0. {
                                "回抽"
                            } else if d == 0. {
                                "送料"
                            } else {
                                "空移"
                            };
                            let len = if d > 0. { d } else { de.abs() };
                            let vol = ext * area;
                            s.consumed = vol;
                            let mut v = feed;
                            if ext > 0. && d_xy > 0.0001 {
                                if s.b.z <= 0. {
                                    j.block(ln, "挤出高度不高于平台")
                                }
                                if j.layers.is_empty() || s.b.z > z + 0.001 {
                                    h = (s.b.z - z).clamp(0.03, 1.);
                                    z = s.b.z;
                                    j.layers.push(j.steps.len());
                                    if h > dia * 0.85 {
                                        j.warn(ln, "层高超过喷嘴直径的 85%")
                                    }
                                }
                                if s.b.z < z - 0.03 {
                                    j.block(ln, "挤出低于已打印层，检查干涉")
                                }
                                s.layer = j.layers.len();
                                s.mode = "挤出";
                                s.height = h;
                                s.volume = vol;
                                s.width = (vol / (d * h)).clamp(dia * 0.3, dia * 3.);
                                let q = vol * feed / d;
                                j.peak = j.peak.max(q);
                                if q > 40.01 {
                                    j.warn(ln, "请求体积流量超过 40 mm³/s，已限流");
                                    v = v.min(40. * d / vol)
                                }
                            }
                            s.speed = v;
                            s.length = len;
                            pos = s.b;
                            pending.get_or_insert(j.steps.len());
                            // Thermal state is committed at the next non-motion command.
                            j.push(s, (len / v) as f64)
                        }
                    }
                    Some((b'G', 17 | 21)) | Some((b'M', 400 | 84 | 73)) => {}
                    Some((b'G', 18 | 19 | 20)) => {
                        return Err(format!("第 {ln} 行仅支持毫米制 XY 平面"))
                    }
                    _ => j.block(ln, "未支持的指令，仅预览其余路径"),
                }
                idx += 1;
            }
        }
        if let Some(first) = pending {
            motion::plan(&mut j.steps[first..], &mut j.total);
        }
        if j.layers.is_empty() {
            return Err("没有发现有效挤出轨迹，请检查 E 值和坐标模式".into());
        }
        let mut heat_idx = [0usize; 9];
        for i in 0..j.steps.len() {
            let (consumed, tool, start, line) = {
                let s = &j.steps[i];
                (s.consumed, s.tool, s.start, s.line)
            };
            if consumed > 0. && j.temp_cursor(tool, start, &mut heat_idx[tool]) < 160. {
                j.block(line, "低温挤出，请检查预热指令");
            }
        }
        Ok(j)
    }
    pub(crate) fn from_direct(
        prog: crate::generate::DirectProgram,
        profile: &crate::generate::Profile,
    ) -> Result<Self, String> {
        use crate::generate::DirectOp;
        profile.check()?;
        let n_lines = prog.len();
        if n_lines > 1_500_000 {
            return Err("程序过大，最多支持 80 万段运动".into());
        }
        let n_ops = prog.ops.len();
        let mut j = Job {
            setup: profile.setup,
            dia: profile.nozzle[0],
            colors: profile.colors,
            filaments: std::array::from_fn(|i| profile.filament(i)),
            span: [Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)],
            steps: Vec::with_capacity(n_ops.min(LIMIT) + 64),
            ..Default::default()
        };
        j.tracks[0].reserve((n_ops / 2).min(LIMIT));
        for h in &mut j.heat {
            h.push((0., 25., 0.));
        }
        let filament_area: [f32; 9] =
            std::array::from_fn(|k| PI * (profile.filament(k) * 0.5f32).powi(2));
        let mut pos = Vec3::ZERO;
        let mut tool = 0usize;
        let (mut z, mut h) = (0f32, 0.2f32);

        // Execute the exact 11-line header + optional extra head preheats.
        // Line 5: G28
        j.push(
            Step {
                a: pos,
                b: pos,
                tool: 0,
                line: 5,
                layer: 0,
                fan: 0.,
                mode: "归零",
                ..Default::default()
            },
            3.,
        );
        // Line 6: M141 S{chamber}
        {
            let target = profile.chamber.clamp(0., 65.);
            let from = j.temp(10, j.total)[0];
            j.heat[10].push((j.total, from, target));
        }
        // Line 7: M104 T0 S{hot[0]}
        {
            let target = profile.hot[0].clamp(0., 350.);
            let from = j.temp(0, j.total)[0];
            j.heat[0].push((j.total, from, target));
        }
        // Line 8: M190 S{bed}
        {
            let target = profile.bed.clamp(0., 120.);
            let from = j.temp(9, j.total)[0];
            j.heat[9].push((j.total, from, target));
            if target > from {
                j.push(
                    Step {
                        a: pos,
                        b: pos,
                        tool: 0,
                        line: 8,
                        layer: 0,
                        fan: 0.,
                        mode: "热床预热",
                        ..Default::default()
                    },
                    ((target.max(25.) - from).abs() / Self::rate(9, true)) as f64,
                );
            }
        }
        // Line 9: M109 T0 S{hot[0]}
        {
            let target = profile.hot[0].clamp(0., 350.);
            let from = j.temp(0, j.total)[0];
            j.heat[0].push((j.total, from, target));
            if target > from {
                j.push(
                    Step {
                        a: pos,
                        b: pos,
                        tool: 0,
                        line: 9,
                        layer: 0,
                        fan: 0.,
                        mode: "喷嘴调温",
                        ..Default::default()
                    },
                    ((target.max(25.) - from).abs() / Self::rate(0, true)) as f64,
                );
            }
        }
        // Line 10: M106 S{fan * 2.55:.0}
        let mut fan = ((profile.fan * 2.55).round() / 2.55).clamp(0., 100.);
        // Extra M104 lines in exhibits header
        for &t in &prog.extra_heats {
            let k = t as usize;
            let target = profile.hot[k].clamp(0., 350.);
            let from = j.temp(k, j.total)[0];
            j.heat[k].push((j.total, from, target));
        }

        let extrude_feed = (prog.feed_mm_min / 60.).min(1400.);
        let bridge_feed = extrude_feed.min(45.);
        let extrude_over = prog.feed_mm_min / 60. > 1400.;
        let travel_feed = 24000.0f32 / 60.;
        let retract_feed = 1800.0f32 / 60.;
        let header_len = prog.header.len();
        let mut pending: Option<usize> = None;
        let mut support = false;
        let mut debt = [0f32; 9];

        for (i, &op) in prog.ops.iter().enumerate() {
            let ln = header_len + i + 1;
            if j.steps.len() >= LIMIT {
                return Err("程序过大，最多支持 200 万段运动".into());
            }
            match op {
                DirectOp::SupportTag(v) => {
                    support = v;
                }
                DirectOp::SetFan(s) => {
                    fan = (s as f32 / 2.55).clamp(0., 100.);
                }
                DirectOp::Retract(de) => {
                    if de == 0. {
                        continue;
                    }
                    let prev_debt = debt[tool];
                    let ext = (de - prev_debt).max(0.);
                    debt[tool] = (prev_debt - de).max(0.);
                    let len = de.abs();
                    let s = Step {
                        a: pos,
                        b: pos,
                        tool,
                        line: ln,
                        layer: j.layers.len(),
                        fan,
                        support,
                        debt: prev_debt,
                        consumed: ext * filament_area[tool],
                        mode: if de < 0. { "回抽" } else { "送料" },
                        speed: retract_feed,
                        length: len,
                        ..Default::default()
                    };
                    pending.get_or_insert(j.steps.len());
                    j.push(s, (len / retract_feed) as f64);
                }
                DirectOp::Extrude { x, y, e: de } | DirectOp::BridgeExtrude { x, y, e: de } => {
                    let is_bridge = matches!(op, DirectOp::BridgeExtrude { .. });
                    let cur_feed = if is_bridge { bridge_feed } else { extrude_feed };
                    if !is_bridge && extrude_over {
                        j.warn(ln, "速度超过 1400 mm/s，已限速");
                    }
                    let b = vec3(x, y, pos.z);
                    let dx = b.x - pos.x;
                    let dy = b.y - pos.y;
                    let d = (dx * dx + dy * dy).sqrt();
                    let prev_debt = debt[tool];
                    let ext = (de - prev_debt).max(0.);
                    debt[tool] = (prev_debt - de).max(0.);
                    if d == 0. && de == 0. {
                        continue;
                    }
                    let mut s = Step {
                        a: pos,
                        b,
                        tool,
                        line: ln,
                        layer: j.layers.len(),
                        fan,
                        support,
                        debt: prev_debt,
                        ..Default::default()
                    };
                    if b.min_element() < 0. || b.x > 330. || b.y > 320. || b.z > 325. {
                        s.risk = true;
                        j.block(ln, "运动超出成型空间，仅可预览");
                        if b.abs().max_element() > 5000. {
                            return Err(format!("第 {ln} 行运动量异常"));
                        }
                    }
                    let vol = ext * filament_area[tool];
                    s.consumed = vol;
                    let mut v = cur_feed;
                    let len = if d > 0. { d } else { de.abs() };
                    if ext > 0. && d > 0.0001 {
                        if b.z <= 0. {
                            j.block(ln, "挤出高度不高于平台");
                        }
                        let dia = profile.nozzle[tool];
                        if j.layers.is_empty() || b.z > z + 0.001 {
                            h = (b.z - z).clamp(0.03, 1.);
                            z = b.z;
                            j.layers.push(j.steps.len());
                            if h > dia * 0.85 {
                                j.warn(ln, "层高超过喷嘴直径的 85%");
                            }
                        }
                        if b.z < z - 0.03 {
                            j.block(ln, "挤出低于已打印层，检查干涉");
                        }
                        s.layer = j.layers.len();
                        s.mode = "挤出";
                        s.height = h;
                        s.volume = vol;
                        s.width = (vol / (d * h)).clamp(dia * 0.3, dia * 3.);
                        let q = vol * cur_feed / d;
                        j.peak = j.peak.max(q);
                        if q > 40.01 {
                            j.warn(ln, "请求体积流量超过 40 mm³/s，已限流");
                            v = v.min(40. * d / vol);
                        }
                    } else {
                        s.mode = if d == 0. { "送料" } else { "空移" };
                    }
                    s.speed = v;
                    s.length = len;
                    pos = b;
                    pending.get_or_insert(j.steps.len());
                    j.push(s, (len / v) as f64);
                }
                DirectOp::Travel { x, y, z: tz } => {
                    let b = vec3(x, y, tz);
                    let diff = b - pos;
                    let d = diff.length();
                    if d == 0. {
                        continue;
                    }
                    let mut s = Step {
                        a: pos,
                        b,
                        tool,
                        line: ln,
                        layer: j.layers.len(),
                        fan,
                        support,
                        debt: debt[tool],
                        mode: "空移",
                        speed: travel_feed,
                        length: d,
                        ..Default::default()
                    };
                    if b.min_element() < 0. || b.x > 330. || b.y > 320. || b.z > 325. {
                        s.risk = true;
                        j.block(ln, "运动超出成型空间，仅可预览");
                        if b.abs().max_element() > 5000. {
                            return Err(format!("第 {ln} 行运动量异常"));
                        }
                    }
                    pos = b;
                    pending.get_or_insert(j.steps.len());
                    j.push(s, (d / travel_feed) as f64);
                }
                DirectOp::Heat(k) => {
                    if let Some(first) = pending.take() {
                        motion::plan(&mut j.steps[first..], &mut j.total);
                    }
                    let idx = k as usize;
                    let target = prog.hot[idx].clamp(0., 350.);
                    let from = j.temp(idx, j.total)[0];
                    j.heat[idx].push((j.total, from, target));
                }
                DirectOp::SelectTool(k) => {
                    if let Some(first) = pending.take() {
                        motion::plan(&mut j.steps[first..], &mut j.total);
                    }
                    let next = k as usize;
                    if next != tool {
                        let s = Step {
                            a: pos,
                            b: pos,
                            tool,
                            line: ln,
                            layer: j.layers.len(),
                            fan,
                            ..Default::default()
                        };
                        j.exchange(s, next)?;
                        tool = next;
                    }
                }
                DirectOp::WaitHeat(k) => {
                    if let Some(first) = pending.take() {
                        motion::plan(&mut j.steps[first..], &mut j.total);
                    }
                    let idx = k as usize;
                    let target = prog.hot[idx].clamp(0., 350.);
                    let from = j.temp(idx, j.total)[0];
                    j.heat[idx].push((j.total, from, target));
                    if target > from {
                        j.push(
                            Step {
                                a: pos,
                                b: pos,
                                tool,
                                line: ln,
                                layer: j.layers.len(),
                                fan,
                                mode: "喷嘴调温",
                                ..Default::default()
                            },
                            ((target.max(25.) - from).abs() / Self::rate(idx, true)) as f64,
                        );
                    }
                }
            }
        }
        if let Some(first) = pending {
            motion::plan(&mut j.steps[first..], &mut j.total);
        }
        if j.layers.is_empty() {
            return Err("没有发现有效挤出轨迹，请检查 E 值和坐标模式".into());
        }
        let mut heat_idx = [0usize; 9];
        for i in 0..j.steps.len() {
            let (consumed, t_id, start, line) = {
                let s = &j.steps[i];
                (s.consumed, s.tool, s.start, s.line)
            };
            if consumed > 0. && j.temp_cursor(t_id, start, &mut heat_idx[t_id]) < 160. {
                j.block(line, "低温挤出，请检查预热指令");
            }
        }
        j.code = CodeLines::from_direct(prog);
        Ok(j)
    }
    pub fn at(&self, t: f64) -> (usize, f32, Vec3, f32) {
        let i = self
            .steps
            .partition_point(|s| s.end <= t)
            .min(self.steps.len() - 1);
        let s = self.steps[i];
        let dt = (s.end - s.start) as f32;
        let u = ((t - s.start) as f32).clamp(0., dt);
        let mut f = u / dt;
        let mut v = s.speed;
        if s.length > 0. {
            (f, v) = motion::sample(s, u, dt);
        }
        if s.lift != [0., 0.]
            || s.mode == PHASES[0]
            || s.mode == PHASES[8]
            || self.tail.is_some_and(|n| i >= n)
        {
            v *= 6. * f * (1. - f);
            f = f * f * (3. - 2. * f);
        }
        if s.mode == PHASES[1] || s.mode == PHASES[7] {
            let (position, velocity) = cycle::approach(s, u / dt, dt);
            return (i, f, position, velocity);
        }
        (i, f, s.a.lerp(s.b, f), v)
    }
    pub fn stats(&self, t: f64) -> Value {
        let (i, f, p, speed) = self.at(t);
        let s = self.steps[i];
        let used = self.used(i, f);
        let temps: Vec<_> = (0..11).map(|k| self.temp(k, t)).collect();
        let lo = s.line.saturating_sub(4);
        let hi = (s.line + 3).min(self.code.len());
        let cycle = self.cycle_info(i, t);
        let finished = self.tail.is_some() && t >= self.total;
        json!({"metric":self.metrics.get(i),"support":s.support,"cycle":cycle,"i":i,"time":t,"tool":s.tool,"layer":s.layer,"line":s.line,"mode":if !finished{s.mode}else if self.blocked || self.incomplete {self.check_status()}else{"预览结束"},"pos":p.to_array(),"speed":speed,"fan":s.fan,"flow":if s.volume>0.{s.volume*speed/s.a.distance(s.b)}else{0.},"used":used,"temp":temps,"lo":lo,"code":self.code.slice(lo..hi),"changes":self.swaps.partition_point(|k|*k+PHASES.len()<=i)})
    }
    pub fn info(&self) -> Value {
        let history: Vec<_> = (0..=160)
            .map(|i| {
                let t = self.total * i as f64 / 160.;
                let tool = self.steps[self.at(t).0].tool;
                [
                    self.temp(tool, t)[0],
                    self.temp(9, t)[0],
                    self.temp(10, t)[0],
                ]
            })
            .collect();
        json!({"surface":self.surface.as_ref().map(|m|{
            let (mut min,mut max,mut prev)=(f32::MAX,0f32,0.);
            for &z in &m.levels{ min=min.min(z-prev);max=max.max(z-prev);prev=z; }
            json!({"triangles":m.vertices.len()/3,"matched":m.matched,"min":min,"max":max})
        }),"quality":self.quality,"survey":self.survey,"programEnd":self.tail.map(|n|self.steps[n].start).unwrap_or(self.total),"coolStart":self.steps.last().unwrap().start,"phaseNames":PHASES,"endNames":END_PHASES,"routes":self.swaps.iter().enumerate().map(|(index,&i)|(self.steps[i].tool,self.steps[i+PHASES.len()-1].tool,self.swap_end(index))).collect::<Vec<_>>(),"total":self.total,"layers":self.layers.len(),"changes":self.swaps.iter().map(|&i|self.steps[i].start).collect::<Vec<_>>(),"lines":self.code.len(),"segments":self.steps.len(),"usage":self.usage,"deposited":self.deposited,"purge":std::array::from_fn::<_,9,_>(|i| self.usage[i]-self.deposited[i]),"preflight":self.check_status(),"blocked":self.blocked||self.incomplete,"coverage":{"complete":!self.incomplete,"samples":self.samples},"peak":self.peak,"warnings":self.warnings,"count":self.warn_count,"span":(self.span[1]-self.span[0]).to_array(),"history":history,"colors":self.colors,"dia":self.dia})
    }
}
