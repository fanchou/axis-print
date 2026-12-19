use crate::{
    fdm::{mechanism, seat, Job},
    render::{Item, View},
};
use glam::{vec3, Vec3};
const BLACK: u32 = 0x181c21;
const DARK: u32 = 0x292f36;
const GREY: u32 = 0x4a5159;
const WHITE: u32 = 0xd3d7da;
const SILVER: u32 = 0x949da4;
const LED: u32 = 0xb8edff;

// H3C heatbed: two lateral sliders and a single rear slider.
// Each tuple gives screw and smooth guide centres in the XY plane.
const Z_PAIRS: [(f32, f32, f32, f32); 3] = [
    (-190., -123., -190., -151.),
    (190., -123., 190., -151.),
    (-14., 196., 14., 196.),
];
fn inlet(p: Vec3, direct: bool) -> Vec3 {
    p + vec3(if direct { 9. } else { -3. }, 0., 77.)
}
const DECK: f32 = 218.;
const LIFT: f32 = 82.;
const ORANGE: u32 = 0xff8018;
// Front guide comb behind the rising bundle.
fn manifold(k: usize) -> Vec3 {
    vec3((k as f32 - 4.) * 12., -127., 303.)
}
fn guide(k: usize, rack: f32) -> Vec3 {
    vec3(seat(k).x * 0.89, -228., rack + 121.)
}

fn bezier(a: Vec3, c: Vec3, d: Vec3, b: Vec3, t: f32) -> Vec3 {
    let u = 1. - t;
    a * u * u * u + c * 3. * u * u * t + d * 3. * u * t * t + b * t * t * t
}
fn cable_point(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    // The gland is fixed in the deck while the guide moves below it.
    let gland = vec3(a.x, a.y, DECK + 8.);
    let stem = gland.z - a.z;
    let split = stem / (stem + 153.);
    if t <= split {
        return a.lerp(gland, t / split);
    }
    bezier(
        gland,
        gland + Vec3::Z * 66.,
        b + vec3(0., -32., 18.),
        b,
        (t - split) / (1. - split),
    )
}
#[derive(Default)]
pub struct Mesh {
    pub boxes: Vec<Item>,
    pub tubes: Vec<Item>,
    pub glass: Vec<Item>,
}
impl Mesh {
    #[allow(clippy::too_many_arguments)]
    fn block(&mut self, x: f32, y: f32, z: f32, w: f32, d: f32, h: f32, r: f32, c: u32, k: u8) {
        let item = Item::new(vec3(x, y, z), vec3(w, d, h), -r.max(0.01), 0., c, k as f32);
        if k >= 6 {
            self.glass.push(item)
        } else {
            self.boxes.push(item)
        }
    }
    fn rod(&mut self, a: Vec3, b: Vec3, d: f32, c: u32) {
        self.tubes.push(Item::new(a, b, d, d, c, 1.))
    }
    fn disc(&mut self, p: Vec3, axis: Vec3, d: f32, c: u32) {
        self.rod(p - axis * 0.5, p + axis * 0.5, d, c)
    }
    fn hose(&mut self, a: Vec3, b: Vec3, h: f32, d: f32, c: u32) {
        let mut p = a;
        for i in 1..=20 {
            let t = i as f32 / 20.;
            let q = a.lerp(b, t) + Vec3::Z * (4. * h * t * (1. - t));
            self.rod(p, q, d, c);
            p = q
        }
    }
    fn label(&mut self, text: &str, p: Vec3, s: f32, c: u32) {
        for (i, ch) in text.chars().enumerate() {
            let rows = match ch {
                '0' => [7, 5, 5, 5, 7],
                '1' => [2, 6, 2, 2, 7],
                '2' => [7, 1, 7, 4, 7],
                '3' => [7, 1, 7, 1, 7],
                '4' => [5, 5, 7, 1, 1],
                '5' => [7, 4, 7, 1, 7],
                '6' => [7, 4, 7, 5, 7],
                '7' => [7, 1, 2, 2, 2],
                '8' => [7, 5, 7, 5, 7],
                '9' => [7, 5, 7, 1, 7],
                'H' => [5, 5, 7, 5, 5],
                'C' => [7, 4, 4, 4, 7],
                'A' => [2, 5, 7, 5, 5],
                'M' => [5, 7, 7, 5, 5],
                'S' => [7, 4, 7, 1, 7],
                'X' => [5, 5, 2, 5, 5],
                'I' => [7, 2, 2, 2, 7],
                _ => [0; 5],
            };
            for (j, row) in rows.iter().enumerate() {
                for k in 0..3 {
                    if row & (4 >> k) != 0 {
                        self.block(
                            p.x + s * (i * 4 + k) as f32,
                            p.y,
                            p.z - s * j as f32,
                            s,
                            0.32,
                            s,
                            0.02,
                            c,
                            2,
                        )
                    }
                }
            }
        }
    }
    fn screw(&mut self, p: Vec3, axis: Vec3, d: f32) {
        self.disc(p, axis * 0.85, d * 1.35, BLACK);
        self.disc(p + axis * 0.48, axis * 0.6, d, SILVER);
        self.disc(p + axis * 0.82, axis * 0.14, d * 0.54, 0x111419);
    }
    fn bed_lift(&mut self, z: f32) {
        for (x, y, gx, gy) in Z_PAIRS {
            let rear = y > 0.;
            let (cx, cy) = ((x + gx) * 0.5, (y + gy) * 0.5);
            let (w, d) = if rear { (64., 35.) } else { (33., 62.) };
            // The Z bearings end below the moving XY beam.
            for h in [-363., 12.] {
                self.block(cx, cy, h, w, d, 15., 3., DARK, 1);
                self.disc(vec3(x, y, h + 7.), Vec3::Z * 3., 16., BLACK);
                self.disc(vec3(gx, gy, h + 7.), Vec3::Z * 2., 14., GREY);
            }
            self.disc(vec3(x, y, -175.), Vec3::Z * 368., 10., SILVER);
            self.disc(vec3(gx, gy, -175.), Vec3::Z * 368., 11., 0xb5c1c9);
            for n in 0..59 {
                self.disc(
                    vec3(x, y, -354. + n as f32 * 6.2),
                    Vec3::Z * 1.35,
                    10.7,
                    0x454b50,
                );
            }
            self.block(cx, cy, z - 21., w, d, 26., 3., 0x343c46, 1);
            self.disc(vec3(gx, gy, z - 21.), Vec3::Z * 32., 19., BLACK);
            self.disc(vec3(gx, gy, z - 6.), Vec3::Z * 3., 17., SILVER);
            self.disc(vec3(x, y, z - 20.), Vec3::Z * 30., 17., BLACK);
            self.disc(vec3(x, y, z - 6.), Vec3::Z * 4., 18., 0x99784b);
            if rear {
                self.block(0., 178., z - 17., 63., 28., 16., 3., DARK, 1);
                self.block(0., 196., 15., 65., 51., 10., 2., BLACK, 1);
            } else {
                self.block(x.signum() * 177., cy, z - 19., 20., 58., 21., 3., DARK, 1);
                self.block(x.signum() * 201., cy, 15., 48., 65., 10., 2., BLACK, 1);
            }
        }
        self.block(-29., 204., z - 26., 10., 13., 14., 2., BLACK, 0);
        self.hose(
            vec3(-29., 207., z - 26.),
            vec3(150., 219., -319.),
            14.,
            6.,
            BLACK,
        );
    }

