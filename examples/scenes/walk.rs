//! A rainy square at night, and people who walk across it.
//!
//! Feet come first: each stays where it was put until it lifts off again, so nobody slides. The hips ride
//! above them, and knees bend to fit.
use super::*;

/// The layer after those of the rain: all plain colours, in a grid.
const DYES: u32 = HALO + 7;
/// One head for each colour of skin, and then the first with its eyes shut.
pub(super) const HEADS: u32 = DYES + 1;
/// One coat for each of its colours.
const COATS: u32 = HEADS + SKIN.len() as u32 + 1;

/// Lamps light the texture and not the tint, so colours have to be in there.
const COLORS: [Vec3; 16] = [
    v(0.98, 0.76, 0.12), v(0.20, 0.30, 0.52), v(0.66, 0.16, 0.36), v(0.24, 0.55, 0.36), // coats
    v(0.92, 0.68, 0.54), v(0.48, 0.31, 0.23), v(0.76, 0.55, 0.40), // skin
    v(0.20, 0.26, 0.44), v(0.17, 0.17, 0.20), v(0.42, 0.36, 0.28), // trousers
    v(0.62, 0.16, 0.12), v(0.75, 0.75, 0.78), v(0.13, 0.12, 0.13), // shoes
    v(0.86, 0.10, 0.14), v(0.12, 0.62, 0.72), v(0.85, 0.84, 0.80), // umbrellas and soles
];
const COAT: [usize; 4] = [0, 1, 2, 3];
const SKIN: [usize; 3] = [4, 5, 6];

pub fn textures() -> Vec<Vec<u8>> {
    let paint = |f: &dyn Fn(i32, i32) -> Vec3| -> Vec<u8> {
        (0..TEX_SIZE * TEX_SIZE).flat_map(|i| {
            let c = f((i % TEX_SIZE) as i32, (i / TEX_SIZE) as i32) * 255.0;
            [c.x as u8, c.y as u8, c.z as u8, 255]
        }).collect()
    };
    let grain = |x: i32, y: i32, size: i32| random((x / size + y / size * 131) as u32);
    // Once around the head, with the nose in the middle. The top of the picture is the top of the head.
    let head = |skin: Vec3, open: bool| paint(&|x, y| {
        let (dx, side) = ((x - 64).abs(), if x < 64 { -1 } else { 1 });
        let skin = skin * (0.97 + 0.05 * grain(x, y, 4) - 0.006 * (dx - 14).max(0) as f32);
        let hair = v(0.20, 0.13, 0.10) * (0.8 + 0.4 * grain(x, y / 6, 2));
        if y < 34 + (dx / 5) + (grain(x, 0, 5) * 5.0) as i32 || dx > 34 {
            return hair;
        }
        match (dx, y) {
            (6..=16, 50..=52) => hair,
            (7..=15, 58..=65) if open => match (dx * side + 100, y) {
                _ if (dx - 11).abs() <= 2 && y >= 59 => v(0.10, 0.09, 0.12),
                _ => v(0.95, 0.95, 0.97),
            },
            (6..=16, 57) => skin * 0.45,
            (7..=15, 63..=64) if !open => skin * 0.4,
            (0..=3, 72..=77) => skin * if y > 75 { 0.66 } else { 0.92 },
            (0..=8, 88..=90) => v(0.62, 0.30, 0.28),
            (0..=6, 91..=92) => skin * 0.8,
            (14..=24, 74..=84) => skin * v(1.0, 0.88, 0.86),
            _ => skin,
        }
    });
    let coat = |color: Vec3| paint(&|x, y| {
        let dx = (x - 64).abs();
        let fold = 0.06 * ((x as f32 * 0.23 + (y as f32 * 0.05).sin() * 2.0).sin());
        let shade = match (dx, y) {
            (0, _) => 0.45,
            (1..=3, _) => 0.8,
            (5..=6, _) if y % 24 < 3 => 0.5,
            (14..=34, 78..=80) => 0.55,
            (14 | 34, 81..=100) => 0.7,
            (_, 122..) => 0.65,
            _ => 0.88 + fold,
        };
        color * (shade + 0.08 - 0.05 * grain(x, y, 2))
    });
    let dyes = paint(&|x, y| {
        let color = COLORS.get((x / 32 + y / 32 * 4) as usize).copied().unwrap_or(ONE);
        color * (0.9 + 0.1 * grain(x, y, 1) - if (x + y) % 4 == 0 { 0.05 } else { 0.0 })
    });
    let mut all = vec![dyes];
    all.extend(SKIN.map(|c| head(COLORS[c], true)));
    all.push(head(COLORS[SKIN[0]], false));
    all.extend(COAT.map(|c| coat(COLORS[c])));
    all
}

