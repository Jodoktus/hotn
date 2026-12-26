//! A city at night, with a flight through it that takes `LOOP` seconds and then starts over.
//!
//! Streets run every `PITCH` metres in both directions, along x = 0 and z = 0 and so on. The block (i, j) lies
//! between the streets i and i + 1, and j and j + 1. Row `RIVER` is water.
use super::*;
use hotn::font::{glyph, FONT, GLYPH_H, GLYPH_W};
use hotn::gfx::GLOW;
use std::sync::OnceLock;

const PITCH: f32 = 48.0;
/// Blocks run from -REACH to REACH - 1.
const REACH: i32 = 8;
const EDGE: f32 = REACH as f32 * PITCH;
/// From the middle of a street to the kerb, and to the houses.
const KERB: f32 = 8.0;
const HOUSES: f32 = 10.0;
const RIVER: i32 = -3;
const PARKS: [(i32, i32); 3] = [(-2, 1), (2, -2), (4, 2)];
/// How high the trains run, on the street x = 0.
const RAIL: f32 = 11.0;

const OFFICE: u32 = HALO + 1;
const HOME: u32 = HALO + 2;
const GLASS: u32 = HALO + 3;
const SHOP: u32 = HALO + 4;
const ROAD: u32 = HALO + 5;

const PINK: Vec3 = v(2.0, 0.15, 0.9);
const CYAN: Vec3 = v(0.1, 1.3, 2.0);
const AMBER: Vec3 = v(2.0, 0.9, 0.15);
const GREEN: Vec3 = v(0.25, 2.0, 0.6);
const VIOLET: Vec3 = v(0.9, 0.3, 2.0);
const LAMP: Vec3 = v(1.7, 1.0, 0.42);

pub fn textures() -> Vec<Vec<u8>> {
    let paint = |f: &dyn Fn(u32, u32) -> (Vec3, bool)| -> Vec<u8> {
        let size = TEX_SIZE as u32;
        (0..size * size).flat_map(|i| {
            let (c, lit) = f(i % size, i / size);
            // With the flag `GLOW`, alpha says what shines by itself.
            [(c.x * 255.0) as u8, (c.y * 255.0) as u8, (c.z * 255.0) as u8, if lit { 255 } else { 0 }]
        }).collect()
    };
    let warm = |n: u32| v(1.0, 0.72, 0.34).lerp(v(1.0, 0.88, 0.62), random(n)) * (0.55 + 0.45 * random(n + 5));
    let cool = |n: u32| v(0.62, 0.82, 1.0).lerp(v(1.0, 0.95, 0.8), random(n)) * (0.4 + 0.4 * random(n + 5));
    let dark = v(0.10, 0.13, 0.20);
    // Eight by eight windows. In offices, whole floors work late.
    let office = paint(&|x, y| {
        let (n, floor) = (x / 16 + y / 16 * 8 + 300, y / 16);
        if !(2..14).contains(&(x % 16)) || !(4..13).contains(&(y % 16)) {
            return (v(0.42, 0.42, 0.48), false);
        }
        let lit = random(n) < if random(floor + 900) > 0.7 { 0.85 } else { 0.2 };
        (if lit { cool(n + 100) } else { dark }, lit)
    });
    let home = paint(&|x, y| {
        let n = x / 16 + y / 16 * 8 + 500;
        if !(5..12).contains(&(x % 16)) || !(4..13).contains(&(y % 16)) {
            return (v(0.50, 0.34, 0.30) * if y % 16 == 15 { 0.7 } else { 1.0 }, false);
        }
        let lit = random(n) < 0.36;
        // A window bar.
        (if lit { warm(n + 100) * if x % 16 == 8 { 0.4 } else { 1.0 } } else { dark }, lit)
    });
    let glass = paint(&|x, y| {
        let n = x / 16 + y / 16 * 8 + 700;
        if y % 16 < 4 || x % 8 == 0 {
            return (v(0.24, 0.29, 0.38), false);
        }
        let lit = random(n) < 0.32;
        // Brighter under the ceiling lamps.
        let deep = if y % 16 < 7 { 0.85 } else { 0.58 };
        (if lit { cool(n + 100) * v(0.7, 0.95, 1.0) * deep } else { v(0.16, 0.27, 0.42) }, lit)
    });
    // Four rows of four shops.
    let shop = paint(&|x, y| {
        let n = x / 32 + y / 32 * 4;
        let colors = [v(1.0, 0.25, 0.6), v(0.2, 0.8, 1.0), v(1.0, 0.6, 0.15), v(0.4, 1.0, 0.5), v(0.7, 0.4, 1.0)];
        let own = colors[(random(n + 40) * 5.0) as usize];
        let (x, y) = (x % 32, y % 32);
        match (x, y) {
            (0..=1 | 30..=31, _) | (_, 9..=11 | 30..=31) => (v(0.16, 0.15, 0.18), false),
            // The name over the door.
            (4..=27, 3..=6) if random(n * 32 + x + 77) > 0.25 => (own, true),
            (_, 0..=8) => (own * 0.25, false),
            (13..=18, _) => (v(0.3, 0.2, 0.15), false),
            _ => (warm(n + 60) * (0.55 + 0.3 * random(x / 3 + y / 5 * 11 + n * 97)), true),
        }
    });
    let road = paint(&|x, y| {
        let grain = 0.85 + 0.3 * random(x / 2 + y / 2 * 64 + 5000);
        // The edges of this texture are the kerbs.
        let line = (62..66).contains(&x) && y % 64 < 36 || (3..5).contains(&x) || (123..125).contains(&x);
        (if line { v(0.75, 0.72, 0.6) } else { v(0.20, 0.20, 0.23) } * grain, true)
    });
    vec![office, home, glass, shop, road]
}

struct Sign {
    at: Vec3,
    color: Vec3,
}

/// What never changes. Built once.
struct City {
    mesh: Vec<Vertex>,
    lamps: Vec<Vec3>,
    signs: Vec<Sign>,
    /// Red lights on top of what is tall.
    beacons: Vec<Vec3>,
    /// Lowest and highest corner of everything that one could fly into.
    boxes: Vec<(Vec3, Vec3)>,
}

