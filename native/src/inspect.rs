//! Centreline height-field screening. Each cell retains its two highest distinct layers,
//! so that the current wall cannot count as its own substrate.
use crate::fdm::{Job, Step, PHASES};
use rayon::prelude::*;
const STRIDE: usize = 667;
const ROWS: usize = 647;
const COARSE_W: usize = (STRIDE + 15) / 16;
const COARSE_H: usize = (ROWS + 15) / 16;

#[inline]
fn bounds_1d(lo_val: f32, hi_val: f32, r: f32, max_idx: usize) -> (usize, usize) {
    (
        3 + (2. * (lo_val - r).max(0.)).floor() as usize,
        (3 + (2. * (hi_val + r)).ceil() as usize).min(max_idx),
    )
}

#[inline]
fn coarse_any_above(
    coarse: &[f32],
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    rx: f32,
    ry: f32,
    limit: f32,
) -> bool {
    if max_x + rx < 0. || min_x - rx > 330. || max_y + ry < 0. || min_y - ry > 320. {
        return false;
    }
    let (left, right) = bounds_1d(min_x, max_x, rx, 663);
    let (lo, hi) = bounds_1d(min_y, max_y, ry, 643);
    if left > right || lo > hi {
        return false;
    }
    let cx0 = left >> 4;
    let cx1 = right >> 4;
    let cy0 = lo >> 4;
    let cy1 = hi >> 4;
    for cy in cy0..=cy1 {
        let base = cy * COARSE_W;
        for cx in cx0..=cx1 {
            if coarse[base + cx] > limit {
                return true;
            }
        }
    }
    false
}

/// Dilate a compact 2D bitset by a 5x5 structuring element (radius 2 in X and Y).
/// Each bit in the output is 1 iff any bit in [x-2..=x+2, y-2..=y+2] was 1.
fn dilate_5x5(src: &[u64], bh: usize, wpr: usize) -> Vec<u64> {
    let mut horiz = vec![0u64; bh * wpr];
    for y in 0..bh {
        let off = y * wpr;
        for w in 0..wpr {
            let cur = src[off + w];
            let mut v = cur | (cur << 1) | (cur << 2) | (cur >> 1) | (cur >> 2);
            if w > 0 {
                let prev = src[off + w - 1];
                v |= (prev >> 63) | (prev >> 62);
            }
            if w + 1 < wpr {
                let next = src[off + w + 1];
                v |= (next << 63) | (next << 62);
            }
            horiz[off + w] = v;
        }
    }
    let mut dst = vec![0u64; bh * wpr];
    for y in 0..bh {
        let r0 = y.saturating_sub(2);
        let r1 = (y + 2).min(bh - 1);
        let out_off = y * wpr;
        for ry in r0..=r1 {
            let in_off = ry * wpr;
            for w in 0..wpr {
                dst[out_off + w] |= horiz[in_off + w];
            }
        }
    }
    dst
}

#[inline]
fn relevant_step(step: &Step, in_exchange: bool, is_tail: bool) -> bool {
    matches!(step.mode, "挤出" | "空移" | "回抽" | "归零") || in_exchange || is_tail
}

#[inline]
fn step_samples(step: &Step) -> usize {
    let via = crate::fdm::waypoint(*step);
    let mut from = step.a;
    let mut total = 0usize;
    for to in via.into_iter().chain(std::iter::once(step.b)) {
        let d = (to - from).truncate().length();
        let n = (d / 0.4).ceil().max(1.) as usize;
        total += n + 1;
        from = to;
    }
    total
}