    // The articulated USB-C carrier folds in the XY plane behind the stop.
    // Its curve is illustrative; it is not a force or fatigue model.
    fn chain(&mut self, x: f32, y: f32, fast: bool) {
        let a = vec3(x + 9., y + 36., 97.);
        let b = vec3(159., 208., 99.);
        self.block(a.x, a.y, 89., 17., 16., 15., 2., DARK, 1);
        self.block(a.x, a.y - 9., 94., 19., 4., 15., 1., GREY, 1);
        self.block(169., 211., 99., 30., 19., 19., 3., DARK, 1);
        self.disc(b, Vec3::X * 11., 16., BLACK);
        self.disc(a, Vec3::Z * 13., 16., GREY);
        let c = vec3(a.x, a.y + (209. - a.y) * 0.68, 104.);
        let d = vec3(-171., 195., 105.);
        let path = |t: f32| bezier(a, c, d, b, t);
        let mut last = a;
        // Resample on arc length so joints do not bunch up at the bend.
        let mut span = 0.;
        let mut prev = a;
        for i in 1..=96 {
            let p = path(i as f32 / 96.);
            span += p.distance(prev);
            prev = p;
            if span < 10. && i != 96 {
                continue;
            }
            let axis = (p - last).normalize_or_zero();
            let side = Vec3::Z.cross(axis).normalize_or_zero();
            let mid = (p + last) * 0.5;
            self.rod(last, p, 7.5, BLACK);
            for sign in [-1., 1.] {
                let offset = side * 5.6 * sign;
                self.rod(last + offset, p + offset, 6., 0x21272e);
            }
            self.disc(mid, side * 16., 9., 0x30373f);
            if !fast {
                self.disc(mid, side * 16.6, 4.2, BLACK);
            }
            self.disc(p, Vec3::Z * 9., 7., BLACK);
            last = p;
            span = 0.;
        }
    }
    fn head(&mut self, p: Vec3, k: usize, active: bool, temp: f32, color: u32, direct: bool) {
        let (x, y, z) = (p.x, p.y, p.z);
        self.tubes
            .push(Item::new(p, p + Vec3::Z * 3.4, 0.95, 6.4, 0xdbaa56, 1.));
        self.disc(p + Vec3::Z * 4., Vec3::Z * 1.3, 7., 0xe5b563);
        self.disc(p + Vec3::Z * 5., Vec3::Z * 1.25, 9., 0x907048);
        self.disc(p + Vec3::Z * 13., Vec3::Z * 16., 11., 0x45494d);
        self.tubes.push(Item::new(
            p + Vec3::Z * 5.,
            p + Vec3::Z * 8.,
            13.,
            10.,
            SILVER,
            1.,
        ));
        self.block(x, y, z + 21., 19., 17., 9., 1.2, 0x171b1f, 0);
        for n in 0..4 {
            self.block(
                x,
                y,
                z + 17.5 + n as f32 * 2.7,
                25.,
                21.,
                1.45,
                0.4,
                0x323940,
                1,
            );
        }
        self.block(x, y, z + 44., 25., 26., 37., 2.4, 0x23292f, 1);
        self.block(x, y, z + 62., 21., 23., 13., 2., DARK, 1);
        // Orange open locating frame on the face towards the rack. The
        // central clearance receives the matching tongue on the dock.
        for s in [-1., 1.] {
            self.block(x + 6.4 * s, y - 13.9, z + 60., 2., 5., 10., 0.85, ORANGE, 1);
            self.block(
                x,
                y - 13.9,
                z + 60. + s * 4.4,
                14.,
                5.,
                1.8,
                0.75,
                ORANGE,
                1,
            );
            self.block(x + s * 7., y - 14., z + 40., 7., 3., 7., 0.8, 0x9ba3aa, 1);
            self.screw(vec3(x + s * 8., y + 13., z + 30.), Vec3::Y, 2.4);
            self.block(x + s * 12., y - 6., z + 46., 2., 7., 12., 0.7, GREY, 1);
        }
        self.block(x, y - 13.1, z + 50., 19., 1., 5., 1., BLACK, 0);
        self.block(x, y - 13.7, z + 50., 12., 0.6, 1.7, 0.4, color, 2);
        self.label(
            &(k + 1).to_string(),
            vec3(x - 1.35, y - 13.25, z + 34.),
            1.3,
            WHITE,
        );
        self.disc(
            vec3(x + 7., y - 13., z + 31.),
            Vec3::Y * 1.5,
            2.6,
            if active {
                0x48f0bb
            } else if temp > 160. {
                0xff9c36
            } else {
                GREY
            },
        );
        self.block(x, y + 12.8, z + 58., 17., 2., 10., 2., BLACK, 1);
        self.block(x, y + 14., z + 58., 8., 1., 3., 1., GREY, 1);
        self.block(x, y, z + 69., 14., 13., 8., 1.6, BLACK, 1);
        let port = inlet(p, direct);
        if direct {
            // The support tube is clipped into a side slot, leaving the
            // central bore free for the 2.85 mm filament.
            self.block(x + 9., y, z + 67., 7., 9., 13., 1., GREY, 1);
            self.disc(p + Vec3::Z * 74., Vec3::Z * 4., 9., 0xa9b2bb);
            self.disc(p + Vec3::Z * 76., Vec3::Z, 5., BLACK);
            self.disc(port - Vec3::Z * 6., Vec3::Z * 11., 5., 0x8796a6);
            self.block(x + 9., y, z + 71., 7., 7., 3., 0.8, ORANGE, 1);
        } else {
            self.disc(port - Vec3::Z * 4., Vec3::Z * 7., 9., SILVER);
            self.disc(port - Vec3::Z, Vec3::Z * 3., 8., BLACK);
        }
        for side in [-1., 1.] {
            self.block(x + side * 12.8, y + 9., z + 46., 2., 8., 15., 0.8, BLACK, 1);
            self.disc(
                vec3(x + side * 13.6, y + 9., z + 46.),
                Vec3::X * 1.6,
                8.,
                SILVER,
            );
            self.disc(vec3(x + side * 14.4, y + 9., z + 46.), Vec3::X, 5., BLACK);
        }
        self.tubes.push(Item::new(
            p + vec3(0., 13., 46.),
            p + vec3(0., 20., 46.),
            10.,
            6.,
            0x8e959d,
            1.,
        ));
        self.disc(p + vec3(0., 20., 46.), Vec3::Y * 0.6, 3., BLACK);
        self.block(x, y + 13., z + 36., 9., 1.6, 4., 0.5, BLACK, 1);
        for s in [-1., 1.] {
            self.screw(p + vec3(7. * s, 12., 61.), Vec3::Y, 2.5);
            self.block(x + s * 4., y + 10., z + 23., 3., 2., 4., 0.35, SILVER, 1);
        }
    }