fn city() -> &'static City {
    static CITY: OnceLock<City> = OnceLock::new();
    CITY.get_or_init(City::build)
}

fn has_bridge(street: i32) -> bool {
    street % 2 != 0
}

/// Height of a street that crosses the river.
fn arch(z: f32) -> f32 {
    let (from, to) = (RIVER as f32 * PITCH + KERB, (RIVER + 1) as f32 * PITCH - KERB);
    let along = ((z - from) / (to - from)).clamp(0.0, 1.0);
    (along * std::f32::consts::PI).sin().powi(2) * 6.2
}

impl City {
    fn build() -> City {
        let mut c = City { mesh: vec![], lamps: vec![], signs: vec![], beacons: vec![], boxes: vec![] };
        for j in -REACH..REACH {
            for i in -REACH..REACH {
                c.streets(i, j);
                if j == RIVER {
                    c.river(i);
                } else {
                    c.block(i, j);
                }
            }
        }
        // Bridges between houses, over the streets that the flight goes through.
        for (at, size) in [(v(31.0, 19.5, -48.0), v(4.0, 4.0, 21.0)), (v(-48.0, 25.5, -17.0), v(21.0, 4.0, 4.0)), (v(96.0, 19.5, -65.0), v(21.0, 4.0, 4.0))] {
            c.solid(at, size, STONE, Vec3::splat(0.12));
            let long = size.x > size.z;
            for side in [-1.0, 1.0] {
                let (off, pane) = if long { (v(0.0, 0.2, side * 2.0), v(20.0, 1.6, 0.1)) } else { (v(side * 2.0, 0.2, 0.0), v(0.1, 1.6, 20.0)) };
                c.cube(at + off, pane, WHITE | EMISSIVE, v(0.5, 0.95, 1.2));
            }
        }
        c.railway();
        c
    }

    fn cube(&mut self, at: Vec3, size: Vec3, tex: u32, tint: Vec3) {
        let own = Light { ambient: ONE, dir: Vec3::Y, color: Vec3::ZERO };
        let light = if tex & EMISSIVE != 0 { own } else { Light { ambient: ONE, dir: v(-0.4, 0.8, 0.3).normalize(), color: Vec3::splat(0.5) } };
        Builder { out: &mut self.mesh, flags: tex & !1023, light, density: 0.25 }.cube(&Mat4::IDENTITY, at, size, tex & 1023, tint);
    }

    /// A cube that is in the way.
    fn solid(&mut self, at: Vec3, size: Vec3, tex: u32, tint: Vec3) {
        self.boxes.push((at - size / 2.0, at + size / 2.0));
        self.cube(at, size, tex, tint);
    }

    /// A level rectangle that faces up.
    fn floor(&mut self, min: Vec3, max: Vec3, tex: u32, uv: [Vec2; 4], tint: Vec3) {
        let at = [v(min.x, min.y, max.z), max.with_y(min.y), v(max.x, min.y, min.z), min];
        for k in [0, 1, 2, 0, 2, 3] {
            self.mesh.push(Vertex { pos: at[k].into(), uv: uv[k].into(), tex, color: tint.extend(1.0).into() });
        }
    }