/// Fast mathematically-exact parallel audit for monotonic planar layer-by-layer jobs.
/// Returns `true` if handled, `false` to fall back to the general sequential audit.
fn try_parallel_planar_audit(job: &mut Job) -> bool {
    let n_layers = job.layers.len();
    let n_steps = job.steps.len();
    if n_layers < 4 || n_steps < 1024 {
        return false;
    }
    // Verify bounding box is valid and finite.
    let min_x = job.span[0].x;
    let max_x = job.span[1].x;
    let min_y = job.span[0].y;
    let max_y = job.span[1].y;
    if !min_x.is_finite()
        || !max_x.is_finite()
        || !min_y.is_finite()
        || !max_y.is_finite()
        || max_x < min_x
        || max_y < min_y
    {
        return false;
    }

    // Build per-layer step ranges and verify strict monotonicity, planarity,
    // no low non-draw moves, gap reset at layer boundaries, and total samples <= 30M.
    let mut layer_z = vec![0f32; n_layers];
    let mut layer_h = vec![0f32; n_layers];
    let mut layer_ranges = Vec::with_capacity(n_layers);
    for l in 0..n_layers {
        let start = job.layers[l];
        let end = if l + 1 < n_layers {
            job.layers[l + 1]
        } else {
            n_steps
        };
        if start >= end {
            return false;
        }
        // Gap must be 0 at the start of each layer (preceded by non-draw or start of program).
        if start > 0 && job.steps[start - 1].volume > 0. {
            return false;
        }
        let s0 = &job.steps[start];
        if s0.volume <= 0. || s0.a.z != s0.b.z {
            return false;
        }
        layer_z[l] = s0.a.z;
        layer_h[l] = s0.height;
        if l > 0 {
            let dz = layer_z[l] - layer_z[l - 1];
            if dz < 0.03 {
                return false;
            }
            let base = layer_z[l] - layer_h[l];
            // Ensure layer l-1 is valid substrate and layer l-2 is strictly below base - 0.025.
            if layer_z[l - 1] < base - 0.025 || layer_z[l - 1] >= layer_z[l] - 0.01 {
                return false;
            }
            if l >= 2 && layer_z[l - 2] >= base - 0.025 {
                return false;
            }
        }
        layer_ranges.push((start, end));
    }

    let steps = &job.steps;
    let swaps = &job.swaps;
    let tail = job.tail;

    // Count pre-layer-0 samples.
    let mut pre_samples = 0usize;
    let mut sw = 0usize;
    for i in 0..job.layers[0] {
        while sw < swaps.len() && swaps[sw] + PHASES.len() <= i {
            sw += 1;
        }
        let in_ex = sw < swaps.len() && i >= swaps[sw];
        let is_t = tail.is_some_and(|t| i >= t);
        if relevant_step(&steps[i], in_ex, is_t) {
            pre_samples += step_samples(&steps[i]);
        }
    }

    // Parallel verification & sample counting per layer.
    let checks: Vec<Option<(usize, bool)>> = (0..n_layers)
        .into_par_iter()
        .map(|l| {
            let (start, end) = layer_ranges[l];
            let lz = layer_z[l];
            let lh = layer_h[l];
            let mut samples = 0usize;
            let mut has_sup = false;
            let mut sw = swaps.partition_point(|&k| k + PHASES.len() <= start);
            for i in start..end {
                while sw < swaps.len() && swaps[sw] + PHASES.len() <= i {
                    sw += 1;
                }
                let in_ex = sw < swaps.len() && i >= swaps[sw];
                let is_t = tail.is_some_and(|t| i >= t);
                let s = &steps[i];
                if !relevant_step(s, in_ex, is_t) {
                    continue;
                }
                samples += step_samples(s);
                if s.volume > 0. {
                    if s.a.z != lz || s.b.z != lz || s.height != lh {
                        return None;
                    }
                    if s.support {
                        has_sup = true;
                    }
                } else {
                    // For non-draw moves: high is lz throughout this layer.
                    // If any point could dip below high - 0.05, fall back to sequential overlap audit.
                    if lz > s.a.z.min(s.b.z) + 0.05 {
                        return None;
                    }
                }
            }
            Some((samples, has_sup))
        })
        .collect();

    let mut total_samples = pre_samples;
    let mut any_support = false;
    let mut layer_has_support = vec![false; n_layers];
    for (l, c) in checks.into_iter().enumerate() {
        let Some((sc, sup)) = c else {
            return false;
        };
        total_samples += sc;
        if total_samples > 30_000_000 {
            return false;
        }
        layer_has_support[l] = sup;
        any_support |= sup;
    }

    // Tight XY grid bounds (clamped to printable cell range 3..=663, 3..=643) with 2-cell border.
    let gx0 = (3 + (2. * min_x.max(0.)).round() as usize).saturating_sub(2);
    let gx1 = ((3 + (2. * max_x.min(330.)).round() as usize) + 2).min(STRIDE - 1);
    let gy0 = (3 + (2. * min_y.max(0.)).round() as usize).saturating_sub(2);
    let gy1 = ((3 + (2. * max_y.min(320.)).round() as usize) + 2).min(ROWS - 1);
    let bw = gx1 - gx0 + 1;
    let bh = gy1 - gy0 + 1;
    let wpr = (bw + 63) / 64;
    let map_words = bh * wpr;

    // Pass 1: Parallel per-layer rasterization + 5x5 dilation!
    // We only need dilated bitmaps for layers 0..n_layers-1 (to support layers 1..n_layers).
    let layer_dilated: Vec<(Vec<u64>, Option<Vec<u64>>)> = (0..n_layers)
        .into_par_iter()
        .map(|l| {
            if l + 1 == n_layers && !layer_has_support[l] {
                return (Vec::new(), None);
            }
            let (start, end) = layer_ranges[l];
            let mut bits = vec![0u64; map_words];
            let mut sup_bits = if any_support && layer_has_support[l] {
                Some(vec![0u64; map_words])
            } else {
                None
            };
            for s in &steps[start..end] {
                if s.volume <= 0. {
                    continue;
                }
                let d = (s.b - s.a).truncate().length();
                let n = (d / 0.4).ceil().max(1.) as usize;
                let inv_n = 1. / n as f32;
                let dx = (s.b.x - s.a.x) * inv_n;
                let dy = (s.b.y - s.a.y) * inv_n;
                let mut px = s.a.x;
                let mut py = s.a.y;
                for j in 0..=n {
                    if j == n {
                        px = s.b.x;
                        py = s.b.y;
                    }
                    if (0.0..=330.).contains(&px) && (0.0..=320.).contains(&py) {
                        let ix = 3 + (2. * px).round() as usize;
                        let iy = 3 + (2. * py).round() as usize;
                        if ix >= gx0 && ix <= gx1 && iy >= gy0 && iy <= gy1 {
                            let lx = ix - gx0;
                            let ly = iy - gy0;
                            let idx = ly * wpr + (lx >> 6);
                            let mask = 1u64 << (lx & 63);
                            bits[idx] |= mask;
                            if s.support {
                                if let Some(sb) = sup_bits.as_mut() {
                                    sb[idx] |= mask;
                                }
                            }
                        }
                    }
                    px += dx;
                    py += dy;
                }
            }
            let d_main = if l + 1 < n_layers {
                dilate_5x5(&bits, bh, wpr)
            } else {
                Vec::new()
            };
            let d_sup = sup_bits.map(|sb| dilate_5x5(&sb, bh, wpr));
            (d_main, d_sup)
        })
        .collect();

    // Pass 2: Parallel per-layer overhang & exchange berth screening!
    let layer_risks: Vec<Vec<(usize, bool, bool)>> = (0..n_layers)
        .into_par_iter()
        .map(|l| {
            let (start, end) = layer_ranges[l];
            let mut risks = Vec::new();
            let base = layer_z[l] - layer_h[l];
            let check_overhang = l > 0 && base > 0.025;
            let prev_dilated = if check_overhang {
                Some(&layer_dilated[l - 1].0)
            } else {
                None
            };
            // Gather dilated support bitmaps for any earlier layer k < l whose Z qualifies
            // as breakaway substrate for layer l.
            let mut sup_layers: smallvec::SmallVec<[&[u64]; 4]> = smallvec::SmallVec::new();
            if check_overhang && any_support {
                let slo = base - layer_h[l.saturating_sub(1)] - 0.025;
                let shi = layer_z[l] - 0.01;
                let mut k = l;
                while k > 0 {
                    k -= 1;
                    if layer_z[k] < slo {
                        break;
                    }
                    if layer_z[k] < shi {
                        if let Some(ds) = layer_dilated[k].1.as_deref() {
                            sup_layers.push(ds);
                        }
                    }
                }
            }
            let mut gap = 0.0f32;
            let mut sw = swaps.partition_point(|&k| k + PHASES.len() <= start);
            for i in start..end {
                while sw < swaps.len() && swaps[sw] + PHASES.len() <= i {
                    sw += 1;
                }
                let exchange = if sw < swaps.len() && i >= swaps[sw] {
                    let first = swaps[sw];
                    Some((
                        i - first,
                        steps[first].tool,
                        steps[first + PHASES.len() - 1].tool,
                    ))
                } else {
                    None
                };
                let is_t = tail.is_some_and(|t| i >= t);
                let step = &steps[i];
                if !relevant_step(step, exchange.is_some(), is_t) {
                    gap = 0.;
                    continue;
                }
                if step.volume <= 0. {
                    gap = 0.;
                    if let Some((phase, c_from, c_to)) = exchange {
                        let mut hit = false;
                        let via = crate::fdm::waypoint(*step);
                        let mut from = step.a;
                        let skip = if phase < 5 { c_from } else { c_to };
                        for to in via.into_iter().chain(std::iter::once(step.b)) {
                            let d = (to - from).truncate().length();
                            let n = (d / 0.4).ceil().max(1.) as usize;
                            let inv_n = 1. / n as f32;
                            for j in 0..=n {
                                let p = from.lerp(to, j as f32 * inv_n);
                                let machine = p - glam::vec3(165., 160., p.z);
                                if machine.y < -161. {
                                    for k in 0..9 {
                                        if k == skip {
                                            continue;
                                        }
                                        let delta = machine - crate::fdm::seat(k);
                                        hit |= delta.x.abs() < 33. && delta.y.abs() < 36.;
                                    }
                                }
                            }
                            from = to;
                        }
                        if hit {
                            risks.push((i, true, false));
                        }
                    }
                    continue;
                }
                if !check_overhang {
                    continue;
                }
                let prev = prev_dilated.unwrap();
                let d = (step.b - step.a).truncate().length();
                let n = (d / 0.4).ceil().max(1.) as usize;
                let inv_n = 1. / n as f32;
                let step_d = d * inv_n;
                let dx = (step.b.x - step.a.x) * inv_n;
                let dy = (step.b.y - step.a.y) * inv_n;
                let mut px = step.a.x;
                let mut py = step.a.y;
                let mut span = false;
                for j in 0..=n {
                    if j == n {
                        px = step.b.x;
                        py = step.b.y;
                    }
                    if (0.0..=330.).contains(&px) && (0.0..=320.).contains(&py) {
                        let ix = 3 + (2. * px).round() as usize;
                        let iy = 3 + (2. * py).round() as usize;
                        let mut supported = false;
                        if ix >= gx0 && ix <= gx1 && iy >= gy0 && iy <= gy1 {
                            let lx = ix - gx0;
                            let ly = iy - gy0;
                            let idx = ly * wpr + (lx >> 6);
                            let bit = 1u64 << (lx & 63);
                            supported = (prev[idx] & bit) != 0;
                            if !supported && !step.support && !sup_layers.is_empty() {
                                supported = sup_layers.iter().any(|ds| (ds[idx] & bit) != 0);
                            }
                        }
                        if supported {
                            gap = 0.;
                        } else if j > 0 {
                            gap += step_d;
                            span |= gap > 8.;
                        }
                    }
                    px += dx;
                    py += dy;
                }
                if span {
                    risks.push((i, false, true));
                }
            }
            risks
        })
        .collect();

    // Also check any exchanges that occurred before layer 0.
    let mut sw = 0usize;
    for i in 0..job.layers[0] {
        while sw < job.swaps.len() && job.swaps[sw] + PHASES.len() <= i {
            sw += 1;
        }
        if sw < job.swaps.len() && i >= job.swaps[sw] {
            let first = job.swaps[sw];
            let phase = i - first;
            let skip = if phase < 5 {
                job.steps[first].tool
            } else {
                job.steps[first + PHASES.len() - 1].tool
            };
            let step = job.steps[i];
            let mut hit = false;
            let via = crate::fdm::waypoint(step);
            let mut from = step.a;
            for to in via.into_iter().chain(std::iter::once(step.b)) {
                let d = (to - from).truncate().length();
                let n = (d / 0.4).ceil().max(1.) as usize;
                let inv_n = 1. / n as f32;
                for j in 0..=n {
                    let p = from.lerp(to, j as f32 * inv_n);
                    let machine = p - glam::vec3(165., 160., p.z);
                    if machine.y < -161. {
                        for k in 0..9 {
                            if k == skip {
                                continue;
                            }
                            let delta = machine - crate::fdm::seat(k);
                            hit |= delta.x.abs() < 33. && delta.y.abs() < 36.;
                        }
                    }
                }
                from = to;
            }
            if hit {
                job.steps[i].risk = true;
                job.block(step.line, "运动包络可能干涉已沉积材料或相邻泊位");
            }
        }
    }

    for risks in layer_risks {
        for (i, hit, span) in risks {
            job.steps[i].risk = true;
            let line = job.steps[i].line;
            if hit {
                job.block(line, "运动包络可能干涉已沉积材料或相邻泊位");
            }
            if span {
                job.warn(line, "连续悬空超过 8 mm，检查桥接或支撑");
            }
        }
    }
    job.samples = total_samples;
    true
}