/// Gives what was built since `from` a plain colour.
pub(super) fn dye(b: &mut Builder, from: usize, color: usize) {
    for p in &mut b.out[from..] {
        let at = |uv: f32, cell: usize| (cell as f32 + 0.15 + 0.7 * uv.rem_euclid(1.0)) / 4.0;
        (p.uv, p.tex) = ([at(p.uv[0], color % 4), at(p.uv[1], color / 4)], DYES);
    }
}

/// How someone looks. The first two count from the start of `COAT` and `SKIN`, the others are from `COLORS`.
#[derive(Clone, Copy)]
pub struct Look {
    pub coat: usize,
    pub skin: usize,
    pub trousers: usize,
    pub shoes: usize,
    /// A hood, or else an umbrella in this colour.
    pub umbrella: Option<usize>,
    /// Metres.
    pub height: f32,
}

/// Where a path is after so many metres, and which way it goes there.
pub type Path<'a> = &'a dyn Fn(f32) -> (Vec3, Vec3);

/// Length of a step in metres, for someone 1.78 m tall.
pub const STEP: f32 = 0.65;
pub(super) const THIGH: f32 = 0.44;
pub(super) const SHIN: f32 = 0.43;
/// How far the hips can be from the ankle.
pub const LEG: f32 = THIGH + SHIN;
/// The ankle is this far above the sole.
pub(super) const ANKLE: f32 = 0.085;
/// How much of a step the feet are on the ground before and after the hips pass them. Above a half, both feet
/// are down for a moment, which makes it walking and not running.
const DOWN: f32 = 0.6;

/// A foot: how far along the path its ankle is, how high, and how far the toes point up.
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub along: f32,
    pub high: f32,
    pub pitch: f32,
    /// Flat on the ground.
    pub planted: bool,
}

/// `side` is 0 or 1. `steps` is the distance walked, in steps.
pub fn foot(side: u32, steps: f32) -> Foot {
    // Rolls over the heel first and over the ball of the foot in the end. `u` goes from 0 to 1 on the ground.
    let ground = |k: f32, u: f32| {
        let (pivot, pitch) = if u < 0.16 {
            (-0.06, 0.38 * (1.0 - u / 0.16))
        } else if u > 0.55 {
            (0.12, -0.95 * ((u - 0.55) / 0.45).powi(2))
        } else {
            (0.0, 0.0)
        };
        let (sin, cos) = pitch.sin_cos();
        Foot {
            along: k * STEP + pivot - pivot * cos - ANKLE * sin,
            high: ANKLE * cos - pivot * sin,
            pitch,
            planted: pitch == 0.0,
        }
    };
    // The step of this foot that began last.
    let k = ((steps + DOWN - side as f32) / 2.0).floor() * 2.0 + side as f32;
    let u = (steps - (k - DOWN)) / (2.0 * DOWN);
    if u <= 1.0 {
        return ground(k, u);
    }
    let (a, b) = (ground(k, 1.0), ground(k + 2.0, 0.0));
    let w = (steps - (k + DOWN)) / (2.0 - 2.0 * DOWN);
    let ease = w * w * (3.0 - 2.0 * w);
    let mix = |a: f32, b: f32, w: f32| a + (b - a) * w;
    Foot { along: mix(a.along, b.along, ease), high: mix(a.high, b.high, ease) + 0.035 * (w * std::f32::consts::PI).sin(), pitch: mix(a.pitch, b.pitch, ease), planted: false }
}