    // Fixed bearing centres on both X rods, including during empty travel.
    // The ToolLock pin stroke and exposed leaf springs are schematic.
    fn carriage(&mut self, x: f32, y: f32, lock: f32, alarm: bool) {
        let led = if alarm {
            0xff3942
        } else if lock >= 0.999 {
            0x48f0bb
        } else {
            0xffad36
        };
        self.block(x, y + 32., 50., 49., 20., 62., 4., DARK, 1);
        self.block(x, y + 21.5, 47., 36., 6., 50., 2., BLACK, 0);
        self.disc(vec3(x, y + 19., 46.), Vec3::Y * 6., 18., SILVER);
        self.disc(vec3(x, y + 16., 46.), Vec3::Y * 1.5, 14., BLACK);
        self.disc(vec3(x, y + 15.4, 46.), Vec3::Y * 1.5, 9., 0x786343);
        self.block(x, y + 29., 82., 46., 22., 10., 2., 0x485460, 1);
        self.block(x, y + 17.5, 82., 39., 2., 7., 0.8, BLACK, 0);
        self.label("H3C", vec3(x - 5., y + 16.25, 84.), 1., WHITE);
        self.block(x, y + 29., 87., 36., 5., 1.8, 0.6, led, 2);
        for side in [-1., 1.] {
            for z in [36., 63.] {
                let ctr = vec3(x + side * 20., y + 34., z);
                self.disc(ctr, Vec3::X * 13., 17., BLACK);
                self.disc(ctr + Vec3::X * side * 6., Vec3::X * 3., 14., SILVER);
                self.disc(ctr + Vec3::X * side * 7.5, Vec3::X, 11., GREY);
            }
            self.block(x + side * 15., y + 16., 82., 6., 2., 3., 0.5, led, 2);
            self.screw(vec3(x + side * 19., y + 29., 87.), Vec3::Z, 3.);
            // Lock motor, bracket, leaf and pin all stay with the carriage.
            self.disc(vec3(x + side * 18., y + 23., 70.), Vec3::Y * 13., 15., GREY);
            self.disc(vec3(x + side * 18., y + 16., 70.), Vec3::Y * 2., 10., BLACK);
            self.screw(vec3(x + side * 18., y + 15., 70.), -Vec3::Y, 4.);
            let sx = x + side * (22. - 5. * lock);
            self.block(x + side * 20., y + 20., 60., 10., 10., 9., 1.5, GREY, 1);
            self.block(sx, y + 15., 46., 4., 17., 31., 1., 0xa2adb3, 1);
            self.block(sx, y + 9., 46., 5., 8., 10., 1., GREY, 1);
            self.disc(
                vec3(sx - side * 1.5, y + 9., 46.),
                Vec3::X * 8.,
                4.7,
                0xd2a660,
            );
            self.block(sx, y + 4.8, 46., 4., 1., 6., 0.4, led, 2);
            self.block(x + side * 18., y + 22., 26., 13., 13., 17., 2., 0x424950, 1);
            for n in 0..4 {
                self.block(
                    x + side * 18.,
                    y + 15.,
                    22. + n as f32 * 2.8,
                    10.,
                    2.,
                    1.3,
                    0.4,
                    BLACK,
                    0,
                );
            }
            self.rod(
                vec3(x + side * 18., y + 21., 21.),
                vec3(x + side * 10., y + 12., 9.),
                8.,
                BLACK,
            );
        }
    }
    // Front bezel and the guide channels are one lift assembly. All openings
    // face the observer; the seats remain open at the back for Y entry.
    fn rack_shell(&mut self, z: f32) {
        let frame = 0x202933;
        self.block(0., -229., z + 115., 384., 22., 12., 2.1, frame, 1);
        self.block(0., -229., z + 43., 380., 22., 10., 2., frame, 1);
        self.block(0., -228., z + 32., 376., 19., 13., 1.6, 0x121920, 1);
        self.block(0., -227., z + 24., 363., 16., 3., 1., BLACK, 0);
        self.block(0., -227., z + 108., 352., 14., 5., 1., BLACK, 0);
        self.block(0., -227., z + 50., 352., 14., 6., 1., 0x35414c, 1);
        for side in [-1., 1.] {
            self.block(183. * side, -229., z + 78., 18., 22., 73., 3., frame, 1);
            self.block(174. * side, -226., z + 78., 8., 18., 62., 2., DARK, 1);
        }
        for i in 0..8 {
            self.block(
                (i as f32 - 3.5) * 38.,
                -226.,
                z + 79.,
                15.,
                17.,
                56.,
                2.,
                frame,
                1,
            );
        }
    }

