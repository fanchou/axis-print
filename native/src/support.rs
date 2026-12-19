//! Bed-only supports. Each grid cell records its first solid slice, never
//! project through the model or into cavities behind a lower solid surface.
use glam::{vec2, Vec2};
use rayon::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};
type Segment = (Vec2, Vec2);
#[allow(dead_code)]
pub fn plan(slices: &[Vec<Segment>], nozzle: f32) -> Result<Vec<Vec<Segment>>, String> {
    plan_mode(slices, nozzle, false)
}

pub fn plan_mode(
    slices: &[Vec<Segment>],
    nozzle: f32,
    everywhere: bool,
) -> Result<Vec<Vec<Segment>>, String> {
    if everywhere {
        return plan_everywhere(slices, nozzle);
    }
    let step = (nozzle * 1.4).clamp(0.46, 1.);
    let w = (330. / step).ceil() as usize;
    let h = (320. / step).ceil() as usize;
    let work_edges = AtomicUsize::new(0);
    let work_total = AtomicUsize::new(0);
    let n_slices = slices.len();
    let num_chunks = rayon::current_num_threads()
        .clamp(1, 16)
        .min(n_slices.max(1));
    let chunk_size = n_slices.div_ceil(num_chunks);
    let partials: Vec<Result<Vec<u32>, String>> = (0..num_chunks)
        .into_par_iter()
        .map(|ci| {
            let lo = ci * chunk_size;
            let hi = (lo + chunk_size).min(n_slices);
            if lo >= hi {
                return Ok(Vec::new());
            }
            let mut floor = vec![u32::MAX; w * h];
            let mut rows = vec![Vec::new(); h];
            let mut active = Vec::new();
            for (k, edges) in slices[lo..hi].iter().enumerate() {
                let layer_k = (lo + k) as u32;
                let mut local_edges = 0usize;
                for &(a, b) in edges {
                    let first = (a.y.min(b.y) / step) as usize;
                    let last = ((a.y.max(b.y) / step) as usize).min(h - 1);
                    for y in first..=last {
                        let py = (y as f32 + 0.5) * step;
                        if (a.y > py) != (b.y > py) {
                            if rows[y].is_empty() {
                                active.push(y);
                            }
                            rows[y].push(a.x + (b.x - a.x) * (py - a.y) / (b.y - a.y));
                            local_edges += 1;
                        }
                    }
                }
                if local_edges > 0
                    && work_edges.fetch_add(local_edges, Ordering::Relaxed) + local_edges
                        > 32_000_000
                {
                    return Err("支撑截面过于复杂".into());
                }
                let mut local_work = local_edges;
                for y in active.drain(..) {
                    let row = &mut rows[y];
                    row.sort_by(f32::total_cmp);
                    if row.len() % 2 != 0 {
                        // A scanline landed on a pinch/tangent vertex; nudge by 0.1 um.
                        row.clear();
                        let py = (y as f32 + 0.5) * step + 1e-4;
                        for &(a, b) in edges {
                            if (a.y > py) != (b.y > py) {
                                row.push(a.x + (b.x - a.x) * (py - a.y) / (b.y - a.y));
                            }
                        }
                        row.sort_by(f32::total_cmp);
                        if row.len() % 2 != 0 {
                            return Err(format!("第 {} 层支撑扫描不闭合", layer_k + 1));
                        }
                    }
                    let row_off = y * w;
                    for span in row.chunks_exact(2) {
                        let left = ((span[0] / step - 0.5).ceil() as usize).min(w);
                        let right = ((span[1] / step - 0.5).ceil() as usize).min(w);
                        if left < right {
                            local_work += right - left;
                            for v in &mut floor[row_off + left..row_off + right] {
                                *v = (*v).min(layer_k);
                            }
                        }
                    }
                    row.clear();
                }
                if local_work > 0
                    && work_total.fetch_add(local_work, Ordering::Relaxed) + local_work
                        > 150_000_000
                {
                    return Err("支撑采样超过上限，请减小模型或增大层高".into());
                }
            }
            Ok(floor)
        })
        .collect();
    let mut floor = vec![u32::MAX; w * h];
    for part in partials {
        let f = part?;
        if f.is_empty() {
            continue;
        }
        for (dst, &src) in floor.iter_mut().zip(&f) {
            if src < *dst {
                *dst = src;
            }
        }
    }
    let mut paths = vec![vec![]; slices.len()];
    let mut count = 0;
    let stride = (3.6 / step).round().max(2.) as usize;
    let mut projected = 0;
    // Do not build through a lower solid or immediately against its sides.
    let mut usable = vec![0usize; w * h];
    usable
        .par_chunks_mut(w)
        .enumerate()
        .skip(1)
        .take(h.saturating_sub(2))
        .for_each(|(y, out_row)| {
            let r0 = &floor[(y - 1) * w..y * w];
            let r1 = &floor[y * w..(y + 1) * w];
            let r2 = &floor[(y + 1) * w..(y + 2) * w];
            for x in 1..w - 1 {
                let top = r1[x];
                if top >= 2
                    && top != u32::MAX
                    && r0[x - 1] >= top
                    && r0[x] >= top
                    && r0[x + 1] >= top
                    && r1[x - 1] >= top
                    && r1[x + 1] >= top
                    && r2[x - 1] >= top
                    && r2[x] >= top
                    && r2[x + 1] >= top
                {
                    out_row[x] = top as usize;
                }
            }
        });
    // Cross ribs every layer. Dense base and two dense interface layers,
    // with one empty layer under the supported surface.
    for flip in [false, true] {
        let (cols, rows) = if flip { (h, w) } else { (w, h) };
        let at = |x, y| {
            if flip {
                usable[x * w + y]
            } else {
                usable[y * w + x]
            }
        };
        let xy = |x: usize, y: usize| {
            let a = (x as f32 + 0.5) * step;
            let b = (y as f32 + 0.5) * step;
            if flip {
                vec2(b, a)
            } else {
                vec2(a, b)
            }
        };
        for y in 1..rows - 1 {
            let mut x = 1;
            while x < cols - 1 {
                let top = at(x, y);
                if top == 0 {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < cols - 1 && at(x, y) == top {
                    x += 1;
                }
                if x - start < 2 {
                    continue;
                }
                let mid = (start + x - 1) / 2;
                let edge = at(mid, y - 1) != top || at(mid, y + 1) != top;
                let a = xy(start, y);
                let b = xy(x - 1, y);
                projected += top;
                if projected > 8_000_000 {
                    return Err("支撑体积超过预算".into());
                }
                for k in (flip as usize..top - 1).step_by(2) {
                    if k > 0 && k + 3 < top && !edge && y % stride != 0 {
                        continue;
                    }
                    let layer = &mut paths[k];
                    let reverse = layer.last().is_some_and(|&(_, last): &Segment| {
                        last.distance_squared(b) < last.distance_squared(a)
                    });
                    layer.push(if reverse { (b, a) } else { (a, b) });
                    count += 1;
                    if count > 350_000 {
                        return Err("支撑段过多，请增大层高或调整摆放".into());
                    }
                }
            }
        }
    }
    Ok(paths)
}

fn dilate_3x3_bits(src: &[u64], w: usize, h: usize, wpr: usize) -> Vec<u64> {
    let mut horiz = vec![0u64; h * wpr];
    for y in 0..h {
        let off = y * wpr;
        for wi in 0..wpr {
            let cur = src[off + wi];
            let mut v = cur | (cur << 1) | (cur >> 1);
            if wi > 0 {
                v |= src[off + wi - 1] >> 63;
            }
            if wi + 1 < wpr {
                v |= src[off + wi + 1] << 63;
            }
            horiz[off + wi] = v;
        }
        // Mask out padding bits beyond `w`
        let rem = w & 63;
        if rem != 0 {
            horiz[off + wpr - 1] &= (1u64 << rem) - 1;
        }
    }
    let mut dst = vec![0u64; h * wpr];
    for y in 0..h {
        let r0 = y.saturating_sub(1);
        let r1 = (y + 1).min(h - 1);
        let out_off = y * wpr;
        for ry in r0..=r1 {
            let in_off = ry * wpr;
            for wi in 0..wpr {
                dst[out_off + wi] |= horiz[in_off + wi];
            }
        }
    }
    dst
}

/// Global support (bed + on-model surfaces): builds cross-ribbed support columns
/// beneath every overhang, stopping 1 layer below the overhang ceiling and keeping
/// 1-cell XY clearance from all vertical walls.
fn plan_everywhere(slices: &[Vec<Segment>], nozzle: f32) -> Result<Vec<Vec<Segment>>, String> {
    let n_slices = slices.len();
    if n_slices < 3 {
        return Ok(vec![vec![]; n_slices]);
    }
    let step = (nozzle * 1.4).clamp(0.46, 1.);
    let w = (330. / step).ceil() as usize;
    let h = (320. / step).ceil() as usize;
    let wpr = w.div_ceil(64);
    let words = h * wpr;
    let work_edges = AtomicUsize::new(0);

    // Parallel rasterization of per-layer occupancy + 3x3 dilated exclusion masks.
    let layers_occ: Vec<Result<(Vec<u64>, Vec<u64>), String>> = (0..n_slices)
        .into_par_iter()
        .map(|k| {
            let edges = &slices[k];
            let mut occ = vec![0u64; words];
            if edges.is_empty() {
                return Ok((occ, vec![0u64; words]));
            }
            let mut rows = vec![Vec::new(); h];
            let mut active = Vec::new();
            let mut local_edges = 0usize;
            for &(a, b) in edges {
                let first = (a.y.min(b.y) / step).max(0.) as usize;
                let last = ((a.y.max(b.y) / step).max(0.) as usize).min(h - 1);
                for y in first..=last {
                    let py = (y as f32 + 0.5) * step;
                    if (a.y > py) != (b.y > py) {
                        if rows[y].is_empty() {
                            active.push(y);
                        }
                        rows[y].push(a.x + (b.x - a.x) * (py - a.y) / (b.y - a.y));
                        local_edges += 1;
                    }
                }
            }
            if local_edges > 0
                && work_edges.fetch_add(local_edges, Ordering::Relaxed) + local_edges > 40_000_000
            {
                return Err("支撑截面过于复杂".into());
            }
            for y in active {
                let row = &mut rows[y];
                row.sort_by(f32::total_cmp);
                if row.len() % 2 != 0 {
                    row.clear();
                    let py = (y as f32 + 0.5) * step + 1e-4;
                    for &(a, b) in edges {
                        if (a.y > py) != (b.y > py) {
                            row.push(a.x + (b.x - a.x) * (py - a.y) / (b.y - a.y));
                        }
                    }
                    row.sort_by(f32::total_cmp);
                    if row.len() % 2 != 0 {
                        return Err(format!("第 {} 层支撑扫描不闭合", k + 1));
                    }
                }
                let row_off = y * wpr;
                for span in row.chunks_exact(2) {
                    let left = ((span[0] / step - 0.5).ceil() as usize).min(w);
                    let right = ((span[1] / step - 0.5).ceil() as usize).min(w);
                    for x in left..right {
                        occ[row_off + (x >> 6)] |= 1u64 << (x & 63);
                    }
                }
            }
            let dil = dilate_3x3_bits(&occ, w, h, wpr);
            Ok((occ, dil))
        })
        .collect();

    let mut occ = Vec::with_capacity(n_slices);
    let mut dil = Vec::with_capacity(n_slices);
    for item in layers_occ {
        let (o, d) = item?;
        occ.push(o);
        dil.push(d);
    }

    // Top-down support column propagation:
    // A cell needs support at layer k if (k+2 is solid & k+1 is empty & clear of walls at k+1)
    // OR (k+1 already needs support), and layer k itself is clear of all 3x3 walls.
    let mut sup = vec![vec![0u64; words]; n_slices];
    for k in (0..n_slices.saturating_sub(2)).rev() {
        let (o_top, d_gap, d_cur) = (&occ[k + 2], &dil[k + 1], &dil[k]);
        let (prev_sup, cur_sup) = sup.split_at_mut(k + 1);
        let next_s = &cur_sup[0];
        let dst = &mut prev_sup[k];
        for i in 0..words {
            let seed = o_top[i] & !d_gap[i];
            dst[i] = (seed | next_s[i]) & !d_cur[i];
        }
    }

    // Emit alternating X/Y cross ribs per layer (dense on base & 2 interface layers).
    let stride = (3.6 / step).round().max(2.) as usize;
    let mut paths = vec![vec![]; n_slices];
    let mut count = 0usize;
    for k in 0..n_slices.saturating_sub(2) {
        let flip = k % 2 != 0;
        let sk = &sup[k];
        let o_below = if k > 0 { Some(&occ[k - 1]) } else { None };
        let o_iface1 = &occ[k + 2];
        let o_iface2 = if k + 3 < n_slices {
            Some(&occ[k + 3])
        } else {
            None
        };
        let bit = |bits: &[u64], x: usize, y: usize| -> bool {
            (bits[y * wpr + (x >> 6)] >> (x & 63)) & 1 != 0
        };
        let (cols, rows) = if flip { (h, w) } else { (w, h) };
        let is_sup = |c: usize, r: usize| -> bool {
            let (x, y) = if flip { (r, c) } else { (c, r) };
            bit(sk, x, y)
        };
        let is_dense = |c: usize, r: usize| -> bool {
            if k == 0 || r % stride == 0 {
                return true;
            }
            let (x, y) = if flip { (r, c) } else { (c, r) };
            bit(o_iface1, x, y)
                || o_iface2.is_some_and(|b| bit(b, x, y))
                || o_below.is_some_and(|b| bit(b, x, y))
        };
        let xy = |c: usize, r: usize| -> Vec2 {
            let a = (c as f32 + 0.5) * step;
            let b = (r as f32 + 0.5) * step;
            if flip {
                vec2(b, a)
            } else {
                vec2(a, b)
            }
        };
        let layer = &mut paths[k];
        for r in 1..rows.saturating_sub(1) {
            let mut c = 1;
            while c < cols.saturating_sub(1) {
                if !is_sup(c, r) {
                    c += 1;
                    continue;
                }
                let start = c;
                let mut dense = false;
                while c < cols.saturating_sub(1) && is_sup(c, r) {
                    if is_dense(c, r) {
                        dense = true;
                    }
                    c += 1;
                }
                if c - start < 2 {
                    continue;
                }
                let mid = (start + c - 1) / 2;
                let edge = !is_sup(mid, r - 1) || !is_sup(mid, r + 1);
                if !dense && !edge {
                    continue;
                }
                let a = xy(start, r);
                let b = xy(c - 1, r);
                let reverse = layer.last().is_some_and(|&(_, last): &Segment| {
                    last.distance_squared(b) < last.distance_squared(a)
                });
                layer.push(if reverse { (b, a) } else { (a, b) });
                count += 1;
                if count > 750_000 {
                    return Err("支撑段过多，请增大层高或调整摆放".into());
                }
            }
        }
    }
    Ok(paths)
}