/// Height of the hips over the ground. They are highest over the standing leg.
pub fn hips(steps: f32) -> f32 {
    0.895 + 0.025 * (steps * TAU).cos()
}

/// Where a joint between two bones goes, bent towards `to`.
pub(super) fn joint(a: Vec3, b: Vec3, first: f32, second: f32, to: Vec3) -> Vec3 {
    let far = a.distance(b).clamp(0.05, (first + second) * 0.999);
    let dir = (b - a).normalize();
    let along = (first * first - second * second + far * far) / (2.0 * far);
    let out = (first * first - along * along).max(0.0).sqrt();
    a + dir * along + (to - dir * to.dot(dir)).normalize() * out
}

/// A skin around rings from low to high: height, how far forward, half the width and half the depth. The
/// texture goes around once, with its middle in front. `gap` leaves out sides in front. With a negative width,
/// it is seen from the inside.
pub(super) fn loft(b: &mut Builder, m: &Mat4, rings: &[(f32, f32, f32, f32)], sides: usize, gap: usize, tex: u32, tint: Vec3) {
    let low = rings[0].0;
    let high = rings[rings.len() - 1].0;
    let at = |r: (f32, f32, f32, f32), i: usize| {
        let (sin, cos) = (i as f32 / sides as f32 * TAU).sin_cos();
        v(sin * r.2, r.0, cos * r.3 - r.1)
    };
    for w in rings.windows(2) {
        let t = |r: (f32, f32, f32, f32)| 0.99 - 0.98 * (r.0 - low) / (high - low);
        for i in 0..sides {
            if (2 * i + 1).abs_diff(sides) < gap {
                continue;
            }
            let u = |i: usize| i as f32 / sides as f32;
            let pts = [at(w[0], i), at(w[0], i + 1), at(w[1], i + 1), at(w[1], i)];
            let uvs = [Vec2::new(u(i), t(w[0])), Vec2::new(u(i + 1), t(w[0])), Vec2::new(u(i + 1), t(w[1])), Vec2::new(u(i), t(w[1]))];
            // A ring without size is a point, which makes triangles.
            if w[0].2.abs() < 1e-4 {
                b.face(m, &[pts[0], pts[2], pts[3]], &[uvs[0], uvs[2], uvs[3]], tex, tint);
            } else if w[1].2.abs() < 1e-4 {
                b.face(m, &pts[..3], &uvs[..3], tex, tint);
            } else {
                b.face(m, &pts, &uvs, tex, tint);
            }
        }
    }
}

/// An arm or a leg between two joints, `from` and `to` being half as thick as the limb is there.
pub(super) fn limb(b: &mut Builder, a: Vec3, z: Vec3, from: f32, to: f32, right: Vec3, color: usize) {
    let start = b.out.len();
    let up = (a - z).normalize();
    let back = right.cross(up).normalize();
    let m = Mat4::from_cols(up.cross(back).extend(0.0), up.extend(0.0), back.extend(0.0), z.extend(1.0));
    let long = a.distance(z);
    let rings = [(-to * 0.8, 0.0, 0.0, 0.0), (-to * 0.45, 0.0, to * 0.8, to * 0.8), (to * 0.2, 0.0, to, to), (long * 0.6, 0.0, from * 0.98, from * 1.04), (long, 0.0, from, from), (long + from * 0.5, 0.0, from * 0.72, from * 0.72), (long + from * 0.8, 0.0, 0.0, 0.0)];
    loft(b, &m, &rings, 8, 0, WHITE, ONE);
    dye(b, start, color);
}