    /// Four walls with windows, and a roof. Sizes have to be even and heights a multiple of 3 to fit the windows.
    fn tower(&mut self, at: Vec2, size: Vec2, from: f32, to: f32, tex: u32, seed: u32) {
        let half = size / 2.0;
        self.boxes.push((v(at.x - half.x, from, at.y - half.y), v(at.x + half.x, to, at.y + half.y)));
        let shift = Vec2::new((random(seed) * 8.0).floor(), (random(seed + 1) * 8.0).floor()) / 8.0;
        let tint = Vec3::splat(0.7 + 0.5 * random(seed + 2)) * v(0.95, 0.95, 1.1);
        let turns = [(1.0, 1.0, -1.0, 1.0, 0.8), (1.0, -1.0, 1.0, 1.0, 0.55), (-1.0, -1.0, 1.0, -1.0, 0.65), (-1.0, 1.0, -1.0, -1.0, 1.0)];
        for (side, (x1, z1, x0, z0, moon)) in turns.into_iter().enumerate() {
            let (a, b) = (at + half * Vec2::new(x0, z0), at + half * Vec2::new(x1, z1));
            let long = a.distance(b) / 16.0;
            let u = shift.x + side as f32 * 0.375;
            let mut low = from;
            while low < to {
                // Near the ground, the light of the street shines on the walls.
                let high = if low < 15.0 { to.min(15.0) } else { to };
                let color = |y: f32| tint * v(0.10, 0.11, 0.19) * moon + LAMP * 0.16 * (1.0 - y / 15.0).max(0.0);
                let q = [(a, low, u), (b, low, u + long), (b, high, u + long), (a, high, u)];
                for k in [0, 1, 2, 0, 2, 3] {
                    let (p, y, u) = q[k];
                    self.mesh.push(Vertex { pos: [p.x, y, p.y], uv: [u, shift.y - y / 24.0], tex: tex | GLOW, color: color(y).extend(1.0).into() });
                }
                low = high;
            }
        }
        let roof = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|c| c * size / 8.0);
        self.floor(v(at.x - half.x, to, at.y - half.y), v(at.x + half.x, to, at.y + half.y), STONE, roof, v(0.06, 0.065, 0.11));
    }

    /// Glowing edges around the top of a tower and down its corners.
    fn neon_edges(&mut self, at: Vec2, size: Vec2, from: f32, to: f32, color: Vec3) {
        let half = size / 2.0;
        for s in [-1.0, 1.0] {
            self.cube(v(at.x, to, at.y + s * half.y), v(size.x + 0.4, 0.4, 0.4), WHITE | EMISSIVE, color);
            self.cube(v(at.x + s * half.x, to, at.y), v(0.4, 0.4, size.y + 0.4), WHITE | EMISSIVE, color);
            for z in [-1.0, 1.0] {
                self.cube(v(at.x + s * half.x, (from + to) / 2.0, at.y + z * half.y), v(0.35, to - from, 0.35), WHITE | EMISSIVE, color * 0.7);
            }
        }
    }

    /// Letters on a wall. `right` is the way one reads, and `down` where the next letter goes.
    fn letters(&mut self, text: &str, mut at: Vec3, right: Vec3, step: Vec3, high: f32, color: Vec3) {
        let (w, h) = (GLYPH_W as f32, GLYPH_H as f32);
        for c in text.chars() {
            let (x, y) = glyph(c).unwrap_or_default();
            let (from, to) = (Vec2::new(x as f32, y as f32) / TEX_SIZE as f32, Vec2::new(x as f32 + w, y as f32 + h) / TEX_SIZE as f32);
            let (r, u) = (right * high * w / h / 2.0, Vec3::Y * high / 2.0);
            let q = [(at - r - u, from.x, to.y), (at + r - u, to.x, to.y), (at + r + u, to.x, from.y), (at - r + u, from.x, from.y)];
            for k in [0, 1, 2, 0, 2, 3] {
                self.mesh.push(Vertex { pos: q[k].0.into(), uv: [q[k].1, q[k].2], tex: FONT | EMISSIVE, color: color.extend(1.0).into() });
            }
            at += step;
        }
    }

    /// A sign that sticks out of a wall at `at`, over the pavement. `out` points away from the wall.
    fn sign(&mut self, at: Vec3, out: Vec3, text: &str, color: Vec3) {
        let (high, count) = (2.6, text.len() as f32);
        let long = count * high * 0.85 + 0.8;
        let mid = at + out * 1.1;
        let flat = v(out.z.abs(), 0.0, out.x.abs());
        self.solid(mid, out.abs() * 1.8 + flat * 0.3 + Vec3::Y * long, WHITE, Vec3::splat(0.03));
        for (y, s) in [(long / 2.0, 1.0), (-long / 2.0, 1.0)] {
            self.cube(mid + Vec3::Y * y * s, out.abs() * 2.0 + flat * 0.4 + Vec3::Y * 0.2, WHITE | EMISSIVE, color);
        }
        for side in [-1.0, 1.0] {
            let face = flat * side;
            let top = mid + face * 0.18 + Vec3::Y * (long / 2.0 - 0.4 - high * 0.36);
            self.letters(text, top, Vec3::Y.cross(face), Vec3::NEG_Y * high * 0.85, high, color);
        }
        self.signs.push(Sign { at: at + out * 2.5, color });
    }

    fn streets(&mut self, i: i32, j: i32) {
        let (x, z) = (i as f32 * PITCH, j as f32 * PITCH);
        let wet = MIRROR;
        let along = (PITCH - 2.0 * KERB) / 16.0;
        let tint = v(0.30, 0.26, 0.28);
        let one = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        self.floor(v(x - KERB, 0.0, z - KERB), v(x + KERB, 0.0, z + KERB), STONE | wet, one, v(0.07, 0.062, 0.07));
        let turned = [Vec2::ZERO, v(0.0, along, 0.0).truncate(), Vec2::new(1.0, along), Vec2::X];
        self.floor(v(x + KERB, 0.0, z - KERB), v(x + PITCH - KERB, 0.0, z + KERB), ROAD | wet, turned, tint);
        let straight = [Vec2::ZERO, Vec2::X, Vec2::new(1.0, along), Vec2::new(0.0, along)];
        if j != RIVER {
            self.floor(v(x - KERB, 0.0, z + KERB), v(x + KERB, 0.0, z + PITCH - KERB), ROAD | wet, straight, tint);
        } else if has_bridge(i) {
            self.bridge(x, z + KERB);
        }
        // One lamp on each side, not across from each other.
        for (k, side) in [(0.3, -1.0), (0.7, 1.0)] {
            self.lamp(v(x + k * PITCH, 0.0, z + side * (KERB + 0.6)), v(0.0, 0.0, -side));
            if j != RIVER {
                self.lamp(v(x + side * (KERB + 0.6), 0.0, z + k * PITCH), v(-side, 0.0, 0.0));
            }
        }
    }

    fn lamp(&mut self, at: Vec3, over: Vec3) {
        let grey = Vec3::splat(0.05);
        self.cube(at + v(0.0, 3.1, 0.0), v(0.16, 6.2, 0.16), WHITE, grey);
        self.cube(at + over * 0.9 + Vec3::Y * 6.2, over.abs() * 1.9 + v(0.12, 0.12, 0.12), WHITE, grey);
        self.cube(at + over * 1.7 + Vec3::Y * 6.05, v(0.5, 0.18, 0.5), WHITE | EMISSIVE, LAMP * 1.3);
        self.lamps.push(at + over * 1.7 + Vec3::Y * 5.8);
    }

    fn bridge(&mut self, x: f32, from: f32) {
        const PARTS: usize = 10;
        let step = (PITCH - 2.0 * KERB) / PARTS as f32;
        for k in 0..PARTS {
            let (a, b) = (from + k as f32 * step, from + (k + 1) as f32 * step);
            let (low, high) = (v(x, arch(a), a), v(x, arch(b), b));
            let tilt = Mat4::from_translation((low + high) / 2.0) * Mat4::from_rotation_x(-(high.y - low.y).atan2(step));
            let long = low.distance(high) + 0.1;
            let light = Light { ambient: ONE, dir: Vec3::Y, color: Vec3::splat(0.4) };
            let mut b = Builder { out: &mut self.mesh, flags: 0, light, density: 0.25 };
            b.cube(&tilt, v(0.0, -0.3, 0.0), v(16.0, 0.6, long), STONE, v(0.09, 0.08, 0.09));
            for side in [-7.8, 7.8] {
                b.cube(&tilt, v(side, 0.5, 0.0), v(0.4, 1.0, long), STONE, v(0.14, 0.12, 0.13));
            }
            b.flags = EMISSIVE;
            for side in [-8.05, 8.05] {
                b.cube(&tilt, v(side, -0.1, 0.0), v(0.12, 0.25, long), WHITE, AMBER * 0.8);
            }
            let y = low.y.min(high.y);
            self.boxes.push((v(x - 8.2, y - 0.8, low.z), v(x + 8.2, low.y.max(high.y) + 1.2, high.z)));
        }
    }

    fn river(&mut self, i: i32) {
        let (x, z) = (i as f32 * PITCH, RIVER as f32 * PITCH);
        let uv = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|c| c * 6.0);
        self.floor(v(x - KERB, 0.0, z + KERB), v(x + PITCH - KERB, 0.0, z + PITCH - KERB), STONE | MIRROR, uv, v(0.012, 0.022, 0.045));
        for (side, z) in [(-1.0, z + KERB), (1.0, z + PITCH - KERB)] {
            // Open where a bridge begins.
            let (from, long) = if has_bridge(i) { (x + KERB, PITCH - 2.0 * KERB) } else { (x - KERB, PITCH) };
            self.solid(v(from + long / 2.0, 0.5, z + side * 0.3), v(long, 1.0, 0.6), STONE, v(0.15, 0.13, 0.15));
            self.cube(v(from + long / 2.0, 0.75, z - side * 0.05), v(long, 0.12, 0.12), WHITE | EMISSIVE, CYAN * 0.55);
        }
    }

    fn block(&mut self, i: i32, j: i32) {
        let mid = Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * PITCH;
        let slab = PITCH - 2.0 * KERB;
        let seed = ((i + 50) * 100 + j + 50) as u32 * 64;
        let park = PARKS.contains(&(i, j));
        self.cube(v(mid.x, 0.1, mid.y), v(slab, 0.2, slab), STONE, if park { v(0.05, 0.10, 0.06) } else { v(0.12, 0.10, 0.12) });
        if park {
            return self.park(mid, seed);
        }
        if (i, j) == (0, 0) {
            return self.landmark(mid);
        }
        // Tall in the middle of the city, low at the edge.
        let far = mid.length() / 135.0;
        let most = 24.0 + 88.0 * (-far * far).exp();
        let lot = PITCH - 2.0 * HOUSES;
        let small = (lot - 2.0) / 2.0 - 1.0;
        let shape = random(seed);
        let lots: Vec<(Vec2, Vec2)> = if shape < 0.3 {
            vec![(Vec2::ZERO, Vec2::splat(lot))]
        } else if shape < 0.5 {
            [-1.0, 1.0].map(|s| (Vec2::new(s * 8.0, 0.0), Vec2::new(small, lot))).into()
        } else if shape < 0.7 {
            [-1.0, 1.0].map(|s| (Vec2::new(0.0, s * 8.0), Vec2::new(lot, small))).into()
        } else {
            [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, z)| (Vec2::new(x, z) * 8.0, Vec2::splat(small))).into()
        };
        for (k, (off, size)) in lots.into_iter().enumerate() {
            let seed = seed + k as u32 * 16 + 1;
            let mut high = (most * (0.4 + 0.6 * random(seed)) / 3.0).ceil() * 3.0;
            // These carry the bridges between houses.
            if [(0, -1), (0, -2), (-1, -1), (-2, -1), (1, -2), (2, -2)].contains(&(i, j)) {
                high = high.max(36.0);
            }
            self.house(mid + off, mid, size, high, seed);
        }
    }

    fn house(&mut self, at: Vec2, block: Vec2, size: Vec2, high: f32, seed: u32) {
        let r = |n: u32| random(seed + 9000 + n * 7919);
        let tex = [OFFICE, HOME, GLASS][if high > 50.0 { [0, 2][(r(0) * 2.0) as usize] } else { (r(0) * 3.0) as usize }];
        let color = [PINK, CYAN, AMBER, GREEN, VIOLET][(r(1) * 5.0) as usize];
        let (mut low, mut size, mut top) = (0.0, size, high);
        if high > 44.0 {
            // Towers get narrower in steps.
            for part in [0.6, 0.85] {
                let to = (high * part / 3.0).floor() * 3.0;
                self.tower(at, size, low, to, tex, seed);
                if r(2) > 0.6 {
                    self.neon_edges(at, size, to - 0.2, to, color);
                }
                (low, size) = (to, (size - 4.0).max(Vec2::splat(6.0)));
            }
        }
        self.tower(at, size, low, top, tex, seed);
        if r(3) > 0.72 {
            self.neon_edges(at, size, low, top, color);
        }
        // Machines, a water tank, a mast.
        let spread = size * 0.28;
        for k in 0..2 {
            let off = Vec2::new(r(10 + k) - 0.5, r(20 + k) - 0.5) * 2.0 * spread;
            self.cube(v(at.x + off.x, top + 0.8, at.y + off.y), v(2.0 + r(30 + k) * 1.5, 1.6, 2.0), STONE, Vec3::splat(0.09));
        }
        if high < 44.0 && r(4) > 0.5 {
            let stand = Mat4::from_translation(v(at.x - spread.x, top + 1.6, at.y + spread.y)) * Mat4::from_rotation_x(-FRAC_PI_2);
            let light = Light { ambient: ONE, dir: v(-0.4, 0.8, 0.3).normalize(), color: Vec3::splat(0.6) };
            Builder { out: &mut self.mesh, flags: 0, light, density: 0.5 }
                .turned(&stand, Vec2::ZERO, &[(-1.6, 0.5), (0.0, 1.5), (2.6, 1.5), (3.6, 0.0)], 8, PLANKS, v(0.10, 0.08, 0.08));
        } else if high > 60.0 {
            let mast = 8.0 + r(5) * 8.0;
            self.solid(v(at.x, top + mast / 2.0, at.y), v(0.4, mast, 0.4), WHITE, Vec3::splat(0.08));
            top += mast;
            self.beacons.push(v(at.x, top + 0.3, at.y));
        }
        // Shops and a sign on the walls that face a street.
        for (k, out) in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].into_iter().enumerate() {
            let wide = if out.x != 0.0 { size.y } else { size.x };
            let wall = at + out * if out.x != 0.0 { size.x } else { size.y } / 2.0;
            if low > 0.0 {
                // The steps made the top smaller than the house is at the ground.
                break;
            }
            if (wall - block).dot(out) < 13.0 {
                continue;
            }
            if r(40 + k as u32) > 0.4 {
                let side = Vec2::new(out.y, -out.x);
                let (a, b) = (wall + out * 0.06 - side * wide / 2.0, wall + out * 0.06 + side * wide / 2.0);
                let row = (r(50 + k as u32) * 4.0).floor() / 4.0;
                let q = [(a, 0.2, 0.0, 0.25), (b, 0.2, wide / 16.0, 0.25), (b, 4.2, wide / 16.0, 0.0), (a, 4.2, 0.0, 0.0)];
                for k in [0, 1, 2, 0, 2, 3] {
                    let (p, y, u, w) = q[k];
                    self.mesh.push(Vertex { pos: [p.x, y, p.y], uv: [u + row, w + row], tex: SHOP | GLOW, color: [0.5, 0.45, 0.4, 1.0] });
                }
            }
            if r(60 + k as u32) > 0.62 && high > 18.0 {
                let words = ["HOTEL", "RAMEN", "ARCADE", "VULKAN", "RUST", "DISKO", "24H", "NOODLE", "KINO", "BAR"];
                let text = words[(r(70 + k as u32) * words.len() as f32) as usize];
                let color = [PINK, CYAN, AMBER, GREEN, VIOLET][(r(80 + k as u32) * 5.0) as usize];
                self.sign(v(wall.x, 12.0, wall.y), v(out.x, 0.0, out.y), text, color);
            }
        }
    }

    fn park(&mut self, mid: Vec2, seed: u32) {
        let light = Light { ambient: ONE, dir: v(-0.4, 0.8, 0.3).normalize(), color: Vec3::splat(0.6) };
        for k in 0..22 {
            let at = v(mid.x + (random(seed + k) - 0.5) * 28.0, 0.2, mid.y + (random(seed + k + 30) - 0.5) * 28.0);
            let high = 4.0 + random(seed + k + 60) * 4.0;
            self.cube(at + Vec3::Y * high * 0.15, v(0.3, high * 0.3, 0.3), PLANKS, Vec3::splat(0.06));
            let stand = Mat4::from_translation(at) * Mat4::from_rotation_x(-FRAC_PI_2);
            for layer in 0..2 {
                let low = high * (0.25 + layer as f32 * 0.3);
                Builder { out: &mut self.mesh, flags: 0, light, density: 0.5 }
                    .turned(&stand, Vec2::ZERO, &[(low, 1.7 - layer as f32 * 0.5), (low + high * 0.45, 0.0)], 7, STONE, v(0.035, 0.085, 0.05));
            }
        }
    }

    /// The tallest tower, in the middle.
    fn landmark(&mut self, at: Vec2) {
        let mut low = 0.0;
        for (wide, to) in [(28.0, 48.0), (22.0, 96.0), (16.0, 135.0), (8.0, 153.0)] {
            self.tower(at, Vec2::splat(wide), low, to, GLASS, 77 + to as u32);
            self.neon_edges(at, Vec2::splat(wide), low, to, if to > 140.0 { PINK } else { CYAN });
            low = to;
        }
        self.solid(v(at.x, 168.0, at.y), v(0.8, 30.0, 0.8), WHITE, Vec3::splat(0.1));
        self.beacons.push(v(at.x, 183.5, at.y));
        for out in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z] {
            // Its name, on all four sides.
            let board = v(at.x, 114.0, at.y) + out * 8.1;
            self.cube(board, v(out.z.abs(), 0.0, out.x.abs()) * 9.0 + out.abs() * 0.4 + Vec3::Y * 38.0, WHITE, Vec3::splat(0.01));
            let top = v(at.x, 127.0, at.y) + out * 8.4;
            self.letters("HOTN", top, Vec3::Y.cross(out), Vec3::NEG_Y * 9.0, 11.0, PINK);
            let door = v(at.x, 2.4, at.y) + out * 14.1;
            self.cube(door, v(out.z.abs(), 0.0, out.x.abs()) * 24.0 + out.abs() * 0.2 + Vec3::Y * 4.2, WHITE | EMISSIVE, v(0.35, 0.75, 0.9));
            self.signs.push(Sign { at: door + out * 3.0, color: CYAN });
        }
    }

    fn railway(&mut self) {
        for side in [-1.4, 1.4] {
            self.cube(v(side, RAIL - 0.4, 0.0), v(0.7, 0.8, EDGE * 2.0), STONE, Vec3::splat(0.12));
        }
        self.boxes.push((v(-2.0, RAIL - 0.8, -EDGE), v(2.0, RAIL + 4.0, EDGE)));
        for k in -REACH * 2..REACH * 2 {
            let z = (k as f32 + 0.5) * PITCH / 2.0;
            self.solid(v(0.0, RAIL / 2.0 - 0.4, z), v(1.0, RAIL - 0.8, 1.0), STONE, Vec3::splat(0.11));
            self.cube(v(0.0, RAIL - 1.1, z), v(4.2, 0.6, 1.2), STONE, Vec3::splat(0.11));
        }
    }
}