    fn bezel(&mut self, at: Vec3, k: usize, led: u32, seated: bool) {
        let (x, z) = (at.x, at.z);
        // Stepped pocket, narrow highlights along the inner and outer edges.
        self.block(x, -221., z + 79., 23., 5., 56., 2., 0x0b0f14, 0);
        for sign in [-1., 1.] {
            self.block(
                x + sign * 10.,
                -229.,
                z + 79.,
                2.8,
                13.,
                49.,
                1.3,
                0x3c4753,
                1,
            );
            self.block(x + sign * 9., -227., z + 79., 1.4, 10., 46., 0.65, BLACK, 0);
            self.block(
                x,
                -229.,
                z + sign * 23.5 + 79.,
                21.,
                13.,
                2.7,
                1.3,
                0x394552,
                1,
            );
            self.block(x, -227., z + sign * 22. + 79., 19., 10., 1.4, 0.6, BLACK, 0);
            self.disc(vec3(x + sign * 5., -237.7, z + 28.), Vec3::Y, 2.7, 0x080b10);
        }
        self.block(x, -224., z + 80., 16., 2., 3., 0.7, 0x28323e, 1);
        if seated {
            self.block(x, -224., z + 90., 13., 2., 10., 1.3, 0x55351f, 1);
            self.block(x, -225.5, z + 87., 14., 2., 6., 1., 0x9a6330, 0);
            self.block(x, -225., z + 81., 16., 4., 6., 1., DARK, 1);
            for s in [-1., 1.] {
                self.disc(vec3(x + 4.9 * s, -227., z + 81.), Vec3::Y, 1.9, BLACK);
            }
            self.screw(vec3(x, -227., z + 81.), -Vec3::Y, 2.4);
            self.block(x, -225., z + 66., 14., 3., 14., 2., 0x181e26, 1);
            self.disc(vec3(x, -227., z + 61.), Vec3::Z * 8., 5., 0x697580);
        }
        self.label(
            &(k + 1).to_string(),
            vec3(x - 0.9, -240.2, z + 45.),
            0.95,
            0xacb8c6,
        );
        self.block(x, -237.8, z + 32., 6., 2., 13., 1.4, 0x070c13, 0);
        self.block(x, -238.8, z + 32., 3.9, 1.4, 11., 0.7, 0x526276, 1);
        self.block(x, -239.5, z + 32., 2.6, 1., 10., 0.5, led, 2);
    }

    fn cradle(&mut self, at: Vec3) {
        let (x, z) = (at.x, at.z);
        // Backplate, orange hook, paired magnetic faces and bottom seal.
        self.block(x, -220., z + 43., 27., 4., 48., 1.3, 0x464d55, 1);
        self.block(x, -217.7, z + 60., 10., 3.8, 5., 0.65, ORANGE, 1);
        self.block(x, -217., z + 62., 9., 2.3, 1.8, 0.6, ORANGE, 1);
        self.block(x, -217.5, z + 50., 10., 1.6, 6., 0.8, BLACK, 1);
        self.screw(vec3(x, -217., z + 50.), Vec3::Y, 2.8);
        for side in [-1., 1.] {
            self.block(
                x + 7. * side,
                -217.75,
                z + 40.,
                7.,
                0.5,
                7.,
                0.23,
                0xaab1b5,
                1,
            );
            self.screw(vec3(x + 10. * side, -218., z + 53.), Vec3::Y, 2.4);
            self.block(x + 10. * side, -218., z + 14., 4., 5., 23., 1., 0x4e555d, 1);
            self.rod(
                vec3(x + 10. * side, -218., z + 5.),
                vec3(x + 9. * side, -211., z - 3.),
                4.4,
                GREY,
            );
            self.block(x + 9. * side, -204., z - 3., 4., 19., 4., 1.2, 0x535e65, 1);
        }
        self.block(x, -204., z - 4., 19., 17., 3., 1.2, GREY, 1);
        self.block(x, -203., z - 1.5, 14., 15., 3., 1.25, 0x101315, 0);
        self.disc(at - Vec3::Z * 0.35, Vec3::Z * 0.7, 6., 0x202326);
    }

    // The cable and the feed tube share strain relief collars. Shape is
    // evaluated from the live inlet position, including during a seek.
    fn umbilical(&mut self, k: usize, port: Vec3, color: u32, fast: bool) {
        let end = manifold(k);
        let count = if fast { 16 } else { 32 };
        let line = |t: f32| cable_point(port, end, t);
        let mut a = port;
        for n in 1..=count {
            let t = n as f32 / count as f32;
            let b = line(t);
            let d = (b - a).normalize_or_zero();
            self.rod(a - d * 0.32, b + d * 0.32, 6.1, 0x2b323e);
            let tracer = vec3(1.1, -2.4, 0.);
            self.rod(a + tracer - d * 0.15, b + tracer + d * 0.15, 1.85, color);
            if n == count / 4 || n == count / 2 || n == count * 7 / 8 {
                self.disc(b, d * 4.3, 9., BLACK);
                self.disc(b - d * 2., d, 8.7, GREY);
            }
            a = b;
        }
        self.disc(end, Vec3::Z * 6., 8., BLACK);
    }