/// Someone who has walked `walked` metres along `path`.
pub fn person(s: &mut Scene, look: &Look, path: Path, walked: f32, time: f32) {
    let size = look.height / 1.78;
    let steps = walked / size / STEP;
    let wave = |shift: f32| ((steps + shift) * TAU / 2.0).cos();
    let right_of = |dir: Vec3| dir.cross(Vec3::Y);
    let (middle, dir) = path(walked);
    let right = right_of(dir);
    let mut b = s.moving(0);
    b.density = 1.0;
    // In world space, from metres to the right, up and ahead of the body.
    let place = |x: f32, y: f32, z: f32| middle + (right * x + Vec3::Y * y + dir * z) * size;

    // The body leans over the foot that stands. Side 0 is the left foot, down at even steps.
    let sway = -0.022 * wave(0.0);
    let hip = hips(steps);
    let turn = 0.10 * wave(0.5);
    for side in 0..2 {
        let out = if side == 0 { -1.0 } else { 1.0 };
        let f = foot(side, steps);
        let (on, way) = path(f.along * size);
        // Toes point out a little.
        let toes = (way + right_of(way) * out * 0.12).normalize();
        let ankle = on + (right_of(way) * out * 0.075 + Vec3::Y * f.high) * size;
        let top = place(sway + out * 0.095, hip + out * sway * 0.6, -out * turn * 0.095 * 2.0);
        let knee = joint(top, ankle, THIGH * size, SHIN * size, dir + right * out * 0.12);
        limb(&mut b, top, knee, 0.088 * size, 0.062 * size, right, look.trousers);
        limb(&mut b, knee, ankle, 0.064 * size, 0.050 * size, right, look.trousers);
        let flat = right_of(toes);
        let ahead = toes * f.pitch.cos() + Vec3::Y * f.pitch.sin();
        let up = flat.cross(ahead);
        let m = Mat4::from_cols((flat * size).extend(0.0), (up * size).extend(0.0), (-ahead * size).extend(0.0), ankle.extend(1.0));
        // Toe cap, heel and sole.
        let start = b.out.len();
        b.taper(&m, v(0.0, -0.035, -0.055), v(0.098, 0.075, 0.23), Vec2::new(0.78, 0.55), WHITE, ONE);
        b.cube(&m, v(0.0, 0.01, 0.015), v(0.092, 0.075, 0.10), WHITE, ONE);
        dye(&mut b, start, look.shoes);
        let start = b.out.len();
        b.taper(&m, v(0.0, -0.074, -0.055), v(0.108, 0.022, 0.25), Vec2::new(0.8, 1.0), WHITE, ONE);
        dye(&mut b, start, 15);
    }

    // Chest and shoulders turn against the hips.
    let twist = -0.13 * wave(0.5);
    let body = Mat4::from_cols((right * size).extend(0.0), (Vec3::Y * size).extend(0.0), (-dir * size).extend(0.0), place(sway, hip, 0.0).extend(1.0));
    let chest = body * Mat4::from_rotation_y(twist) * Mat4::from_rotation_x(-0.045) * Mat4::from_rotation_z(sway * 1.2);
    // The hem swings with the thighs.
    let swing = wave(0.5).abs();
    let coat = [
        (-0.21, 0.0, 0.215, 0.165 + 0.055 * swing), (-0.06, 0.0, 0.196, 0.150 + 0.018 * swing), (0.12, 0.0, 0.165, 0.125), (0.32, 0.01, 0.195, 0.135),
        (0.44, 0.0, 0.200, 0.122), (0.505, -0.005, 0.145, 0.098), (0.545, 0.0, 0.088, 0.088), (0.585, 0.005, 0.080, 0.084),
    ];
    loft(&mut b, &chest, &coat, 12, 0, COATS + look.coat as u32, ONE);
    for out in [-1.0, 1.0] {
        let shoulder = chest.transform_point3(v(out * 0.192, 0.425, 0.0));
        // Each arm goes ahead with the other side's leg.
        let forward = -out * wave(0.5);
        let holds = look.umbrella.is_some() && out > 0.0;
        let (lift, bend) = if holds { (0.55, 1.75) } else { (0.05 + 0.38 * forward, 0.26 + 0.24 * forward.max(0.0)) };
        let hang = |a: f32| (-Vec3::Y * a.cos() + dir * a.sin() + right * out * 0.10).normalize() * size;
        let elbow = shoulder + hang(lift) * 0.29;
        let hand = elbow + hang(lift + bend) * 0.25;
        limb(&mut b, shoulder, elbow, 0.064 * size, 0.052 * size, right, COAT[look.coat]);
        limb(&mut b, elbow, hand, 0.054 * size, 0.047 * size, right, COAT[look.coat]);
        limb(&mut b, hand, hand + hang(lift + bend + 0.15) * 0.10, 0.034 * size, 0.026 * size, right, SKIN[look.skin]);
        if let (true, Some(color)) = (holds, look.umbrella) {
            let m = body * Mat4::from_translation(body.inverse().transform_point3(hand)) * Mat4::from_rotation_x(0.10);
            let start = b.out.len();
            b.cube(&m, v(0.0, 0.36, 0.0), v(0.018, 0.95, 0.018), WHITE, ONE);
            dye(&mut b, start, 12);
            let start = b.out.len();
            let shell = [(0.62, 0.0, 0.56, 0.56), (0.74, 0.0, 0.42, 0.42), (0.82, 0.0, 0.20, 0.20), (0.85, 0.0, 0.0, 0.0)];
            loft(&mut b, &m, &shell, 8, 0, WHITE, ONE);
            // Seen from below as well.
            let inside = [(0.62, 0.0, 0.0, 0.0), (0.621, 0.0, 0.56, 0.56)];
            loft(&mut b, &m, &inside, 8, 0, WHITE, ONE);
            dye(&mut b, start, color);
        }
    }

    // The head stays level and looks around a little.
    let around = 0.30 * (time * 0.55 + look.height * 40.0).sin().powi(3);
    let head = body * Mat4::from_translation(v(sway * -0.5, 0.585, -0.02)) * Mat4::from_rotation_y(around) * Mat4::from_rotation_x(-0.03 + 0.015 * (steps * TAU).sin());
    limb(&mut b, head.transform_point3(v(0.0, 0.03, 0.0)), chest.transform_point3(v(0.0, 0.5, 0.0)), 0.058 * size, 0.060 * size, right, SKIN[look.skin]);
    let shape = [
        (-0.02, 0.012, 0.0, 0.0), (0.0, 0.022, 0.046, 0.050), (0.035, 0.012, 0.070, 0.082), (0.10, 0.004, 0.084, 0.098),
        (0.165, 0.0, 0.086, 0.100), (0.215, -0.004, 0.068, 0.080), (0.24, -0.005, 0.0, 0.0),
    ];
    let shut = look.skin == 0 && (time * 0.9 + look.height * 9.0).fract() < 0.06 && random((time * 0.9 + look.height * 9.0) as u32) > 0.3;
    loft(&mut b, &head, &shape, 16, 0, HEADS + if shut { SKIN.len() } else { look.skin } as u32, ONE);
    // A nose, and ears if they show.
    let start = b.out.len();
    b.taper(&head, v(0.0, 0.092, -0.108), v(0.022, 0.034, 0.022), Vec2::new(0.7, 0.4), WHITE, ONE);
    dye(&mut b, start, SKIN[look.skin]);
    if look.umbrella.is_none() {
        let start = b.out.len();
        let hood = [
            (-0.075, -0.01, 0.125, 0.115), (0.02, -0.018, 0.120, 0.128), (0.12, -0.016, 0.122, 0.136), (0.19, -0.014, 0.110, 0.130),
            (0.250, -0.014, 0.078, 0.098), (0.28, -0.03, 0.0, 0.0),
        ];
        loft(&mut b, &head, &hood[..4], 16, 5, WHITE, ONE);
        loft(&mut b, &head, &hood[3..], 16, 0, WHITE, ONE);
        dye(&mut b, start, COAT[look.coat]);
        let start = b.out.len();
        loft(&mut b, &head, &hood.map(|r| (r.0, r.1, -0.97 * r.2, 0.97 * r.3)), 16, 5, WHITE, Vec3::splat(0.5));
        dye(&mut b, start, 12);
        // Its rim, from the chin over the forehead and back.
        let rim = [v(0.0, -0.045, -0.092), v(0.064, -0.02, -0.092), v(0.080, 0.07, -0.104), v(0.074, 0.165, -0.108), v(0.0, 0.200, -0.112)];
        for w in rim.windows(2) {
            for out in [-1.0, 1.0] {
                let at = |p: Vec3| head.transform_point3(p * v(out, 1.0, 1.0));
                limb(&mut b, at(w[1]), at(w[0]), 0.017 * size, 0.017 * size, dir, COAT[look.coat]);
            }
        }
    } else {
        let start = b.out.len();
        for out in [-1.0, 1.0] {
            b.cube(&head, v(out * 0.088, 0.105, 0.005), v(0.014, 0.045, 0.028), WHITE, ONE);
        }
        dye(&mut b, start, SKIN[look.skin]);
    }
}