/// How long the flight takes, in seconds.
pub const LOOP: f32 = 60.0;

/// Where the flight turns or changes height: x, height, z.
const ROUTE: [Vec3; 13] = [
    v(-48.0, 100.0, 225.0), v(-48.0, 48.0, 130.0), v(-48.0, 9.0, 40.0), v(-48.0, 4.5, -48.0),
    v(40.0, 5.0, -48.0), v(96.0, 5.0, -48.0), v(96.0, 2.6, -120.0), v(-96.0, 2.6, -120.0),
    v(-96.0, 34.0, 0.0), v(-96.0, 78.0, 104.0), v(152.0, 112.0, 104.0), v(152.0, 124.0, -84.0), v(-176.0, 118.0, -84.0),
];

struct Flight {
    /// Places along the way, one metre apart.
    way: Vec<Vec3>,
    /// When the camera gets to each.
    when: Vec<f32>,
}

fn route() -> &'static Flight {
    static FLIGHT: OnceLock<Flight> = OnceLock::new();
    FLIGHT.get_or_init(|| {
        let mut corners = ROUTE.to_vec();
        corners.push(v(-176.0, 108.0, 225.0));
        let mut sharp = vec![];
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let steps = a.with_y(0.0).distance(b.with_y(0.0)).round() as usize;
            sharp.extend((0..steps).map(|k| a.lerp(b, k as f32 / steps as f32)));
        }
        // The average of what lies before and after rounds the corners, up high in a wider curve.
        let n = sharp.len();
        let way: Vec<Vec3> = (0..n).map(|i| {
            let reach = 24 + (sharp[i].y * 0.4) as usize;
            (0..=2 * reach).map(|k| sharp[(i + n + k - reach) % n]).sum::<Vec3>() / (2 * reach + 1) as f32
        }).collect();
        // Slow between the houses and fast above them.
        let mut when = vec![0.0];
        for i in 0..n {
            let speed = 21.0 + way[i].y.min(80.0) * 0.62;
            when.push(when[i] + way[i].distance(way[(i + 1) % n]) / speed);
        }
        let all = when[n];
        when.iter_mut().for_each(|t| *t *= LOOP / all);
        Flight { way, when }
    })
}

