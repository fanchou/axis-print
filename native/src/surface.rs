//! Mesh preview data kept separate from execution. Each section inherits its
//! normals from the face it cuts, even if the next layer reorders or splits it.
use crate::fdm::Job;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Default)]
pub struct Surface {
    pub vertices: Vec<[f32; 8]>,
    pub bead_radius: f32,
    pub levels: Vec<f32>,
    pub normals: Vec<[Vec3; 2]>,
    pub matched: usize,
}
pub fn levels(points: &[Vec3], low: f32, height: f32, nominal: f32, adaptive: bool) -> Vec<f32> {
    if !adaptive {
        return (1..=(height / nominal).ceil() as usize)
            .map(|i| (i as f32 * nominal).min(height))
            .collect();
    }
    // Quantised slope envelope over height. Skip horizontal caps; only inclined
    // faces can produce stair steps. The event sweep is bounded by face count.
    let ticks = (height * 100. - 0.0001).ceil().max(1.) as usize;
    let mut delta = vec![[0i32; 4]; ticks + 2];
    for tri in points.chunks_exact(3) {
        let vertical = (tri[1] - tri[0])
            .cross(tri[2] - tri[0])
            .normalize_or_zero()
            .z
            .abs();
        if vertical < 0.32 || vertical > 0.99995 {
            continue;
        }
        let rank = if vertical > 0.83 {
            3
        } else if vertical > 0.61 {
            2
        } else {
            1
        };
        let z = tri.iter().map(|p| ((p.z - low) * 100.).round() as usize);
        let a = z.clone().min().unwrap().min(ticks);
        let b = z.max().unwrap().min(ticks);
        if a < b {
            delta[a][rank] += 1;
            delta[b][rank] -= 1;
        }
    }
    let mut active = [0; 4];
    let envelope: Vec<usize> = delta
        .into_iter()
        .map(|d| {
            for k in 1..4 {
                active[k] += d[k];
            }
            (1..4).rev().find(|&k| active[k] > 0).unwrap_or(0)
        })
        .collect();
    let maximum = (nominal * 100. + 0.0001).floor().clamp(6., 50.) as usize;
    let minimum = (maximum / 2).max(6);
    let mut result = vec![];
    let mut z = 0;
    while z < ticks {
        let r = *envelope[z..(z + maximum).min(ticks)].iter().max().unwrap();
        let mut step = maximum - (maximum - minimum) * r / 3;
        let left = ticks - z;
        if left <= step {
            step = left
        } else if left - step < 7 && left > maximum {
            step = left.div_ceil(2).min(maximum);
        } else if left - step < 7 {
            step = left;
        }
        z += step;
        result.push(if z == ticks { height } else { z as f32 * 0.01 });
    }
    result
}
fn point_key(p: Vec3) -> [u32; 3] {
    p.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() })
}
fn xy_key(p: Vec2) -> [i32; 2] {
    (p * 20.).round().as_ivec2().to_array()
}

impl Surface {
    pub fn new(points: &[Vec3], origin: Vec3, levels: Vec<f32>) -> Self {
        let mut head = HashMap::with_capacity(points.len() / 4);
        let mut link = Vec::with_capacity(points.len());
        let mut face = Vec::with_capacity(points.len() / 3);
        let mut weight = Vec::with_capacity(points.len());
        for tri in points.chunks_exact(3) {
            let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
            face.push(n);
            for k in 0..3 {
                let a = tri[(k + 1) % 3] - tri[k];
                let b = tri[(k + 2) % 3] - tri[k];
                weight.push(a.cross(b).length().atan2(a.dot(b)));
                link.push(
                    head.insert(point_key(tri[k]), link.len())
                        .unwrap_or(usize::MAX),
                );
            }
        }
        let vertices = points
            .par_iter()
            .enumerate()
            .map(|(i, &p)| {
                let mut j = head[&point_key(p)];
                let mut sum = Vec3::ZERO;
                let mut shared = Vec3::ZERO;
                // Angle weighting keeps long skinny triangles from biasing normals.
                // Keep creases sharper than 47 degrees and cap pathological vertex fans.
                for _ in 0..64 {
                    if j == usize::MAX {
                        break;
                    }
                    shared += face[j / 3] * weight[j];
                    if face[i / 3].dot(face[j / 3]) > 0.68 {
                        sum += face[j / 3] * weight[j];
                    }
                    j = link[j];
                }
                let n = sum.try_normalize().unwrap_or(face[i / 3]);
                let v = p - origin;
                // Use a single displacement for all copies of a vertex, including
                // creases. Otherwise the bead-radius allowance would open cracks.
                let outward = shared.normalize_or_zero();
                [v.x, v.y, v.z, n.x, n.y, n.z, outward.x, outward.y]
            })
            .collect();
        Self {
            vertices,
            levels,
            ..Default::default()
        }
    }