/// Metres per second.
pub const SPEED: f32 = 1.35;
/// Half the straight part of the way, and the radius of its ends.
pub const HALF: f32 = 9.0;
const BEND: f32 = 6.0;

/// Once around the square, `out` metres outside of the middle lane.
pub fn way(along: f32, out: f32) -> (Vec3, Vec3) {
    let r = BEND + out;
    let arc = r * TAU / 2.0;
    let side = 2.0 * HALF + arc;
    let along = along.rem_euclid(2.0 * side);
    // The second half is the first one, turned around.
    let (d, flip) = if along < side { (along, 1.0) } else { (along - side, -1.0) };
    let (at, dir) = if d < 2.0 * HALF {
        (v(r, 0.0, HALF - d), v(0.0, 0.0, -1.0))
    } else {
        let (sin, cos) = ((d - 2.0 * HALF) / r).sin_cos();
        (v(cos * r, 0.0, -HALF - sin * r), v(-sin, 0.0, -cos))
    };
    (v(at.x * flip, 0.0, at.z * flip), dir * flip)
}

/// A camera that walks along: position and direction.
pub fn follow(time: f32) -> (Vec3, Vec3) {
    // Averaged, so that it glides through the bends.
    let (mut at, mut dir) = (Vec3::ZERO, Vec3::ZERO);
    for i in -4..=4 {
        let (p, d) = way(time * SPEED + i as f32 * 0.35, 0.0);
        (at, dir) = (at + p / 9.0, dir + d);
    }
    let dir = dir.normalize();
    let inside = -dir.cross(Vec3::Y);
    let a = 1.25 + 1.05 * (time * 0.21 + 2.4).cos();
    let far = 2.7 + 0.6 * (time * 0.13).sin();
    let eye = at + (dir * a.cos() + inside * a.sin()) * far + Vec3::Y * (1.35 + 0.35 * (time * 0.17).sin());
    (eye, (at + Vec3::Y * 1.02 - eye).normalize())
}