/// Camera, where it looks, and how far it leans into the curve.
pub fn flight(time: f32) -> (Vec3, Vec3, f32) {
    // The average over three seconds keeps the camera from jerking round.
    let around = |k: i32| aim(time + k as f32 * 0.1);
    let sum = |f: &dyn Fn((Vec3, Vec3, f32)) -> Vec3| (-15..=15).map(|k| f(around(k)) * (16 - k.abs()) as f32).sum::<Vec3>();
    let lean = sum(&|a| Vec3::splat(a.2)).x / 256.0;
    (aim(time).0, sum(&|a| a.1).normalize(), lean)
}

fn aim(time: f32) -> (Vec3, Vec3, f32) {
    let f = route();
    let n = f.way.len();
    let t = time.rem_euclid(LOOP);
    let i = f.when.partition_point(|w| *w <= t).clamp(1, n) - 1;
    let along = i as f32 + (t - f.when[i]) / (f.when[i + 1] - f.when[i]);
    let on = |a: f32| {
        let a = a.rem_euclid(n as f32);
        let k = a as usize % n;
        f.way[k].lerp(f.way[(k + 1) % n], a.fract())
    };
    let eye = on(along);
    let far = 16.0 + eye.y * 0.15;
    // On the way up, do not stare at the sky.
    let ahead = on(along + far) - eye;
    let ahead = ahead.with_y(ahead.y.min(ahead.y * 0.35)).normalize();
    let turn = |a: f32| (on(a + 6.0) - on(a - 6.0)).with_y(0.0).normalize();
    let lean = turn(along - 8.0).cross(turn(along + 14.0)).y * 0.55;
    // Above the roofs, look down a little, and towards the tall tower as long as it is not behind.
    let up = ((eye.y - 45.0) / 50.0).clamp(0.0, 1.0);
    let tower = (v(24.0, 80.0, 24.0) - eye).normalize();
    let pull = up * ((ahead.dot(tower) + 0.45) / 0.9).clamp(0.0, 1.0);
    let pull = pull * pull * (3.0 - 2.0 * pull) * 0.7;
    let ahead = (ahead + Vec3::NEG_Y * up * 0.32).lerp(tower, pull).normalize();
    (eye, ahead, lean)
}