    // The bulkhead on the lift carries the outer harness. A second,
    // flexible length behind each guide follows its own PrintTool.
    fn tail(&mut self, k: usize, rack: f32, pos: Vec3, direct: bool, fast: bool) {
        let port = inlet(pos, direct);
        let top = guide(k, rack);
        let exit = vec3(seat(k).x, -218., rack + 102.);
        self.rod(top, exit, 5., BLACK);
        let reach = (port.y + 202.).max(0.);
        let bend = (reach / 62.).min(1.);
        let c = port + Vec3::Z * (19. + bend * 52.);
        let d = exit + vec3(0., 10. + bend * 48., -2. - bend * rack * 0.91);
        let count = if reach < 1. {
            5
        } else if fast {
            12
        } else {
            24
        };
        let mut last = port;
        for n in 1..=count {
            let p = bezier(port, c, d, exit, n as f32 / count as f32);
            self.rod(last, p, 4., 0x8c9bae);
            let wire = Vec3::X * if direct { -4. } else { 3.6 };
            self.rod(last + wire, p + wire, 3., BLACK);
            last = p;
        }
    }
    // The lift stays on the chassis. Only the flexible bundle runs up
    // through the slot under the AMS. Hiding the AMS caps this cutaway.
    fn upper_frame(&mut self, with_ams: bool, cutaway: bool) {
        let z = DECK;
        for side in [-1., 1.] {
            self.block(
                side * 229.,
                0.,
                181.,
                34.,
                571.,
                74.,
                8.,
                if cutaway { DARK } else { WHITE },
                1,
            );
            if cutaway {
                self.block(side * 227., -267., -81., 30., 24., 481., 5., DARK, 1);
                self.block(side * 210., -254., -77., 6., 10., 440., 2., BLACK, 1);
            }
            self.block(side * 214., -221., 140., 14., 70., 136., 3., DARK, 1);
            self.block(side * 211., -223., 157., 15., 35., 15., 2., GREY, 1);
            self.block(side * 205., -202., z - 5., 28., 110., 10., 2., DARK, 1);
            for y in [-212., -185.] {
                self.screw(vec3(side * 204., y, z), Vec3::Z, 5.);
            }
        }
        self.block(0., 274., 176., 441., 21., 84., 4., GREY, 1);
        self.block(0., 61., z - 5., 429., 425., 10., 4., DARK, 1);
        self.block(0., -266., z - 5., 432., 41., 10., 3., DARK, 1);
        if with_ams {
            self.block(0., -184., z - 4., 384., 66., 8., 2., BLACK, 1);
            self.block(0., -242., z - 4., 384., 11., 8., 2., BLACK, 1);
            // Cut a channel for each sleeve, including at both ends of travel.
            let pitch = guide(1, 0.).x - guide(0, 0.).x;
            for k in 0..9 {
                let at = guide(k, 0.);
                let g = vec3(at.x, at.y, z);
                self.disc(g, Vec3::Z * 11., 16., 0x10151a);
                self.disc(g + Vec3::Z * 5.8, Vec3::Z * 2., 11., GREY);
                if k < 8 {
                    self.block(
                        g.x + pitch * 0.5,
                        -227.,
                        z - 4.,
                        pitch - 9.,
                        21.,
                        8.,
                        1.,
                        BLACK,
                        1,
                    );
                }
            }
            for side in [-1., 1.] {
                self.block(side * 166., -227., z - 4., 52., 21., 8., 1., BLACK, 1);
            }
        } else {
            self.block(0., -198.5, z - 4., 384., 96., 8., 2., BLACK, 1);
        }
        // Keep the lintel on the door side of the lift's moving envelope.
        self.block(0., -255., 178., 429., 16., 76., 3., BLACK, 1);
        self.block(0., -246., 143., 405., 3., 3., 1., LED, 2);
        if cutaway {
            self.block(0., -265., 180., 451., 12., 76., 4., DARK, 1);
            self.block(0., -273., 149., 430., 4., 4., 1., GREY, 1);
            return;
        }
        self.block(0., -274., 177., 478., 27., 82., 11., WHITE, 1);
        self.block(0., -285., 137., 398., 9., 6., 2., BLACK, 1);
        for s in [-1., 1.] {
            self.block(s * 212., -272., 105., 52., 27., 89., 5., WHITE, 1);
            self.block(s * 193., -281., 106., 12., 9., 72., 2., DARK, 1);
        }
        self.block(0., -288., 217., 447., 2., 2., 0.8, SILVER, 1);
    }

    fn hood(&mut self) {
        // Lower, fixed smoked window with the harness visible behind it.
        // The upper rounded cover and lower window meet at the grip rail.
        let frame = 0x161b20;
        for y in [-271., 271.] {
            self.block(0., y, DECK + 4., 449., 22., 8., 3., frame, 1);
        }
        for side in [-1., 1.] {
            self.block(side * 230., 0., DECK + 4., 22., 534., 8., 3., frame, 1);
        }
        self.block(0., 0., 300., 484., 564., 254., 39., GREY, 8);
        self.block(0., 0., 426., 484., 564., 268., 39., GREY, 7);
        for side in [-1., 1.] {
            let x = side * 228.;
            self.block(x, 0., 230., 17., 526., 18., 3., DARK, 1);
            self.block(x, 0., 367., 16., 531., 21., 4., BLACK, 1);
            for y in [-253., 251.] {
                self.block(x, y, 301., 13., 25., 158., 4., frame, 1);
                self.screw(vec3(x, y, 233.), Vec3::Z, 6.);
            }
            for sign in [-1., 1.] {
                self.rod(
                    vec3(x, sign * 243., 237.),
                    vec3(x, sign * 38., 350.),
                    18.,
                    DARK,
                );
                self.rod(
                    vec3(x, sign * 178., 363.),
                    vec3(x, sign * 90., 317.),
                    13.,
                    BLACK,
                );
                self.disc(vec3(side * 236., sign * 237., 344.), Vec3::X * 4., 9., GREY);
            }
            self.block(side * 202., 254., 395., 58., 31., 31., 7., BLACK, 1);
            self.disc(vec3(side * 200., 263., 402.), Vec3::X * 69., 17., GREY);
        }
        self.block(0., -267., 346., 450., 21., 61., 5., frame, 1);
        self.block(0., -279., 371., 439., 6., 3., 1., GREY, 1);
        self.block(0., -284., 378., 196., 18., 21., 7., BLACK, 1);
        self.block(0., -293., 376., 151., 1., 3., 0.45, GREY, 1);
        self.label("AMS 3H", vec3(154., -283., 353.), 1.95, SILVER);
        self.block(0., 268., 305., 448., 15., 159., 6., DARK, 1);
    }