pub fn draw(shot: &Shot) -> Scene {
    let mut s = Scene::new(shot, 0.95, night(), v(0.014, 0.018, 0.040), 60.0);
    s.block(v(0.0, -0.1, 0.0), v(90.0, 0.2, 90.0), STONE | MIRROR, Vec3::splat(0.55));
    // Houses on all four sides.
    for side in 0..4u32 {
        let turn = Mat4::from_rotation_y(side as f32 * FRAC_PI_2);
        let far = if side % 2 == 0 { 25.0 } else { 17.0 };
        for house in 0..7u32 {
            let n = 500 + side * 16 + house;
            let high = 7.0 + (random(n) * 4.0).floor() * 1.6;
            let x = house as f32 * 7.4 - 22.2;
            if s.moving_only {
                continue;
            }
            let mut b = s.build(0);
            b.cube(&turn, v(x, high / 2.0, -far - 2.0), v(7.0, high, 4.0), BRICK, Vec3::splat(0.55 + 0.5 * random(n + 40)));
            b.cube(&turn, v(x, high + 0.12, -far - 1.9), v(7.2, 0.24, 4.4), STONE, Vec3::splat(0.5));
            for floor in 1..(high / 2.2) as u32 {
                for window in 0..3 {
                    let k = n * 64 + floor * 8 + window;
                    let lit = random(k) > 0.6;
                    let color = if lit { v(1.4, 0.9, 0.4) } else { v(0.02, 0.03, 0.06) };
                    let at = v(x - 2.2 + window as f32 * 2.2, 1.7 + floor as f32 * 2.1, -far + 0.01);
                    s.build(EMISSIVE).cube(&turn, at, v(0.9, 1.2, 0.06), WHITE, color);
                }
            }
            // A shop at the bottom.
            let glow = [v(1.3, 0.75, 0.3), v(0.3, 0.9, 1.3), v(1.3, 0.3, 0.8), v(0.5, 1.2, 0.5)][(random(n + 80) * 4.0) as usize];
            s.build(EMISSIVE).cube(&turn, v(x, 1.25, -far + 0.02), v(4.6, 1.7, 0.06), WHITE, glow * 0.42);
            // Bars in the window, a sill, and things for sale.
            let mut b = s.build(0);
            for bar in -2..=2 {
                b.cube(&turn, v(x + bar as f32 * 1.15, 1.3, -far + 0.08), v(0.09, 1.9, 0.08), PLANKS, Vec3::splat(0.35));
            }
            b.cube(&turn, v(x, 0.36, -far + 0.12), v(4.9, 0.12, 0.24), STONE, Vec3::splat(0.6));
            for ware in 0..8u32 {
                let k = n * 16 + ware + 9000;
                let (wide, high) = (0.18 + 0.22 * random(k), 0.2 + 0.7 * random(k + 5000));
                b.cube(&turn, v(x - 2.0 + ware as f32 * 0.57, 0.42 + high / 2.0, -far + 0.07), v(wide, high, 0.05), PLANKS, Vec3::splat(0.12 + 0.3 * random(k + 7000)));
            }
            s.build(EMISSIVE).cube(&turn, v(x, 2.62, -far + 0.12), v(5.2, 0.16, 0.10), WHITE, glow * 1.3);
        }
    }
    // Lamps along the way.
    for i in 0..10 {
        let whole = 4.0 * HALF + BEND * TAU;
        let (p, dir) = way((i as f32 + 0.4) * whole / 10.0, 0.0);
        let out = dir.cross(Vec3::Y);
        let foot = p + out * 1.9;
        s.column(foot, 0.06, 3.5, STONE, Vec3::splat(0.25));
        s.block(foot + v(0.0, 3.62, 0.0), v(0.34, 0.30, 0.34), WHITE | EMISSIVE, v(2.0, 1.45, 0.75));
        s.block(foot + v(0.0, 3.82, 0.0), v(0.46, 0.08, 0.46), STONE, Vec3::splat(0.25));
        let light = foot - out * 0.35 + v(0.0, 3.3, 0.0);
        s.frame.globals.add_light(light, 7.5, v(1.7, 1.08, 0.5));
        s.halo(foot + v(0.0, 3.6, 0.0), 1.1, v(0.42, 0.27, 0.12));
    }
    // Neon colours from the shops reach the square.
    for (at, color) in [(v(13.0, 3.0, -8.0), v(0.9, 0.15, 0.7)), (v(-13.0, 3.0, 7.0), v(0.1, 0.7, 1.2)), (v(3.0, 3.0, -20.0), v(0.1, 0.8, 1.1)), (v(-3.0, 3.0, 20.0), v(1.0, 0.2, 0.6))] {
        s.frame.globals.add_light(at, 13.0, color);
    }
    // A basin with light in it, and benches.
    let ring = [(0.0, 2.1), (0.5, 2.1), (0.5, 1.75), (0.38, 1.75), (0.38, 0.0)];
    if !s.moving_only {
        let stand = Mat4::from_rotation_x(-FRAC_PI_2);
        let mut b = s.build(0);
        b.density = 3.0;
        b.turned(&stand, Vec2::ZERO, &ring[..4], 20, STONE, Vec3::splat(0.8));
        s.build(EMISSIVE).turned(&stand, Vec2::ZERO, &ring[3..], 20, WHITE, v(0.05, 0.42, 0.55));
    }
    s.lamp(v(0.0, 1.0, 0.0), 6.5, v(0.15, 0.95, 1.2));
    for i in 0..70u32 {
        // Drops of the fountain.
        let age = (s.time * 0.75 + random(i)).fract() * 1.25;
        let a = random(i + 200) * TAU;
        let at = v(a.cos() * age * 0.9, 0.4 + 3.6 * age - 3.3 * age * age, a.sin() * age * 0.9);
        if at.y > 0.38 {
            s.halo(at, 0.05, v(0.25, 0.8, 0.9));
        }
    }
    for (x, z) in [(3.4, 6.5), (-3.4, -6.5)] {
        s.block(v(x, 0.45, z), v(0.5, 0.07, 2.0), PLANKS, ONE);
        s.block(v(x - x.signum() * 0.24, 0.75, z), v(0.06, 0.4, 2.0), PLANKS, ONE);
        for end in [-0.8, 0.8] {
            s.block(v(x, 0.21, z + end), v(0.42, 0.42, 0.08), STONE, Vec3::splat(0.4));
        }
    }

    let t = s.time;
    let first = Look { coat: 0, skin: 0, trousers: 7, shoes: 10, umbrella: None, height: 1.74 };
    // So that nobody has to look for them in the dark.
    let (at, dir) = way(t * SPEED + 0.9, 0.0);
    s.frame.globals.add_light(at - dir.cross(Vec3::Y) * 1.6 + Vec3::Y * 2.0, 3.6, v(0.75, 0.68, 0.62));
    person(&mut s, &first, &|d| way(d, 0.0), t * SPEED, t);
    // The others go the other way round, further out.
    let others = [
        (Look { coat: 1, skin: 1, trousers: 8, shoes: 12, umbrella: Some(13), height: 1.86 }, 3.4, 1.22, 12.0),
        (Look { coat: 2, skin: 2, trousers: 8, shoes: 11, umbrella: Some(14), height: 1.66 }, 4.2, 1.10, 34.0),
        (Look { coat: 3, skin: 0, trousers: 9, shoes: 12, umbrella: None, height: 1.80 }, 3.6, 1.40, 56.0),
    ];
    for (look, out, speed, ahead) in others {
        let back = move |d: f32| { let (p, dir) = way(-d, out); (p, -dir) };
        person(&mut s, &look, &back, ahead + t * speed, t);
    }

    // Rain, in a box that repeats around the camera.
    for i in 0..340u32 {
        let area = 16.0;
        let near = |p: f32, eye: f32| eye + (p - eye).rem_euclid(area) - area / 2.0;
        let fall = 9.0 + random(i + 900) * 3.0;
        let (x, z) = (near(random(i) * area, s.eye.x), near(random(i + 300) * area, s.eye.z));
        let y = (random(i + 600) * 9.0 - t * fall).rem_euclid(9.0);
        let at = v(x, y, z);
        beam(&mut s.frame.add, s.eye, at, at + v(0.02, 0.38, 0.0), 0.006, WHITE | GLOWING, v(0.30, 0.38, 0.5).extend(0.35));
    }
    let g = &mut s.frame.globals;
    g.set_mirror(Vec3::ZERO, Vec3::Y, 0.75);
    g.set_puddles(0.85, 0.7);
    g.set_shading(0.8, 0.45, 26.0);
    g.set_bloom(0.8, 0.55);
    s
}
