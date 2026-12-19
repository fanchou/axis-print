//! Display-only data for deposited paths. The program, timing and volume are immutable.
//! Matched edges share the exact same ring, including its mitres. Never join across
//! gaps, large displacements, missing material or a change of contour order.
use crate::fdm::{Job, Step};
use glam::Vec2;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
#[derive(Clone, Copy, Debug, Default)]
pub struct Wall {
    pub axis: [f32; 4],
    pub lower_axis: [f32; 4],
    pub lower_xy: [f32; 4],
    pub matched_below: bool,
    pub matched_above: bool,
}
#[inline]
fn normal(s: &Step) -> Vec2 {
    let d = (s.b - s.a).truncate();
    Vec2::new(d.y, -d.x).normalize_or_zero()
}
#[inline]
fn miter(a: Vec2, b: Vec2) -> Vec2 {
    let dot = a.dot(b);
    if dot < -0.75 {
        return a;
    }
    (a + b) / (1. + dot)
}
#[inline]
fn pack(a: Vec2, b: Vec2) -> [f32; 4] {
    [a.x, a.y, b.x, b.y]
}
pub fn build(j: &Job) -> Vec<Wall> {
    let steps = &j.steps;
    let n = steps.len();
    if n < 4096 || j.layers.is_empty() {
        return build_seq(j);
    }
    let center = Vec2::new(165., 160.);
    // Identify contiguous same-layer, same-tool extrusion chains in one fast scan.
    let mut chains: Vec<(usize, usize)> = Vec::with_capacity(n / 16 + 64);
    let mut start = 0;
    while start < n {
        let s = &steps[start];
        if s.volume == 0. {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < n
            && steps[end].volume > 0.
            && steps[end].layer == s.layer
            && steps[end].tool == s.tool
            && steps[end].a.distance_squared(steps[end - 1].b) < 1e-6
        {
            end += 1;
        }
        chains.push((start, end));
        start = end;
    }

    // Pass 1 (parallel): compute `axis` for every step in every chain.
    let mut axes = vec![[0f32; 4]; n];
    let axes_ptr = axes.as_mut_ptr() as usize;
    chains.par_iter().for_each(|&(start, end)| {
        let closed = end - start >= 3 && steps[start].a.distance_squared(steps[end - 1].b) < 1e-6;
        let ptr = axes_ptr as *mut [f32; 4];
        for i in start..end {
            let s = &steps[i];
            let norm = normal(s);
            let left = if i > start {
                i - 1
            } else if closed {
                end - 1
            } else {
                i
            };
            let right = if i + 1 < end {
                i + 1
            } else if closed {
                start
            } else {
                i
            };
            let joint = |other: usize| {
                let t = &steps[other];
                let w = if (t.width - s.width).abs() < 0.1 * s.width {
                    (t.width + s.width) * 0.5
                } else {
                    s.width
                };
                miter(norm, normal(t)) * w * 0.5
            };
            let axis = pack(joint(left), joint(right));
            // SAFETY: chains partition disjoint index ranges of `axes`.
            unsafe {
                *ptr.add(i) = axis;
            }
        }
    });

    // Pass 2 (parallel): match each step against its lower layer using read-only `axes`.
    let mut walls = vec![Wall::default(); n];
    let covered: Vec<AtomicBool> = (0..n).map(|_| AtomicBool::new(false)).collect();
    let walls_ptr = walls.as_mut_ptr() as usize;
    let layers = &j.layers;
    chains.par_iter().for_each(|&(start, end)| {
        let ptr = walls_ptr as *mut Wall;
        for i in start..end {
            let s = &steps[i];
            let axis = axes[i];
            let mut wall = Wall {
                axis,
                lower_axis: axis,
                lower_xy: pack(s.a.truncate() - center, s.b.truncate() - center),
                matched_below: false,
                matched_above: false,
            };
            if j.surface.is_none() && s.layer > 1 && (s.b.z - s.a.z).abs() < 0.001 {
                let current = layers[s.layer - 1];
                let prev_start = layers[s.layer - 2];
                let mut below = prev_start + (i - current);
                if (below >= current
                    || steps[below].tool != s.tool
                    || steps[below].a.distance_squared(s.a) > 1.)
                    && layers.get(s.layer).is_some()
                {
                    let next = layers[s.layer];
                    if next - i <= current - prev_start {
                        below = current - (next - i);
                    }
                }
                if below < current {
                    let prev = &steps[below];
                    let near = (s.width + prev.width) * 0.48;
                    let near2 = near * near;
                    if prev.volume > 0.
                        && prev.layer + 1 == s.layer
                        && (s.a.z - prev.a.z - s.height).abs() < 0.001
                        && (s.b.z - prev.b.z - s.height).abs() < 0.001
                        && s.a.truncate().distance_squared(prev.a.truncate()) < near2
                        && s.b.truncate().distance_squared(prev.b.truncate()) < near2
                        && normal(s).dot(normal(prev)) > 0.85
                    {
                        wall.lower_axis = axes[below];
                        wall.lower_xy =
                            pack(prev.a.truncate() - center, prev.b.truncate() - center);
                        wall.matched_below = true;
                        covered[below].store(true, Ordering::Relaxed);
                    }
                }
            }
            // SAFETY: chains partition disjoint index ranges of `walls`.
            unsafe {
                *ptr.add(i) = wall;
            }
        }
    });
    walls
        .par_iter_mut()
        .zip(covered.par_iter())
        .for_each(|(w, c)| {
            if c.load(Ordering::Relaxed) {
                w.matched_above = true;
            }
        });
    walls
}

fn build_seq(j: &Job) -> Vec<Wall> {
    let steps = &j.steps;
    let mut walls = vec![Wall::default(); steps.len()];
    let mut start = 0;
    while start < steps.len() {
        let s = steps[start];
        if s.volume == 0. {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < steps.len()
            && steps[end].volume > 0.
            && steps[end].layer == s.layer
            && steps[end].tool == s.tool
            && steps[end].a.distance(steps[end - 1].b) < 0.001
        {
            end += 1;
        }
        let closed = end - start >= 3 && s.a.distance(steps[end - 1].b) < 0.001;
        for i in start..end {
            let s = steps[i];
            let n = normal(&s);
            let left = if i > start {
                i - 1
            } else if closed {
                end - 1
            } else {
                i
            };
            let right = if i + 1 < end {
                i + 1
            } else if closed {
                start
            } else {
                i
            };
            let joint = |other: usize| {
                let t = steps[other];
                let w = if (t.width - s.width).abs() < 0.1 * s.width {
                    (t.width + s.width) * 0.5
                } else {
                    s.width
                };
                miter(n, normal(&t)) * w * 0.5
            };
            let axis = pack(joint(left), joint(right));
            let center = Vec2::new(165., 160.);
            let mut wall = Wall {
                axis,
                lower_axis: axis,
                lower_xy: pack(s.a.truncate() - center, s.b.truncate() - center),
                matched_below: false,
                matched_above: false,
            };
            if j.surface.is_none() && s.layer > 1 && (s.b.z - s.a.z).abs() < 0.001 {
                let current = j.layers[s.layer - 1];
                let prev_start = j.layers[s.layer - 2];
                let mut below = prev_start + (i - current);
                if (below >= current
                    || steps[below].tool != s.tool
                    || steps[below].a.distance(s.a) > 1.)
                    && j.layers.get(s.layer).is_some()
                {
                    let next = j.layers[s.layer];
                    if next - i <= current - prev_start {
                        below = current - (next - i);
                    }
                }
                let prev = steps[below];
                let near = (s.width + prev.width) * 0.48;
                if below < current
                    && prev.volume > 0.
                    && prev.layer + 1 == s.layer
                    && (s.a.z - prev.a.z - s.height).abs() < 0.001
                    && (s.b.z - prev.b.z - s.height).abs() < 0.001
                    && s.a.truncate().distance(prev.a.truncate()) < near
                    && s.b.truncate().distance(prev.b.truncate()) < near
                    && n.dot(normal(&prev)) > 0.85
                {
                    wall.lower_axis = walls[below].axis;
                    wall.lower_xy = pack(prev.a.truncate() - center, prev.b.truncate() - center);
                    wall.matched_below = true;
                    walls[below].matched_above = true;
                }
            }
            walls[i] = wall;
        }
        start = end;
    }
    walls
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::Profile;
    #[test]
    fn rings_match_but_separate_paths_do_not_bridge() {
        let j=Job::parse("G0 X10 Y10 Z0.2\nG1 X20 E0.4\nG1 Y20 E0.8\nG0 X10.1 Y10 Z0.4\nG1 X20.1 E1.2\nG1 Y20 E1.6\nG0 X25 Y30 Z0.6\nG1 X35 E2",&Profile::default()).unwrap();
        let w = build(&j);
        assert_eq!(w[1].axis[2..], w[2].axis[..2]);
        assert_eq!(w[4].lower_axis, w[1].axis);
        assert_eq!(w[4].lower_xy, w[1].lower_xy);
        assert_eq!(w[7].lower_xy, [-140., -130., -130., -130.]);
    }
}