    fn feeder(&mut self, open: bool, j: &Job, t: f64, v: &View) {
        let (step, f, _, _) = j.at(t);
        let used = j.used(step, f);
        if !open {
            self.hood();
        }
        // The two staggered banks sit above the window and feed downward.
        self.block(0., -104., 322., 437., 220., 12., 4., BLACK, 1);
        self.block(0., 131., 349., 437., 231., 14., 4., DARK, 1);
        self.block(0., 5., 366., 438., 13., 44., 4., DARK, 1);
        self.block(0., 5., 389., 426., 7., 3., 1., LED, 2);
        for i in 0..9 {
            let (x, y, z) = if i < 5 {
                ((i as f32 - 2.) * 84., -106., 436.)
            } else {
                ((i as f32 - 6.5) * 86., 129., 464.)
            };
            let a = vec3(x, y, z);
            self.tubes.push(Item::new(
                a - Vec3::X * 29.5,
                a + Vec3::X * 29.5,
                181.,
                181.,
                j.colors[i],
                9.,
            ));
            for s in [-1., 1.] {
                let b = a + Vec3::X * 31. * s;
                self.disc(b, Vec3::X * 5., 201., DARK);
                self.disc(b + Vec3::X * 3. * s, Vec3::X * 2., 173., GREY);
                self.disc(b + Vec3::X * 5. * s, Vec3::X * 3., 67., BLACK);
                self.disc(b + Vec3::X * 7. * s, Vec3::X * 3., 43., SILVER);
                for q in 0..16 {
                    let angle = q as f32 * std::f32::consts::TAU / 16.
                        + used[i] as f32
                            / (j.filaments[i].powi(2) * std::f32::consts::FRAC_PI_4 * 90.);
                    let pt = b + vec3(s * 5., angle.sin() * 66., angle.cos() * 66.);
                    self.disc(pt, Vec3::X * 2., 18., DARK)
                }
            }
            for side in [-1., 1.] {
                self.disc(a + vec3(0., side * 59., -87.), Vec3::X * 73., 17., 0x657078);
                self.block(x + side * 36., y, z - 93., 5., 152., 19., 2., DARK, 1);
            }
            self.block(x, y, z - 105., 79., 178., 10., 4., BLACK, 0);
            self.block(x, y - 91., z - 64., 36., 21., 10., 3., GREY, 1);
            self.block(x, y - 101., z - 64., 23., 5., 4., 1., BLACK, 0);
            self.label(
                &(i + 1).to_string(),
                vec3(x - 2., y - 109., z - 81.),
                1.75,
                WHITE,
            );
            if i >= 7 {
                let heated = v.dry[i - 7] > 0;
                self.block(x, y, z - 107., 78., 182., 14., 4., BLACK, 0);
                for n in -4..=4 {
                    self.block(
                        x + 8. * n as f32,
                        y - 89.,
                        z - 106.,
                        4.,
                        13.,
                        5.,
                        1.,
                        if heated { 0xff8428 } else { GREY },
                        2,
                    )
                }
            }
            self.block(x, y - 91., z - 79., 49., 34., 32., 5., BLACK, 1);
            self.block(x, y - 109., z - 75., 22., 1., 3., 0.5, j.colors[i], 2);
            let feed = a + vec3(0., -98., -91.);
            let joint = manifold(i);
            let below = vec3(feed.x, feed.y, 310.);
            self.rod(feed, below, 4., SILVER);
            self.hose(below, joint, -8., 4., SILVER);
            self.disc(joint, Vec3::Z * 9., 8., BLACK);
        }
        self.block(0., -127., 308., 121., 17., 10., 2., DARK, 1);
    }
}
pub fn build(j: &Job, t: f64, v: &View) -> Mesh {
    let mut m = Mesh::default();
    let (i, f, p, _) = j.at(t);
    let a = j.steps[i];
    let x = p.x - 165.;
    let y = p.y - 160.;
    let z = -p.z;
    let full = v.view == 1;
    let (lock, descent) = mechanism(a, f);
    let rack = (1. - descent) * LIFT;
    let interior = matches!(v.view, 0 | 5);
    let inside = v.view == 5 && v.rack_inside;
    let exchange = j.exchange_at(i);
    let free = exchange.as_ref().is_some_and(|c| c.empty());
    if full || v.view == 6 {
        m.block(0., 0., -429., 30000., 30000., 2., 0., BLACK, 4);
    }
    if v.view == 6 {
        m.feeder(true, j, t, v);
        return m;
    }
    if v.view == 4 {
        m.block(0., 0., z - 1.3, 9000., 9000., 2., 0., BLACK, 4);
        return m;
    }
    if v.view != 5 {
        m.block(0., 0., z - 18., 360., 346., 28., 7., DARK, 1);
        m.block(0., 0., z - 4., 352., 337., 6., 2., 0x82755b, 1);
        m.block(0., 0., z - 0.6, 338., 326., 1.2, 0.5, 0x504c42, 3);
        m.block(0., -174., z - 22., 310., 3., 3., 1., LED, 2);
        m.label("330 320 325", vec3(-36., -173.3, z - 8.), 1.6, SILVER);
        for s in [-1., 1.] {
            m.block(s * 174., 0., z - 19., 12., 337., 18., 3., DARK, 1);
            m.block(s * 174., -137., z - 6., 11., 58., 6., 1., BLACK, 0);
            for sign in [-1., 1.] {
                m.screw(vec3(s * 174., -137. + sign * 19., z - 3.), Vec3::Z, 4.);
            }
            m.screw(vec3(s * 20., 169., z - 2.), Vec3::Z, 4.);
        }
    }
    if v.view == 3 {
        return m;
    }
    if full || v.view == 0 {
        m.block(0., 0., -395., 482., 553., 46., 12., BLACK, 0);
        m.block(0., 253., -121., 463., 41., 528., 12., DARK, 1);
        m.block(0., 228., -111., 364., 8., 463., 4., 0x252b32, 0);
        m.block(0., 223., -113., 284., 3., 393., 1., 0x1b2127, 0);
        m.bed_lift(z);
        for s in [-1., 1.] {
            m.block(s * 96., 220., -34., 83., 6., 191., 3., BLACK, 1);
            m.block(s * 96., 216., -34., 75., 3., 180., 1., 0x101418, 0);
            m.block(s * 221., 82., -111., 15., 286., 407., 6., DARK, 0);
            m.block(s * 212., -56., -98., 9., 23., 361., 3., BLACK, 1);
            m.block(s * 206., -56., -98., 4., 7., 342., 1., LED, 2);
            m.block(s * 214., -4., 48., 25., 469., 31., 4., BLACK, 1);
            m.block(s * 170., 222., -101., 36., 14., 436., 3., BLACK, 1);
            m.block(s * 161., 214., -90., 4., 3., 362., 1., LED, 2);
            for j in 0..24 {
                m.block(
                    s * 95.,
                    215.,
                    -113. + j as f32 * 7.,
                    68.,
                    6.,
                    2.5,
                    1.,
                    GREY,
                    0,
                )
            }
            m.block(s * 226., 101., -135., 20., 213., 454., 7., GREY, 0);
            for j in 0..16 {
                m.block(
                    s * 214.,
                    113.,
                    -192. + j as f32 * 6.,
                    7.,
                    140.,
                    3.,
                    1.,
                    BLACK,
                    0,
                )
            }
        }
    }
    // The inspection view retains the X end trucks and Y rails, too.
    if (full || interior) && !inside {
        for s in [-1., 1.] {
            for yy in [-224., 215.] {
                m.block(s * 205., yy, 54., 44., 36., 48., 6., DARK, 1);
                m.block(s * 205., yy - 18., 54., 36., 3., 39., 2., 0x383f46, 1);
                for zz in [42., 66.] {
                    m.screw(vec3(s * 206., yy - 20., zz), -Vec3::Y, 5.);
                }
                m.disc(vec3(s * 198., yy, 79.), Vec3::Z * 6., 23., BLACK);
                m.disc(vec3(s * 198., yy, 82.), Vec3::Z * 3., 14., SILVER);
            }
            m.block(s * 207., -1., 72., 10., 443., 7., 1., BLACK, 0);
            m.block(s * 205., y + 34., 50., 22., 43., 48., 5., DARK, 1);
            m.block(s * 205., y + 12., 50., 22., 4., 40., 3., GREY, 1);
            for zz in [39., 61.] {
                m.screw(vec3(s * 205., y + 9., zz), -Vec3::Y, 5.);
            }
            m.disc(vec3(s * 197., -3., 54.), Vec3::Y * 469., 11., SILVER);
            m.block(s * 211., y + 35., 48., 35., 59., 45., 5., GREY, 1);
        }
    }
    if !inside {
        m.block(0., y + 48., 49., 417., 18., 37., 3., DARK, 1);
        for zz in [36., 63.] {
            m.disc(vec3(0., y + 34., zz), Vec3::X * 411., 9., SILVER)
        }
        for n in -13..=13 {
            m.screw(vec3(n as f32 * 15., y + 36., 50.), -Vec3::Y, 3.65)
        }
        m.block(0., y + 38., 50., 405., 3., 8., 1., 0x4c5358, 1);
        m.block(0., y + 48., 69., 394., 10., 5., 1., BLACK, 0);
        m.block(0., y + 37., 43., 411., 3., 3., 1., BLACK, 1);
        if full || interior {
            m.chain(x, y, v.fast);
        }
        m.carriage(x, y, lock, v.alarm_slot.is_some());
        if !free {
            m.head(
                vec3(x, y, 0.),
                a.tool,
                true,
                j.temp(a.tool, t)[0],
                j.colors[a.tool],
                j.filaments[a.tool] > 2.,
            );
            if !interior && !full {
                m.tail(
                    a.tool,
                    rack,
                    vec3(x, y, 0.),
                    j.filaments[a.tool] > 2.,
                    v.fast,
                );
            }
        }
    }
    if full || interior {
        let opened = v.view == 5 && v.rack_open;
        for side in [-1., 1.] {
            let sx = side * 177.;
            m.block(side * 194., -224., 103., 19., 25., 114., 3., DARK, 1);
            m.block(side * 187., -225., 156., 34., 23., 14., 2., GREY, 1);
            m.block(side * 188., -225., 28., 37., 21., 13., 2., GREY, 1);
            m.screw(vec3(side * 193., -237., 156.), -Vec3::Y, 5.);
            m.screw(vec3(side * 194., -236., 28.), -Vec3::Y, 5.);
            m.disc(vec3(sx, -225., 92.), Vec3::Z * 118., 9., SILVER);
            m.disc(vec3(sx, -225., rack + 54.), Vec3::Z * 25., 16., BLACK);
            m.block(sx, -225., rack + 54., 15., 18., 17., 2., GREY, 1);
            m.screw(vec3(sx, -235., rack + 54.), -Vec3::Y, 4.);
        }
        // Common drive and coupling go under the moving top trim. The
        // shaft stroke is illustrative, not a calibrated motor ratio.
        m.disc(vec3(0., -228., rack + 115.), Vec3::X * 345., 6., 0x454f58);
        m.block(-181., -222., rack + 109., 30., 24., 23., 3., DARK, 1);
        m.disc(vec3(-158., -228., rack + 115.), Vec3::X * 19., 10., SILVER);
        let theta = descent * std::f32::consts::TAU;
        for n in [-1., 1.] {
            let axis = vec3(0., theta.cos() * n, theta.sin() * n);
            m.screw(
                vec3(-158. + n * 4., -228., rack + 115.) + axis * 5.,
                axis,
                2.3,
            );
        }
        m.block(0., -224., rack + 54., 355., 8., 8., 1.5, DARK, 1);

        m.block(0., -158., 203., 421., 12., 8., 2., 0x14191f, 0);
        for s in [-1., 1.] {
            m.block(s * 206., -158., 141., 9., 12., 131., 2., DARK, 1);
        }
        if free && !opened {
            // An under-edge indicator tracks the concealed carriage.
            m.block(x, -237., rack + 26., 18., 2., 1.6, 0.7, 0xffac49, 2);
        }
        if !opened {
            m.rack_shell(rack);
        }
        for k in 0..9 {
            let at = seat(k) + Vec3::Z * rack;
            let occupied = free || k != a.tool;
            let led = match &exchange {
                _ if v.alarm_slot == Some(k) => 0xff3942,
                Some(c) if k == c.from => 0xffaf47,
                Some(c) if k == c.to => 0x46edbb,
                _ if occupied => 0xf0f5ff,
                _ => 0x394450,
            };
            let pos = if occupied { at } else { vec3(x, y, 0.) };
            if opened {
                m.block(at.x, -224., rack + 56., 34., 11., 19., 2., BLACK, 0);
                m.block(at.x, -230., rack + 59., 25., 2., 2., 0.5, led, 2);
                m.label(
                    &(k + 1).to_string(),
                    vec3(at.x - 1., -230., rack + 56.),
                    1.,
                    WHITE,
                );
            } else {
                m.bezel(at, k, led, pos.distance(at) < 1.5);
            }
            m.cradle(at);
            let direct = j.filaments[k] > 2.;
            if occupied || (inside && pos.distance(at) < 1.5) {
                m.head(at, k, false, j.temp(k, t)[0], j.colors[k], direct);
            }
            if !inside || pos.distance(at) < 1.5 {
                m.tail(k, rack, pos, direct, v.fast);
            }
            let top = guide(k, rack);
            if opened {
                m.rod(vec3(at.x, -224., rack + 65.), top, 4., BLACK);
            }
            m.disc(top, Vec3::Z * 3., 8., BLACK);
            if v.view == 5 || (full && v.ams) {
                m.umbilical(k, top, j.colors[k], v.fast);
            }
        }
    }
    if full || v.view == 0 {
        m.upper_frame(full && v.ams, !full);
    }
    if !full {
        return m;
    }
    m.block(0., 0., -396., 493., 571., 44., 13., WHITE, 1);
    m.block(0., 0., -419., 475., 549., 16., 6., DARK, 1);
    for s in [-1., 1.] {
        m.block(s * 229., 0., -123., 34., 568., 553., 15., WHITE, 1);
        m.block(s * 206., -264., -124., 26., 41., 509., 11., WHITE, 1);
        m.block(s * 246., 4., -119., 1., 465., 465., 0.4, 0xcad0d5, 1);
        for q in 0..25 {
            m.block(
                s * 246.6,
                160.,
                -282. + q as f32 * 4.,
                1.,
                92.,
                2.,
                0.2,
                GREY,
                0,
            )
        }
        for yy in [-224., 224.] {
            m.disc(vec3(202. * s, yy, -422.), Vec3::Z * 12., 40., BLACK)
        }
    }
    for side in [-1., 1.] {
        m.block(210. * side, 0., -140., 3., 489., 455., 1., DARK, 0);
    }
    m.block(0., 273., -116., 454., 24., 538., 7., GREY, 1);
    for side in [-1., 1.] {
        m.block(193. * side, -283., -132., 12., 11., 452., 4., BLACK, 0);
        m.block(187. * side, -270., -134., 7., 11., 447., 2., DARK, 1);
        m.block(220. * side, -284., -121., 3., 2., 492., 0.6, 0x8e969a, 1);
        m.block(182. * side, -237., -136., 4., 6., 432., 1., LED, 2);
    }
    for zz in [-351., 131.] {
        m.block(0., -285., zz, 392., 12., 12., 3., BLACK, 0);
    }
    m.block(0., -256., 125., 350., 8., 5., 2., LED, 2);
    m.block(0., -257., -372., 404., 22., 12., 3., GREY, 1);
    m.block(0., -259., -361., 406., 48., 12., 4., DARK, 0);

    m.block(0., -259., -365., 443., 51., 20., 5., WHITE, 1);
    m.label("H3C", vec3(117., -288., 185.), 4., DARK);
    m.block(-112., -295., 165., 132., 25., 79., 7., BLACK, 1);
    m.block(-112., -307., 165., 116., 3., 66., 1., 0x23313c, 0);
    m.label("AXIS", vec3(-162., -309., 190.), 1.7, WHITE);
    m.label(
        &format!("{:03}", (t * 100. / j.total) as u32),
        vec3(-111., -309., 183.),
        3.,
        0x49e4aa,
    );
    for q in 0..5 {
        m.block(
            -146.,
            -309.,
            172. - q as f32 * 7.,
            32.,
            1.,
            2.,
            0.4,
            GREY,
            2,
        )
    }
    m.block(-90., -309., 148., 55., 1., 4., 0.3, DARK, 2);
    let prog = (t / j.total) as f32 * 55.;
    m.block(
        -118. + prog * 0.5,
        -310.,
        148.,
        prog.max(0.5),
        1.,
        4.,
        0.3,
        0x38dda6,
        2,
    );
    for z in [-324., 100.] {
        m.block(-190., -285., z, 13., 14., 44., 3., DARK, 1)
    }
    if v.door {
        m.block(-194., -472., -108., 6., 380., 479., 3., GREY, 6);
        for z in [-177., -77.] {
            m.block(-208., -649., z, 30., 24., 16., 5., BLACK, 1);
        }
        m.block(-223., -649., -127., 16., 19., 116., 5., DARK, 1);
        for z in [-344., 128.] {
            m.block(-194., -472., z, 8., 380., 8., 2., BLACK, 1);
        }
        for y in [-286., -659.] {
            m.block(-194., y, -108., 8., 8., 470., 2., BLACK, 1);
        }
    } else {
        m.block(0., -287., -108., 386., 6., 479., 3., GREY, 6);
        for side in [-1., 1.] {
            m.block(side * 189., -288., -108., 9., 8., 477., 2., BLACK, 1);
        }
        for zz in [-177., -77.] {
            m.block(178., -302., zz, 24., 30., 16., 5., BLACK, 1);
        }
        m.block(178., -316., -127., 19., 16., 116., 7., DARK, 1);
        m.block(178., -324., -127., 6., 1., 89., 0.4, 0x54595e, 1);
    }
    if v.ams {
        m.feeder(false, j, t, v)
    }
    m
}
#[cfg(test)]
mod rack_tests {
    use super::*;
    #[test]
    fn lift_and_harness_fit_below_the_ams_spool_tray() {
        for travel in 0..=LIFT as usize {
            for k in 0..9 {
                let top = guide(k, travel as f32);
                assert!(top.z + 4.5 < DECK - 8.);
                for i in 0..=128 {
                    let p = cable_point(top, manifold(k), i as f32 / 128.);
                    if (p.z - DECK).abs() <= 5. {
                        assert!((p.x - top.x).abs() < 0.001 && (p.y - top.y).abs() < 0.001);
                    }
                    assert!(p.z + 4.5 < 316. && p.y - 4.5 > -246. && p.x.abs() + 4.5 < 191.);
                }
            }
        }
    }

