//! Procedural FDM exhibits. Each section emits real extrusion moves; the
//! previews use the identical program and profile as the interactive job.
use super::*;
const C: Vec2 = Vec2::new(165., 160.);
pub const COUNT: usize = 12;
type ResultPath = Result<(), String>;
pub fn preset(id: usize) -> Profile {
    let mut p = Profile::default();
    if matches!(id, 2 | 10 | 11) {
        p.nine = true;
        p.hot[7] = 220.;
    }
    let (h, palette): (f32, &[u32]) = match id {
        4 => (
            0.16,
            &[
                0xed2030, 0xf2e7cf, 0x8cda30, 0x4688f7, 0xffca42, 0xe65365, 0x94522a,
            ],
        ),
        5 => (0.2, &[0x234559, 0x41d5ca, 0xfbb14c]),
        6 => (0.24, &[0xf3e8cf, 0xdb3934, 0x224052, 0xffb926]),
        7 => (0.24, &[0xf9b153, 0xf5e6c7]),
        8 => (0.2, &[0xffb035, 0xe0e5e5, 0x239b9d]),
        9 => (0.24, &[0xf1d6ad, 0x21898c, 0xffb83f]),
        10 => (
            0.25,
            &[
                0x183958, 0x1678a3, 0x34b7c3, 0x5baf74, 0xa7c650, 0xf2cf6b, 0xd8864e, 0xb4543c,
                0xfff6dd,
            ],
        ),
        11 => (
            0.24,
            &[
                0xe34b59, 0xff8839, 0xffc846, 0x91cd50, 0x27bd95, 0x27bada, 0x4776e1, 0x8658cc,
                0xd24b90,
            ],
        ),
        _ => return p,
    };
    p.height = h;
    p.colors[..palette.len()].copy_from_slice(palette);
    p
}

fn unit(a: f32) -> Vec2 {
    Vec2::from_angle(a)
}
impl Path<'_> {
    fn width(&self) -> f32 {
        self.p.nozzle[self.tool] * 1.1
    }
    fn circle(&mut self, z: f32, c: Vec2, r: f32, n: usize) -> ResultPath {
        if r > 0.08 {
            self.ring(z, n, |a| c + unit(a) * r)?;
        }
        Ok(())
    }
    fn band(&mut self, z: f32, c: Vec2, r: f32, walls: usize, n: usize) -> ResultPath {
        for k in 0..walls {
            self.circle(z, c, r - k as f32 * self.width(), n)?;
        }
        Ok(())
    }
    fn polygon(&mut self, z: f32, v: &[Vec2]) -> ResultPath {
        for i in 0..=v.len() {
            self.go(v[i % v.len()], z, i > 0)?;
        }
        Ok(())
    }
}