    pub fn attach(mut self, job: &mut Job) {
        // Associate each model extrusion with its triangle-plane intersection
        // in bed coordinates. Ignore infill, supports and non-deposition moves.
        let mut by_layer = vec![Vec::new(); self.levels.len()];
        for (i, s) in job.steps.iter().enumerate() {
            if s.volume <= 0. || s.support {
                continue;
            }
            let l = self.levels.partition_point(|&z| z < s.b.z - 0.0002);
            if let Some(list) = by_layer.get_mut(l) {
                list.push(i);
            }
        }
        let mid: Vec<_> = self
            .levels
            .iter()
            .enumerate()
            .map(|(i, &z)| (z + if i == 0 { 0. } else { self.levels[i - 1] }) * 0.5)
            .collect();
        let mut faces = vec![Vec::new(); mid.len()];
        for (index, t) in self.vertices.chunks_exact(3).enumerate() {
            let low = t[0][2].min(t[1][2]).min(t[2][2]);
            let high = t[0][2].max(t[1][2]).max(t[2][2]);
            for v in
                &mut faces[mid.partition_point(|&z| z < low)..mid.partition_point(|&z| z < high)]
            {
                v.push(index);
            }
        }
        let origin = Vec2::new(165., 160.) + job.applied[0];
        let matches: Vec<Vec<_>> = faces
            .into_par_iter()
            .enumerate()
            .map(|(l, tris)| {
                let z = mid[l];
                // Endpoint buckets cope with collinear segments merged by the slicer.
                let mut nodes = HashMap::with_capacity(tris.len());
                for i in tris {
                    let tri = &self.vertices[i * 3..i * 3 + 3];
                    let mut ends = [(Vec2::ZERO, Vec3::ZERO); 2];
                    let mut next = 0;
                    for k in 0..3 {
                        let (a, b) = (tri[k], tri[(k + 1) % 3]);
                        if (a[2] > z) == (b[2] > z) {
                            continue;
                        }
                        let t = (z - a[2]) / (b[2] - a[2]);
                        let p = Vec2::new(a[0], a[1]).lerp(Vec2::new(b[0], b[1]), t) + origin;
                        let n = Vec3::from_slice(&a[3..])
                            .lerp(Vec3::from_slice(&b[3..]), t)
                            .normalize_or_zero();
                        ends[next] = (p, n);
                        next += 1;
                    }
                    if next == 2 {
                        let [(a, n), (b, m)] = ends;
                        for (p, q, n) in [(a, b, n), (b, a, m)] {
                            let bucket = nodes
                                .entry(xy_key(p))
                                .or_insert_with(smallvec::SmallVec::<[_; 3]>::new);
                            if bucket.len() < 24 {
                                bucket.push((p, (q - p).normalize_or_zero(), n));
                            }
                        }
                    }
                }
                let find = |p: Vec2, dir: Vec2| {
                    let [x, y] = xy_key(p);
                    let nearest = |key| {
                        nodes
                            .get(&key)?
                            .iter()
                            .filter_map(|&(a, d, n)| {
                                let err = p.distance_squared(a);
                                let alignment = d.dot(dir);
                                if err < 6.25e-6 && alignment > 0.87 {
                                    Some((alignment - err * 10000., n))
                                } else {
                                    None
                                }
                            })
                            .max_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|v| v.1)
                    };
                    nearest([x, y]).or_else(|| {
                        let cell = p * 20.;
                        let d = cell - cell.round();
                        if d.abs().max_element() < 0.44 {
                            return None;
                        }
                        let dx = if d.x > 0. { 1 } else { -1 };
                        let dy = if d.y > 0. { 1 } else { -1 };
                        nearest([x + dx, y])
                            .or_else(|| nearest([x, y + dy]))
                            .or_else(|| nearest([x + dx, y + dy]))
                    })
                };
                by_layer[l]
                    .iter()
                    .filter_map(|&i| {
                        let s = &job.steps[i];
                        let (p, q) = (s.a.truncate(), s.b.truncate());
                        let dir = (q - p).normalize_or_zero();
                        let a = find(p, dir)?;
                        let b = find(q, -dir)?;
                        Some((i, [a, b]))
                    })
                    .collect()
            })
            .collect();
        self.normals = vec![[Vec3::ZERO; 2]; job.steps.len()];
        let mut length = 0f64;
        let mut width = 0f64;
        for (i, n) in matches.into_iter().flatten() {
            self.normals[i] = n;
            self.matched += 1;
            let s = &job.steps[i];
            let d = s.a.distance(s.b) as f64;
            length += d;
            width += s.width as f64 * d;
        }
        // This slicer traces the original section without a perimeter inset.
        // The preview approximates the outside of the deposited bead.
        self.bead_radius = if length > 0. {
            (width / length * 0.5) as f32
        } else {
            0.
        };
        job.surface = Some(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fdm::Step;
    use glam::vec3;

    #[test]
    fn slope_refines_locally_and_keeps_exact_top() {
        let points = [vec3(0., 0., 4.), vec3(0., 2., 4.), vec3(6., 0., 5.)];
        let fixed = levels(&points, 3., 3.127, 0.24, false);
        let auto = levels(&points, 3., 3.127, 0.24, true);
        assert_eq!(fixed, levels(&[], 3., 3.127, 0.24, false));
        assert_eq!(auto.last(), Some(&3.127));
        assert!(auto.len() > fixed.len());
        assert_eq!(auto[0], 0.24);
        assert!(auto
            .windows(2)
            .all(|w| w[1] > w[0] && w[1] - w[0] <= 0.24001));
        assert!(auto
            .windows(2)
            .any(|w| w[0] > 1. && w[1] < 2. && w[1] - w[0] < 0.13));
    }

    #[test]
    fn ninety_degree_crease_has_two_normals_and_one_offset() {
        let mesh = Surface::new(
            &[Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ZERO, Vec3::Y, Vec3::Z],
            Vec3::ZERO,
            vec![0.2],
        );
        let (a, b) = (mesh.vertices[0], mesh.vertices[3]);
        assert_eq!(&a[3..6], &[0., 0., 1.]);
        assert_eq!(&b[3..6], &[1., 0., 0.]);
        assert_eq!(&a[6..], &b[6..]);
    }

    #[test]
    fn reversed_merged_wall_with_calibration_excludes_support_and_travel() {
        let mesh = Surface::new(
            &[
                Vec3::ZERO,
                Vec3::X,
                Vec3::Z,
                Vec3::Z,
                Vec3::X,
                Vec3::X + Vec3::Z,
            ],
            Vec3::ZERO,
            vec![0.2],
        );
        let mut job = Job::default();
        job.applied[0] = Vec2::new(0.3, -0.1);
        let line = Step {
            a: vec3(166.3, 159.9, 0.2),
            b: vec3(165.3, 159.9, 0.2),
            volume: 0.1,
            width: 0.42,
            ..Default::default()
        };
        job.steps = vec![
            Step {
                support: true,
                ..line
            },
            Step { volume: 0., ..line },
            line,
        ];
        mesh.attach(&mut job);
        let surface = job.surface.unwrap();
        assert_eq!(surface.matched, 1);
        assert_eq!(surface.normals[2], [-Vec3::Y; 2]);
        assert!((surface.bead_radius - 0.21).abs() < 0.0001);
    }
}