    #[test]
    fn door_and_ams_covers_stay_in_place_through_all_nine_phases() {
        let j = Job::simulation(
            "M109 S210\nG0 X20 Y20 Z0.2\nG1 X40 E1 F1200\nT1",
            &Default::default(),
        )
        .unwrap();
        let start = j.steps[j.swaps[0]].start;
        for i in 0..=60 {
            let t = start + i as f64 * 0.1;
            for ams in [true, false] {
                let v = View {
                    view: 1,
                    ams,
                    ..Default::default()
                };
                let m = build(&j, t, &v);
                assert_eq!(m.glass.len(), if ams { 3 } else { 1 });
                if !ams {
                    assert!(m.tubes.iter().all(|tube| tube.top_bound() <= DECK + 5.));
                }
            }
        }
    }

    #[test]
    fn bed_and_direct_feed_layout() {
        let p = crate::generate::Profile::default();
        assert_eq!(Z_PAIRS.iter().filter(|(_, y, _, _)| *y > 0.).count(), 1);
        assert_eq!(Z_PAIRS.iter().filter(|(_, y, _, _)| *y < 0.).count(), 2);
        for k in 0..9 {
            let s = seat(k);
            let standard = inlet(s, false);
            assert_eq!(inlet(s, p.filament(k) > 2.) != standard, k == 7);
            let nine = crate::generate::Profile {
                nine: true,
                ..p.clone()
            };
            assert_eq!(inlet(s, nine.filament(k) > 2.), standard);
        }
    }

    #[test]
    fn nine_continuous_guides_clear_the_lift_and_each_other() {
        for travel in 0..=LIFT as usize {
            let z = travel as f32;
            for k in 0..9 {
                let a = guide(k, z);
                let b = manifold(k);
                assert_eq!(cable_point(a, b, 0.), a);
                assert_eq!(cable_point(a, b, 1.), b);
                for step in 0..=64 {
                    let t = step as f32 / 64.;
                    let p = cable_point(a, b, t);
                    assert!(p.is_finite() && p.z >= a.z - 0.001);
                    // Check the full collar diameter at corresponding stations.
                    if k > 0 {
                        let other = cable_point(guide(k - 1, z), manifold(k - 1), t);
                        assert!(p.x - other.x >= 11.99);
                    }
                }
            }
        }
    }
}