pub(super) fn generate_direct(id: usize, p: &Profile) -> Result<DirectProgram, String> {
    let height = match id {
        5 => 38.,
        6 => 147.,
        7 => 112.,
        8 => 16.,
        9 => 128.,
        10 => 29.,
        11 => 49.,
        _ => return Err("样件不存在".into()),
    };
    let count = (height / p.height).round() as usize;
    let heads = match id {
        5 | 8 | 9 => 3,
        6 => 4,
        7 => 2,
        _ => 9,
    };
    let extra_heats: Vec<u8> = (1..heads).map(|t| t as u8).collect();
    let terrain = (id == 10).then(Terrain::new);
    let mut start_tools = Vec::with_capacity(count);
    let mut cur_tool = 0usize;
    for layer in 1..=count {
        start_tools.push(cur_tool);
        let z = layer as f32 * p.height;
        cur_tool = match id {
            5 => {
                if z <= 1.4 {
                    cur_tool
                } else if z < 33. {
                    1
                } else {
                    2
                }
            }
            6 => {
                if z <= 94. {
                    if z < 8. {
                        2
                    } else if (25.0..42.).contains(&z) || (64.0..81.).contains(&z) {
                        1
                    } else {
                        0
                    }
                } else if z <= 106. {
                    2
                } else if z <= 125. {
                    2
                } else if z <= 142. {
                    if z < 129. {
                        2
                    } else {
                        1
                    }
                } else {
                    2
                }
            }
            7 => {
                if z < 6. || z > 106. {
                    0
                } else {
                    1
                }
            }
            8 => 2,
            9 => {
                if z < 72. {
                    cur_tool
                } else if z < 118. {
                    1
                } else {
                    2
                }
            }
            10 => [1.1, 2.1, 3.1, 6., 10., 14., 18., 22.].partition_point(|&a| a < z),
            11 => {
                let mut t = cur_tool;
                for j in 0..9 {
                    let k = if layer % 2 == 1 { j } else { 8 - j };
                    let h = [19., 24., 29., 30., 35., 39., 40., 45., 49.][k];
                    if z <= h + 0.11 {
                        t = k;
                    }
                }
                t
            }
            _ => unreachable!(),
        };
    }
    let num_chunks = rayon::current_num_threads().clamp(1, 32).min(count.max(1));
    let chunk_size = count.div_ceil(num_chunks);
    let chunks: Vec<Result<(Vec<DirectOp>, usize), String>> = (0..num_chunks)
        .into_par_iter()
        .map(|ci| {
            let lo = ci * chunk_size + 1;
            let hi = (lo + chunk_size - 1).min(count);
            if lo > hi {
                return Ok((Vec::new(), 0));
            }
            let mut path = Path::direct_chunk(p, start_tools[lo - 1], (hi - lo + 1) * 1000);
            for layer in lo..=hi {
                let z = layer as f32 * p.height;
                match id {
                    5 => impeller(&mut path, z)?,
                    6 => beacon(&mut path, z)?,
                    7 => lattice(&mut path, z)?,
                    8 => planetary(&mut path, z)?,
                    9 => rotunda(&mut path, z)?,
                    10 => terrain.as_ref().unwrap().section(&mut path, z)?,
                    11 => honeycomb(&mut path, z, layer)?,
                    _ => unreachable!(),
                }
            }
            Ok((path.ops, path.n))
        })
        .collect();
    Path::join_direct_chunks(p, extra_heats, chunks)
}

// A bored backplate, eleven swept blades and a tapered inlet.
fn impeller(p: &mut Path, z: f32) -> ResultPath {
    if z <= 1.4 {
        return p.band(z, C, 65., (59. / p.width()).ceil() as usize, 120);
    }
    let t = ((z - 1.4) / 28.).clamp(0., 1.);
    p.change(if z < 33. { 1 } else { 2 });
    let hub = 18. - 9. * ((z - 1.4) / 36.6).clamp(0., 1.).sqrt();
    let walls = 3
        + (((z - 32.).max(0.) / p.p.height) as usize)
            .min((((hub - 6.65) / p.width()) as usize).saturating_sub(3));
    p.band(z, C, hub, walls, 80)?;
    p.band(z, C, 6.65, 2, 60)?;
    if z < 29.4 {
        if z < 6.5 {
            p.band(z, C, 65., 3, 144)?;
        }
        for i in 0..11 {
            let radius = (63.82 - 44. * t.powf(1.6)).max(hub + 0.7);
            let point = |u: f32, side: f32| {
                let r = hub + 0.31 + (radius - hub - 0.31) * u;
                let v = (r - 18.) / 46.;
                let a = TAU * i as f32 / 11. + 0.91 * v * v + 0.22 * v + 0.18 * t;
                C + unit(a + side * (0.99 - 0.59 * u) / r) * r
            };
            for w in [1., 0.48] {
                let mut outline = Vec::with_capacity(50);
                for j in 0..=24 {
                    outline.push(point(j as f32 / 24., w));
                }
                for j in (0..=24).rev() {
                    outline.push(point(j as f32 / 24., -w));
                }
                p.polygon(z, &outline)?;
            }
        }
    }
    Ok(())
}