pub fn audit(job: &mut Job) {
    crate::calibration::apply(job);
    if try_parallel_planar_audit(job) {
        return;
    }
    let mut map = vec![[0f32; 2]; STRIDE * ROWS];
    let mut coarse = vec![0f32; COARSE_W * COARSE_H];
    let mut substrate = vec![0f32; STRIDE * ROWS];
    let mut any_support = false;
    let mut gap = 0.;
    let mut count = 0usize;
    let mut high = 0.0_f32;
    let mut swap_idx = 0usize;
    let n_swaps = job.swaps.len();
    let tail = job.tail;

    'steps: for i in 0..job.steps.len() {
        let step = job.steps[i];
        while swap_idx < n_swaps && job.swaps[swap_idx] + PHASES.len() <= i {
            swap_idx += 1;
        }
        let exchange = if swap_idx < n_swaps {
            let first = job.swaps[swap_idx];
            if i >= first {
                let phase = i - first;
                Some((
                    phase,
                    job.steps[first].tool,
                    job.steps[first + PHASES.len() - 1].tool,
                ))
            } else {
                None
            }
        } else {
            None
        };
        let finish = tail.is_some_and(|first| i >= first);
        if !matches!(step.mode, "挤出" | "空移" | "回抽" | "归零") && exchange.is_none() && !finish
        {
            gap = 0.;
            continue;
        }
        let draw = step.volume > 0.;
        if !draw {
            gap = 0.
        }
        let mut hit = false;
        let mut span = false;
        let via = crate::fdm::waypoint(step);
        let mut from = step.a;
        for to in via.into_iter().chain(std::iter::once(step.b)) {
            let d = (to - from).truncate().length();
            let n = (d / 0.4).ceil().max(1.) as usize;
            count += n + 1;
            if count > 30_000_000 {
                job.incomplete = true;
                job.warn(step.line, "几何采样量超过上限，后续未检查");
                break 'steps;
            }
            if !draw {
                let min_z = from.z.min(to.z);
                let bare = exchange.is_some_and(|(phase, _, _)| (3..=5).contains(&phase));
                let min_x = from.x.min(to.x);
                let max_x = from.x.max(to.x);
                let min_y = from.y.min(to.y);
                let max_y = from.y.max(to.y);
                let need_tip = !bare
                    && high > min_z + 0.05
                    && coarse_any_above(
                        &coarse,
                        min_x,
                        max_x,
                        min_y,
                        max_y,
                        0.6,
                        0.6,
                        min_z + 0.05,
                    );
                let need_heater = !bare
                    && high > min_z + 5.
                    && coarse_any_above(&coarse, min_x, max_x, min_y, max_y, 6., 7., min_z + 5.);
                let need_carriage = high > min_z + 18.
                    && coarse_any_above(
                        &coarse,
                        min_x,
                        max_x,
                        min_y + 28.,
                        max_y + 28.,
                        23.,
                        18.,
                        min_z + 18.,
                    );
                if exchange.is_none() && !need_tip && !need_heater && !need_carriage {
                    from = to;
                    continue;
                }
                let inv_n = 1. / n as f32;
                for j in 0..=n {
                    let p = from.lerp(to, j as f32 * inv_n);
                    if let Some((phase, c_from, c_to)) = exchange {
                        let machine = p - glam::vec3(165., 160., p.z);
                        if machine.y < -161. {
                            let skip = if phase < 5 { c_from } else { c_to };
                            for k in 0..9 {
                                if k == skip {
                                    continue;
                                }
                                let delta = machine - crate::fdm::seat(k);
                                hit |= delta.x.abs() < 33. && delta.y.abs() < 36.;
                            }
                        }
                    }
                    if !hit {
                        if need_tip && high > p.z + 0.05 {
                            hit |= overlap(&map, &coarse, p, 0.6, 0.6, p.z + 0.05);
                        }
                        if !hit && need_heater && high > p.z + 5. {
                            hit |= overlap(&map, &coarse, p, 6., 7., p.z + 5.);
                        }
                        if !hit && need_carriage && high > p.z + 18. {
                            hit |= overlap(
                                &map,
                                &coarse,
                                p + glam::Vec3::Y * 28.,
                                23.,
                                18.,
                                p.z + 18.,
                            );
                        }
                    }
                }
                from = to;
                continue;
            }

            let inv_n = 1. / n as f32;
            let step_d = d * inv_n;
            let planar = from.z == to.z;
            let mut prev_id = usize::MAX;
            let mut prev_mutated = true;
            let mut prev_support = false;
            for j in 0..=n {
                let p = from.lerp(to, j as f32 * inv_n);
                if !(0.0..=330.).contains(&p.x) || !(0.0..=320.).contains(&p.y) {
                    prev_id = usize::MAX;
                    continue;
                }
                let ix = 3 + (2. * p.x).round() as usize;
                let iy = 3 + (2. * p.y).round() as usize;
                let id = ix + iy * STRIDE;
                let base = p.z - step.height;
                if base > 0.025 {
                    let support = if planar && id == prev_id && !prev_mutated {
                        prev_support
                    } else {
                        let lo_h = base - 0.025;
                        let hi_h = p.z - 0.01;
                        let c = map[id];
                        let mut sup =
                            (c[0] >= lo_h && c[0] < hi_h) || (c[1] >= lo_h && c[1] < hi_h);
                        if !sup {
                            'search: for row in iy - 2..=iy + 2 {
                                let slice = &map[row * STRIDE + ix - 2..=row * STRIDE + ix + 2];
                                for cell in slice {
                                    if (cell[0] >= lo_h && cell[0] < hi_h)
                                        || (cell[1] >= lo_h && cell[1] < hi_h)
                                    {
                                        sup = true;
                                        break 'search;
                                    }
                                }
                            }
                        }
                        if !sup && !step.support && any_support {
                            let gap_height = if step.layer > 1 {
                                job.steps[job.layers[step.layer - 2]].height
                            } else {
                                step.height
                            };
                            let slo = base - gap_height - 0.025;
                            let sc = substrate[id];
                            if sc > 0. && sc >= slo && sc < hi_h {
                                sup = true;
                            } else {
                                'ssearch: for row in iy - 2..=iy + 2 {
                                    for &sh in
                                        &substrate[row * STRIDE + ix - 2..=row * STRIDE + ix + 2]
                                    {
                                        if sh > 0. && sh >= slo && sh < hi_h {
                                            sup = true;
                                            break 'ssearch;
                                        }
                                    }
                                }
                            }
                        }
                        sup
                    };
                    prev_support = support;
                    if support {
                        gap = 0.
                    } else if j > 0 {
                        gap += step_d;
                        span |= gap > 8.
                    }
                }
                let mut mutated = false;
                if step.support {
                    any_support = true;
                    if substrate[id] != p.z {
                        substrate[id] = p.z;
                        mutated = true;
                    }
                }
                if p.z > high {
                    high = p.z;
                }
                let cell = &mut map[id];
                if p.z > cell[0] + 0.001 {
                    *cell = [p.z, cell[0]];
                    mutated = true;
                    let ci = (ix >> 4) + (iy >> 4) * COARSE_W;
                    if p.z > coarse[ci] {
                        coarse[ci] = p.z;
                    }
                }
                prev_id = id;
                prev_mutated = mutated;
            }
            from = to;
        }
        if hit || span {
            job.steps[i].risk = true;
            if hit {
                job.block(step.line, "运动包络可能干涉已沉积材料或相邻泊位")
            }
            if span {
                job.warn(step.line, "连续悬空超过 8 mm，检查桥接或支撑")
            }
        }
    }
    job.samples = count.min(30_000_000);
}

#[inline]
fn overlap(map: &[[f32; 2]], coarse: &[f32], p: glam::Vec3, rx: f32, ry: f32, limit: f32) -> bool {
    if p.x + rx < 0. || p.x - rx > 330. || p.y + ry < 0. || p.y - ry > 320. {
        return false;
    }
    let (left, right) = bounds_1d(p.x, p.x, rx, 663);
    let (lo, hi) = bounds_1d(p.y, p.y, ry, 643);
    if left > right || lo > hi {
        return false;
    }
    let cx0 = left >> 4;
    let cx1 = right >> 4;
    let cy0 = lo >> 4;
    let cy1 = hi >> 4;
    for cy in cy0..=cy1 {
        let cbase = cy * COARSE_W;
        let r0 = (cy << 4).max(lo);
        let r1 = ((cy << 4) + 15).min(hi);
        for cx in cx0..=cx1 {
            if coarse[cbase + cx] <= limit {
                continue;
            }
            let c0 = (cx << 4).max(left);
            let c1 = ((cx << 4) + 15).min(right);
            for row in r0..=r1 {
                let off = row * STRIDE;
                for cell in &map[off + c0..=off + c1] {
                    if cell[0] > limit {
                        return true;
                    }
                }
            }
        }
    }
    false
}