/// What the flight could hit, as lowest and highest corners.
pub fn obstacles() -> &'static [(Vec3, Vec3)] {
    &city().boxes
}

pub fn draw(shot: &Shot) -> Scene {
    let fog = v(0.030, 0.020, 0.060);
    let mut s = Scene::new(shot, 1.12, night(), fog, 460.0);
    s.frame.globals.params[0] = 40.0;
    let c = city();
    if !shot.moving_only {
        s.mesh.extend_from_slice(&c.mesh);
    }
    let (eye, ahead, t) = (shot.eye, shot.ahead, shot.time);
    // Leaves out what is behind the camera or too far away.
    let seen = |at: Vec3, far: f32| (at - eye).dot(ahead) > -8.0 && at.distance_squared(eye) < far * far;

    sky(&mut s);
    traffic(&mut s, &seen);
    trains(&mut s, &seen);
    airship(&mut s);
    for lamp in c.lamps.iter().filter(|l| seen(**l, 260.0)) {
        let fade = 1.0 - lamp.distance(eye) / 260.0;
        s.halo(*lamp, 1.5, LAMP * 0.45 * fade);
        pool(&mut s, *lamp, 6.0, LAMP * 0.10 * fade);
    }
    for sign in c.signs.iter().filter(|l| seen(l.at, 200.0)) {
        let fade = 1.0 - sign.at.distance(eye) / 200.0;
        pool(&mut s, sign.at, 7.0, sign.color * 0.05 * fade);
    }
    for (k, at) in c.beacons.iter().enumerate() {
        let on = (t * 0.7 + random(k as u32)).fract() < 0.5;
        if on && seen(*at, 480.0) {
            s.halo(*at, 1.6, v(1.6, 0.08, 0.05));
        }
    }
    for (k, (at, color)) in [(v(-120.0, 44.0, 120.0), CYAN), (v(170.0, 40.0, -30.0), PINK), (v(-72.0, 60.0, -190.0), VIOLET)].into_iter().enumerate() {
        let a = t * 0.35 + k as f32 * 2.1;
        cone(&mut s.frame.add, eye, at, v(a.cos() * 0.5, 1.0, a.sin() * 0.5), 170.0, 0.045, WHITE | GLOWING | SKY, (color * 0.09).extend(1.0));
    }

    // There is only room for a few lights, so the nearest get it. They fade in before they matter.
    let mut near: Vec<(f32, Vec3, f32, Vec3)> = c.lamps.iter().map(|l| (*l, 13.0, LAMP * 0.8))
        .chain(c.signs.iter().map(|l| (l.at, 15.0, l.color * 0.75)))
        .filter(|(at, ..)| seen(*at, 90.0)).map(|(at, r, color)| (at.distance(eye), at, r, color)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let last = near.get(20).map_or(90.0, |l| l.0);
    for (d, at, r, color) in near.into_iter().take(20) {
        s.frame.globals.add_light(at, r, color * ((last - d) / 12.0).clamp(0.0, 1.0));
    }
    // From high above nobody sees the reflections, and without a mirror the scene is drawn only once.
    let low = ((70.0 - eye.y) / 30.0).clamp(0.0, 1.0);
    let g = &mut s.frame.globals;
    if low > 0.0 {
        g.set_mirror(Vec3::ZERO, Vec3::Y, 0.85 * low);
        let water = ((RIVER as f32 + 0.5) * PITCH - eye.z).abs();
        g.set_puddles(0.62 + 0.38 * ((34.0 - water) / 16.0).clamp(0.0, 1.0), 1.0);
    }
    g.set_shading(0.75, 0.5, 30.0);
    g.set_bloom(0.9, 0.55);
    s
}

/// Light on the ground below something.
fn pool(s: &mut Scene, at: Vec3, half: f32, color: Vec3) {
    sprite(&mut s.frame.add, Vec3::X, Vec3::NEG_Z, at.with_y(0.06), half, 0.0, HALO | GLOWING, color.extend(1.0));
}

fn sky(s: &mut Scene) {
    // The glow of the city over the horizon. Whatever stands in front of it shows as a dark shape.
    let ring = |k: usize| {
        let (sin, cos) = (k as f32 / 32.0 * TAU).sin_cos();
        s.eye.with_y(0.0) + v(cos, 0.0, sin) * 430.0
    };
    let (low, high) = (v(0.30, 0.085, 0.20), v(0.05, 0.02, 0.14));
    for k in 0..32 {
        for (y0, y1, c0, c1) in [(-75.0, 0.0, (low, 0.0), (low, 1.0)), (0.0, 60.0, (low, 1.0), (high, 1.0)), (60.0, 190.0, (high, 1.0), (high, 0.0))] {
            let q = [(ring(k), y0, c0), (ring(k + 1), y0, c0), (ring(k + 1), y1, c1), (ring(k), y1, c1)];
            for n in [0, 1, 2, 0, 2, 3] {
                let (p, y, (color, alpha)) = q[n];
                s.frame.add.push(Vertex { pos: p.with_y(s.eye.y + y).into(), uv: [0.1; 2], tex: WHITE | GLOWING | SKY, color: color.extend(alpha).into() });
            }
        }
    }
    let moon = v(0.45, 0.5, -0.75).normalize();
    let right = moon.cross(Vec3::Y).normalize();
    for (half, color) in [(95.0, v(0.06, 0.07, 0.13)), (17.0, v(1.1, 1.05, 0.9))] {
        sprite(&mut s.frame.add, right, right.cross(moon), s.eye + moon * 440.0, half, 0.0, HALO | GLOWING | SKY, color.extend(1.0));
    }
    for i in 0..260 {
        let (a, y) = (random(i) * TAU, 0.18 + 0.8 * random(i + 1000));
        let flat = (1.0f32 - y * y).sqrt();
        let to = v(a.cos() * flat, y, a.sin() * flat);
        let right = to.cross(Vec3::Y).normalize_or(Vec3::X);
        let glow = (0.2 + 0.5 * random(i + 600)) * (0.8 + 0.2 * (s.time * 2.0 + i as f32).sin());
        sprite(&mut s.frame.add, right, right.cross(to), s.eye + to * 450.0, 0.9, 0.0, WHITE | GLOWING | SKY, Vec4::new(glow, glow, glow * 1.2, 1.0));
    }
}

fn traffic(s: &mut Scene, seen: &dyn Fn(Vec3, f32) -> bool) {
    const GAP: f32 = 30.0;
    let long = EDGE * 2.0;
    for street in -REACH..REACH {
        for across in [false, true] {
            // Streets without a bridge end at the river.
            if across && !has_bridge(street) {
                continue;
            }
            for way in [-1.0f32, 1.0] {
                for n in 0..(long / GAP) as u32 {
                    let k = ((street + REACH) * 4 + across as i32 * 2 + (way > 0.0) as i32) as u32 * 64 + n;
                    if random(k) < 0.25 {
                        continue;
                    }
                    let speed = 11.0 + random(k / 64 + 7000) * 4.0;
                    let along = (n as f32 * GAP + random(k + 300) * 18.0 + s.time * speed * way).rem_euclid(long) - EDGE;
                    // They keep to the right.
                    let lane = street as f32 * PITCH + if across { -way } else { way } * 4.0;
                    let (at, dir) = if across { (v(lane, arch(along), along), v(0.0, 0.0, way)) } else { (v(along, 0.0, lane), v(way, 0.0, 0.0)) };
                    if seen(at, 230.0) {
                        car(s, at, dir, k);
                    }
                }
            }
        }
    }
}

fn car(s: &mut Scene, at: Vec3, dir: Vec3, k: u32) {
    let d = at.distance(s.eye);
    let fade = 1.0 - d / 230.0;
    let side = dir.cross(Vec3::Y);
    if d < 110.0 {
        let paint = [v(0.35, 0.04, 0.05), v(0.05, 0.10, 0.30), v(0.35, 0.35, 0.38), v(0.05, 0.05, 0.06), v(0.45, 0.28, 0.03)][(random(k + 900) * 5.0) as usize];
        let m = Mat4::from_translation(at) * Mat4::from_rotation_y(dir.x.atan2(dir.z));
        s.light.ambient = Vec3::splat(0.45);
        let mut b = s.moving(0);
        b.cube(&m, v(0.0, 0.62, 0.0), v(1.8, 0.65, 4.3), WHITE, paint);
        b.cube(&m, v(0.0, 1.2, -0.3), v(1.5, 0.55, 2.2), WHITE, paint * 0.35);
        let mut b = s.moving(EMISSIVE);
        for x in [-0.65, 0.65] {
            b.cube(&m, v(x, 0.7, 2.16), v(0.35, 0.2, 0.06), WHITE, v(2.0, 1.9, 1.6));
            b.cube(&m, v(x, 0.75, -2.16), v(0.4, 0.18, 0.06), WHITE, v(2.0, 0.08, 0.06));
        }
    }
    let front = (s.eye - at).dot(dir) > 0.0;
    let (end, color) = if front { (2.3, v(1.0, 0.92, 0.75) * 0.8) } else { (-2.3, v(1.3, 0.06, 0.05) * 0.8) };
    for x in [-0.65, 0.65] {
        s.halo(at + dir * end + side * x + Vec3::Y * 0.75, 0.75, color * fade);
    }
    if at.y < 0.1 {
        pool(s, at + dir * 6.0, 4.0, v(0.16, 0.15, 0.12) * fade);
    }
}

fn trains(s: &mut Scene, seen: &dyn Fn(Vec3, f32) -> bool) {
    let long = EDGE * 2.0 + 160.0;
    for (side, way, from) in [(1.4, 1.0f32, 60.0), (-1.4, -1.0, 330.0)] {
        for wagon in 0..6 {
            let z = (from + s.time * 24.0 * way - wagon as f32 * 14.5 * way).rem_euclid(long) - long / 2.0;
            let at = v(side, RAIL + 1.6, z);
            if z.abs() > EDGE - 7.0 || !seen(at, 330.0) {
                continue;
            }
            let m = Mat4::from_translation(at);
            s.light.ambient = Vec3::splat(0.25);
            s.moving(0).cube(&m, Vec3::ZERO, v(2.5, 2.9, 14.0), WHITE, v(0.5, 0.5, 0.6));
            let mut b = s.moving(EMISSIVE);
            for x in [-1.26, 1.26] {
                for w in 0..6 {
                    b.cube(&m, v(x, 0.35, w as f32 * 2.2 - 5.5), v(0.04, 1.0, 1.5), WHITE, v(1.4, 1.2, 0.8));
                }
                b.cube(&m, v(x, -0.7, 0.0), v(0.05, 0.25, 14.0), WHITE, PINK * 0.8);
            }
            if wagon == 0 {
                s.halo(at + v(0.0, -0.3, 7.2 * way), 2.2, v(1.0, 0.95, 0.8));
            }
        }
    }
}

/// Hangs over the river, next to where the flight comes past, and advertises.
fn airship(s: &mut Scene) {
    let a = s.time / LOOP * TAU;
    let at = v(-52.0, 113.0 + (a * 3.0).sin() * 1.5, -118.0 + a.sin() * 5.0);
    // Its nose points along +Z of `m`.
    let m = Mat4::from_translation(at) * Mat4::from_rotation_y((a * 2.0).sin() * 0.08);
    s.light.ambient = Vec3::splat(0.30);
    let mut b = s.moving(0);
    let hull = [(-19.0, 0.0), (-17.0, 2.4), (-11.0, 4.8), (-3.0, 6.0), (5.0, 5.8), (12.0, 4.2), (17.0, 1.8), (18.5, 0.0)];
    b.turned(&m, Vec2::ZERO, &hull, 14, WHITE, v(0.42, 0.42, 0.55));
    b.cube(&m, v(0.0, -6.6, 1.0), v(2.2, 1.6, 7.0), WHITE, Vec3::splat(0.2));
    for size in [v(0.4, 11.0, 5.0), v(11.0, 0.4, 5.0)] {
        b.cube(&m, v(0.0, 0.0, -15.5), size, WHITE, v(0.6, 0.12, 0.3));
    }
    s.moving(EMISSIVE).cube(&m, v(0.0, -6.5, 1.0), v(2.3, 0.6, 5.5), WHITE, v(1.3, 1.1, 0.7));
    let text = ["HOTN", "HACK", "OLD", "THINGS", "NEW"][(s.time / 1.5) as usize % 5];
    let (w, h) = (GLYPH_W as f32, GLYPH_H as f32);
    let high = 6.4;
    let step = high * w / h;
    for side in [-1.0f32, 1.0] {
        let panel = m.transform_vector3(v(side, 0.0, 0.0));
        let right = Vec3::Y.cross(panel);
        let mid = at + panel * 6.2;
        s.moving(0).cube(&m, v(side * 5.9, 0.0, 0.0), v(0.4, 6.0, 23.0), WHITE, Vec3::splat(0.03));
        for (k, c) in text.chars().enumerate() {
            let (x, y) = glyph(c).unwrap_or_default();
            let p = mid + right * step * (k as f32 + 0.5 - text.len() as f32 / 2.0);
            let (r, u) = (right * step / 2.0, Vec3::Y * high / 2.0);
            let q = [(p - r - u, 0.0, h), (p + r - u, w, h), (p + r + u, w, 0.0), (p - r + u, 0.0, 0.0)];
            for n in [0, 1, 2, 0, 2, 3] {
                let (p, dx, dy) = q[n];
                let uv = [(x as f32 + dx) / TEX_SIZE as f32, (y as f32 + dy) / TEX_SIZE as f32];
                s.frame.solid.push(Vertex { pos: p.into(), uv, tex: FONT | EMISSIVE, color: AMBER.extend(1.0).into() });
            }
        }
    }
    for (z, color) in [(18.0, v(0.1, 1.2, 0.3)), (-18.0, v(1.4, 0.1, 0.1))] {
        if (s.time * 1.3).fract() < 0.5 {
            s.halo(m.transform_point3(v(0.0, 0.0, z)), 1.8, color);
        }
    }
}