// Coastal beacon with a flared plinth, lantern enclosure and gallery.
fn beacon(p: &mut Path, z: f32) -> ResultPath {
    if z <= 94. {
        let r = if z < 8. {
            32. - (z - 5.).max(0.)
        } else {
            28. - 0.124 * (z - 8.)
        };
        p.change(if z < 8. {
            2
        } else if (25.0..42.).contains(&z) || (64.0..81.).contains(&z) {
            1
        } else {
            0
        });
        p.band(z, C, r, 3, 96)?;
        if z <= p.p.height * 3.1 {
            p.band(z, C, r - 3. * p.width(), (r / p.width()) as usize, 64)?;
        }
    } else if z <= 106. {
        p.change(2);
        let r = (17.34 + (z - 94.) * 1.05).min(27.);
        p.band(z, C, r, 4, 96)?;
        // Build a sloping corbel from the inner wall under the balcony.
        let inner = (16.25 + 1.12 * (z - 96.).max(0.)).min(r - 4. * p.width());
        p.band(z, C, 16.25, 2, 88)?;
        if inner > 16.3 {
            p.band(
                z,
                C,
                inner,
                ((inner - 16.25) / p.width()).ceil() as usize,
                88,
            )?;
        }
    } else if z <= 125. {
        p.change(3);
        p.band(z, C, 16.2, 3, 96)?;
        p.change(2);
        for i in 0..24 {
            let v = unit(TAU * i as f32 / 24.);
            if i % 2 == 0 {
                p.circle(z, C + v * 17.15, 0.83, 10)?;
            }
            if z < 116. {
                p.circle(z, C + v * 25.5, 0.75, 10)?;
            }
        }
        if (114.4..116.).contains(&z) {
            p.band(z, C, 26., 3, 108)?;
        }
    } else if z <= 142. {
        p.change(if z < 129. { 2 } else { 1 });
        let r = if z < 129. {
            17. + (z - 125.) * 1.2
        } else {
            21.8 - 1.45 * (z - 129.)
        };
        p.band(z, C, r, 4, 100)?;
    } else {
        p.change(2);
        p.band(z, C, 2.4 - (z - 142.) * 0.32, 4, 40)?;
    }
    Ok(())
}

// Two counter-wound sets of hollow elliptical struts and solid collars.
fn lattice(p: &mut Path, z: f32) -> ResultPath {
    let t = z / 112.;
    let r = 43. - 9. * (PI * t).sin().powi(2);
    if z < 6. || z > 106. {
        p.change(0);
        p.band(z, C, r + 2.6, 13, 112)?;
    } else {
        p.change(1);
        for dir in [-1., 1.] {
            for i in 0..14 {
                let a = TAU * i as f32 / 14. + dir * (z - 6.) * 0.018;
                for w in 0..3 {
                    let inset = w as f32 * p.width();
                    p.ring(z, 16, |u| {
                        let rad = r + dir * 1.21;
                        let arch = (z - 96.).clamp(0., 10.) / 10.;
                        let side = (2.42 + (rad * PI / 14. - 2.42) * arch * arch - inset) * u.sin();
                        C + unit(a + side / rad) * (rad + (1.02 - inset) * u.cos())
                    })?;
                }
            }
        }
    }
    Ok(())
}

// Pitch radii 22.5 / 22.5 / 67.5. Tooth phase reverses at mid-height.
// Deliberately simplified tooth flanks for a stationary clearance study.
fn toothed(
    p: &mut Path,
    z: f32,
    c: Vec2,
    n: usize,
    r: f32,
    phase: f32,
    internal: bool,
) -> ResultPath {
    let s = if internal { -1. } else { 1. };
    for w in 0..3 {
        let mut outline = Vec::with_capacity(6 * n);
        for i in 0..n {
            for (q, dr) in [
                (-0.5, -1.85),
                (-0.28, -1.85),
                (-0.106, 1.15),
                (0.106, 1.15),
                (0.28, -1.85),
            ] {
                let a = phase + TAU * (i as f32 + q) / n as f32;
                outline.push(c + unit(a) * (r + s * (dr - w as f32 * p.width())));
            }
        }
        p.polygon(z, &outline)?;
    }
    Ok(())
}
fn planetary(p: &mut Path, z: f32) -> ResultPath {
    let twist = (1. - (z / 8. - 1.).abs()) * 0.095;
    for k in 0..4 {
        p.change(if k == 0 { 0 } else { 1 });
        let c = if k == 0 {
            C
        } else {
            C + unit(TAU * (k - 1) as f32 / 3.) * 45.
        };
        toothed(
            p,
            z,
            c,
            18,
            22.5,
            if k == 0 { twist } else { PI / 18. - twist },
            false,
        )?;
        p.band(z, c, 7.8, 4, 48)?;
        p.band(z, c, 19.55, 2, 80)?;
        for j in 0..6 {
            let d = unit(TAU * j as f32 / 6. + 0.28 * (k % 2) as f32);
            for w in [1.65, 1.21, 0.77, 0.33] {
                let side = d.perp() * w;
                p.polygon(
                    z,
                    &[
                        c + d * 8.1 + side,
                        c + d * 18.76 + side,
                        c + d * 18.76 - side,
                        c + d * 8.1 - side,
                    ],
                )?;
            }
        }
    }
    p.change(2);
    toothed(p, z, C, 54, 67.5, -twist / 3., true)?;
    p.band(z, C, 70.7, 2, 192)?;
    for i in 1..=5 {
        let t = i as f32 / 5.;
        p.ring(z, 216, |a| {
            C + unit(a) * (70.7 + t * (1.98 + 0.22 * (18. * a).cos()))
        })?;
    }
    Ok(())
}

// Ten masonry bays. The two spring lines grow towards the crown of each arch.
fn rotunda(p: &mut Path, z: f32) -> ResultPath {
    if z < 12. {
        p.band(z, C, 51. - (z - 5.).clamp(0., 5.) * 0.56, 23, 120)?;
    } else if z < 65. {
        let q = ((z - 43.) / 22.).clamp(0., 1.);
        let half =
            0.086 + (PI / 10. - 0.086) * q * q + if z < 17. { (17. - z) * 0.009 } else { 0. };
        for i in 0..10 {
            let a = TAU * i as f32 / 10.;
            let mut corners = Vec::with_capacity(22);
            for w in 0..4 {
                let d = w as f32 * p.width();
                corners.clear();
                for j in 0..=8 {
                    corners.push(C + unit(a + (j as f32 / 4. - 1.) * (half - d / 45.)) * (48. - d));
                }
                for j in (0..=8).rev() {
                    corners.push(C + unit(a + (j as f32 / 4. - 1.) * (half - d / 45.)) * (41. + d));
                }
                p.polygon(z, &corners)?;
            }
        }
    } else if z < 72. {
        let r = 48. + (z - 65.).min(4.) * 0.85;
        p.band(z, C, r, 4, 120)?;
        let inner = (42.4 + (z - 65.) * 1.33).min(r - 4. * p.width());
        p.band(
            z,
            C,
            inner,
            ((inner - 41.3) / p.width()).ceil() as usize,
            120,
        )?;
    } else if z < 118. {
        p.change(1);
        let t = (z - 72.) / 46.;
        let r = 47.5 - 43.2 * t.powf(1.72);
        for k in 0..3 {
            let radius = r - k as f32 * p.width();
            p.ring(z, 180, |a| {
                C + unit(a) * (radius + (1. - t) * 1.52 * (10. * a).cos())
            })?;
        }
    } else {
        p.change(2);
        let r = if z < 123. {
            4.22 - (z - 118.) * 0.64
        } else {
            1.02 + 1.58 * (PI * (z - 123.) / 5.).sin().max(0.)
        };
        let walls = 3 + (((z - 118.) / p.p.height) as usize).min(3);
        p.band(z, C, r, walls, 32)?;
    }
    Ok(())
}

// Intersect a sampled height field with scan lines. Every filled interval
// is a separate extrusion, so valleys, islands and saddles remain distinct.
struct Terrain {
    rows: Vec<Vec<f32>>,
}
impl Terrain {
    fn new() -> Self {
        let mut rows: Vec<Vec<f32>> = (0..=224)
            .into_par_iter()
            .map(|j| {
                let y = (j as f32 - 112.) / 112.;
                let mut row = Vec::with_capacity(289);
                for i in 0..=288 {
                    let x = (i as f32 - 144.) / 144.;
                    let peak = |u: f32, v: f32, w: f32, h: f32| {
                        (-((x - u) / w).powi(2) - ((y - v) / h).powi(2)).exp()
                    };
                    let ridge = peak(-0.37, 0.21, 0.32, 0.45) * 22.
                        + peak(0.16, 0.14, 0.31, 0.31) * 23.
                        + peak(0.48, -0.16, 0.28, 0.28) * 14.
                        + peak(-0.49, -0.39, 0.21, 0.20) * 13.
                        + peak(0.46, 0.48, 0.19, 0.21) * 10.;
                    let rock = 1.1 * (16. * x + 7. * y).cos()
                        + 0.68 * (18. * y - 9. * x).sin()
                        + 0.52 * (29. * (x + y)).sin();
                    let edge = 1. - (x.powi(8) + y.powi(8)).powf(0.125);
                    row.push(if edge <= 0. {
                        -1.
                    } else {
                        (2.8 + ridge * (1. + rock * 0.08)).min(edge * 160.)
                    });
                }
                row
            })
            .collect();
        let top = rows.iter().flatten().copied().fold(0., f32::max);
        let scale = 29.5 / top;
        for h in rows.iter_mut().flatten() {
            *h = (*h * scale).floor() + 0.25;
        }
        Self { rows }
    }
    fn section(&self, p: &mut Path, z: f32) -> ResultPath {
        let idx = [1.1, 2.1, 3.1, 6., 10., 14., 18., 22.].partition_point(|&a| a < z);
        p.change(idx);
        let n = (112. / p.width()).ceil() as usize;
        for j in 0..n {
            let y = (j as f32 + 0.5) * 112. / n as f32;
            let row = &self.rows[(y * 2.).round() as usize];
            let mut start = None;
            let mut spans = vec![];
            for (i, pair) in row.windows(2).enumerate() {
                if (pair[0] >= z) != (pair[1] >= z) {
                    let x = 0.5 * (i as f32 + (z - pair[0]) / (pair[1] - pair[0]));
                    if let Some(left) = start.take() {
                        if x - left > 0.35 {
                            spans.push((left, x));
                        }
                    } else {
                        start = Some(x);
                    }
                }
            }
            if j % 2 != 0 {
                spans.reverse();
            }
            for (mut a, mut b) in spans {
                if j % 2 != 0 {
                    std::mem::swap(&mut a, &mut b);
                }
                p.go(C + vec2(a - 72., y - 56.), z, false)?;
                p.go(C + vec2(b - 72., y - 56.), z, true)?;
            }
        }
        Ok(())
    }
}

fn honeycomb(p: &mut Path, z: f32, layer: usize) -> ResultPath {
    // End each pass at the first tool needed by the next layer.
    for j in 0..9 {
        let k = if layer % 2 == 1 { j } else { 8 - j };
        let h = [19., 24., 29., 30., 35., 39., 40., 45., 49.][k];
        if z > h + 0.11 {
            continue;
        }
        p.change(k);
        let row = k / 3;
        let c = C + vec2(
            (k % 3) as f32 - 1. + 0.5 * (row % 2) as f32 - 0.25,
            (row as f32 - 1.) * 0.8660254,
        ) * 29.86;
        let walls = if layer <= 4 {
            (17. / p.width() * 0.866).ceil() as usize
        } else if h - z < 1.5 {
            4
        } else {
            3
        };
        for w in 0..walls {
            let r = 17. - w as f32 * p.width() / 0.8660254;
            if r > 0.05 {
                p.ring(z, 6, |a| c + unit(a + PI / 6.) * r)?;
            }
        }
    }
    Ok(())
}
