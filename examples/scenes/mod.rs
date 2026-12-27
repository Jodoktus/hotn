//! Eleven small scenes and a city, for the examples `gallery` and `fly`. They move with the time.
#[allow(dead_code)]
pub mod city;
mod rain;
#[allow(dead_code)]
pub mod fight;
#[allow(dead_code)]
pub mod liquid;
#[allow(dead_code)]
pub mod play;
#[allow(dead_code)]
pub mod walk;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use hotn::font::{self, WHITE};
use hotn::gfx::{Frame, LevelVertex, Vertex, EMISSIVE, MIRROR, SKY, SOFT, TEX_SIZE, WORLD};
use hotn::mesh::{beam, cone, sprite, Builder, Light};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const ONE: Vec3 = Vec3::ONE;
const GLOWING: u32 = SOFT | EMISSIVE;

const BRICK: u32 = font::COUNT as u32;
const STONE: u32 = BRICK + 1;
const TILES: u32 = BRICK + 2;
const PLANKS: u32 = BRICK + 3;
const HALO: u32 = BRICK + 4;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The same number from 0 to 1 every time for the same `n`.
fn random(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x = (x ^ x >> 15).wrapping_mul(0x85EB_CA6B);
    x = (x ^ x >> 13).wrapping_mul(0xC2B2_AE35);
    ((x ^ x >> 16) >> 8) as f32 / (1 << 24) as f32
}

pub fn textures() -> Vec<Vec<u8>> {
    let paint = |f: &dyn Fn(usize, usize) -> [u8; 4]| -> Vec<u8> {
        (0..TEX_SIZE * TEX_SIZE).flat_map(|i| f(i % TEX_SIZE, i / TEX_SIZE)).collect()
    };
    let grain = |x: usize, y: usize, size: usize| random((x / size + y / size * 131) as u32);
    let grey = |v: f32, tint: Vec3| {
        let c = tint * v * 255.0;
        [c.x as u8, c.y as u8, c.z as u8, 255]
    };
    let mut all = font::textures();
    all.push(paint(&|x, y| {
        let (row, x) = (y / 16, x + y / 16 % 2 * 16);
        if y % 16 < 2 || x % 32 < 2 {
            return grey(0.42 + 0.06 * grain(x, y, 2), ONE);
        }
        grey(0.62 + 0.25 * random((row * 9 + x / 32 % 4) as u32) + 0.1 * grain(x, y, 2), v(1.0, 0.62, 0.5))
    }));
    all.push(paint(&|x, y| {
        let seam = if x % 64 < 2 || y % 64 < 2 { 0.25 } else { 0.0 };
        grey(0.66 + 0.12 * grain(x, y, 2) + 0.1 * grain(x, y, 8) - seam, v(1.0, 0.97, 0.9))
    }));
    all.push(paint(&|x, y| grey(if (x / 32 + y / 32) % 2 == 0 { 0.85 } else { 0.35 } + 0.05 * grain(x, y, 2), ONE)));
    all.push(paint(&|x, y| {
        let board = y / 16;
        let seam = if y % 16 == 0 || (x + board * 53) % 128 == 0 { 0.3 } else { 0.0 };
        grey(0.6 + 0.2 * random(board as u32 + 70) + 0.12 * grain(x / 8, y, 1) - seam, v(1.0, 0.74, 0.5))
    }));
    all.push(paint(&|x, y| {
        let mid = TEX_SIZE as f32 / 2.0;
        let v = (1.0 - Vec2::new(x as f32 - mid, y as f32 - mid).length() / mid).max(0.0);
        [255, 255, 255, (v * v * 255.0) as u8]
    }));
    all.extend(city::textures());
    all.extend(rain::textures());
    all.extend(walk::textures());
    all.extend(play::textures());
    all.extend(fight::textures());
    all.extend(liquid::textures());
    all
}

/// Where a picture is taken from, and when.
#[derive(Clone, Copy)]
pub struct Shot {
    /// Size of the small picture.
    pub size: (f32, f32),
    pub time: f32,
    pub eye: Vec3,
    pub ahead: Vec3,
    /// How far the camera leans to the side, in radians.
    pub roll: f32,
    /// Leaves out what never moves, when that is on the graphics card already.
    pub moving_only: bool,
}

/// Name, where the camera starts, what it looks at.
pub const SCENES: [(&str, Vec3, Vec3, fn(&Shot) -> Scene); 12] = [
    ("street", v(0.6, 1.7, 9.0), v(-0.3, 2.1, -6.0), street),
    ("temple", v(5.2, 2.0, 9.5), v(-1.4, 2.4, -3.0), temple),
    ("stage", v(0.0, 2.2, 9.5), v(0.0, 2.3, 0.0), stage),
    ("snow", v(6.5, 2.4, 10.0), v(-0.4, 1.7, 0.0), snow),
    ("infection", v(-1.0, 1.7, 8.0), v(0.5, 1.6, -4.0), infection),
    ("neon", v(0.0, 2.6, 11.0), v(0.0, 1.9, 0.0), neon),
    ("city", v(-76.0, 84.0, 172.0), v(-4.0, 58.0, 24.0), city::draw),
    ("rain", v(0.0, 2.6, 7.5), v(0.0, 3.5, -3.0), rain::draw),
    ("walk", v(3.9, 1.4, 1.9), v(6.0, 1.05, 4.95), walk::draw),
    ("play", v(2.5, 2.6, 8.2), v(-0.6, 1.6, -4.0), play::draw),
    ("fight", v(1.6, 1.3, 4.6), v(0.0, 1.0, 0.0), fight::draw),
    ("liquid", v(0.9, 1.95, 4.1), v(0.0, 1.2, -0.6), liquid::draw),
];

pub struct Scene {
    pub frame: Frame,
    /// Everything solid that stands still. It goes to the graphics card once, as the level mesh.
    mesh: Vec<Vertex>,
    moving_only: bool,
    light: Light,
    time: f32,
    eye: Vec3,
    right: Vec3,
    up: Vec3,
}

impl Scene {
    fn new(shot: &Shot, lens: f32, light: Light, fog: Vec3, far: f32) -> Scene {
        let mut frame = Frame::default();
        let right = shot.ahead.cross(Vec3::Y).normalize();
        let right = Quat::from_axis_angle(shot.ahead, shot.roll) * right;
        let up = right.cross(shot.ahead);
        let g = &mut frame.globals;
        let wide = shot.size.0 / shot.size.1;
        // On an upright phone, look further up and down instead of losing the sides.
        let lens = 2.0 * ((lens * 0.5).tan() * (1.1 / wide).max(1.0)).atan();
        // Vulkan's Y points down, so the projection has to be flipped.
        g.view_proj = Mat4::from_scale(v(1.0, -1.0, 1.0))
            * Mat4::perspective_rh(lens, wide, 0.06, 500.0) * Mat4::look_to_rh(shot.eye, shot.ahead, up);
        g.cam = shot.eye.extend(shot.time).into();
        g.fog = fog.extend(0.0).into();
        g.params[0] = far * 0.2;
        g.params[1] = far;
        Scene {
            frame, mesh: vec![], moving_only: shot.moving_only, light, time: shot.time,
            eye: shot.eye, right, up,
        }
    }

    /// What `Gfx::set_static` needs.
    pub fn level(&self) -> (Vec<LevelVertex>, Vec<u32>) {
        let mesh: Vec<_> = self.mesh.iter().map(|p| {
            let c = [p.color[0], p.color[1], p.color[2]];
            // The last value lets snow settle.
            LevelVertex::new(p.pos, p.uv, p.tex, c, c, 9.0, [0.0, 9.0], 1.0)
        }).collect();
        let indices = (0..mesh.len() as u32).collect();
        (mesh, indices)
    }

    fn builder(out: &mut Vec<Vertex>, light: Light, flags: u32) -> Builder<'_> {
        // What glows by itself keeps its colour in the dark.
        let own = Light { ambient: ONE, dir: Vec3::Y, color: Vec3::ZERO };
        Builder { out, flags, light: if flags & EMISSIVE != 0 { own } else { light }, density: 0.5 }
    }

    fn build(&mut self, flags: u32) -> Builder<'_> {
        Scene::builder(&mut self.mesh, self.light, flags)
    }

    /// Like `build`, for things that move.
    fn moving(&mut self, flags: u32) -> Builder<'_> {
        Scene::builder(&mut self.frame.solid, self.light, flags)
    }

    fn block(&mut self, center: Vec3, size: Vec3, tex: u32, tint: Vec3) {
        if self.moving_only {
            return;
        }
        self.build(tex & !1023).cube(&Mat4::IDENTITY, center, size, tex & 1023, tint);
    }

    /// A round column standing on `base`.
    fn column(&mut self, base: Vec3, radius: f32, height: f32, tex: u32, tint: Vec3) {
        if self.moving_only {
            return;
        }
        let stand = Mat4::from_translation(base) * Mat4::from_rotation_x(-FRAC_PI_2);
        let shape = [(0.0, radius), (height, radius * 0.85), (height, 0.0)];
        let mut b = self.build(tex & !1023);
        b.density = 4.0;
        b.turned(&stand, Vec2::ZERO, &shape, 16, tex & 1023, tint);
    }

    fn halo(&mut self, at: Vec3, size: f32, color: Vec3) {
        sprite(&mut self.frame.add, self.right, self.up, at, size, 0.0, HALO | GLOWING, color.extend(1.0));
    }

    fn lamp(&mut self, at: Vec3, radius: f32, color: Vec3) {
        self.frame.globals.add_light(at, radius, color);
        self.halo(at, radius * 0.16, color * 0.6);
    }

    fn spot(&mut self, at: Vec3, to: Vec3, angle: f32, color: Vec3) {
        let far = at.distance(to);
        self.frame.globals.add_spot(at, to - at, far * 1.8, angle, color * 2.5);
        cone(&mut self.frame.add, self.eye, at, to - at, far, angle, WHITE | GLOWING, (color * 0.22).extend(1.0));
        self.halo(at, 0.4, color);
    }
}

fn night() -> Light {
    Light { ambient: v(0.045, 0.055, 0.1), dir: v(-0.4, 0.8, 0.3).normalize(), color: v(0.03, 0.04, 0.08) }
}

/// Lamps, lit windows and signs over a wet road.
fn street(shot: &Shot) -> Scene {
    let mut s = Scene::new(shot, 1.05, night(), v(0.012, 0.014, 0.035), 70.0);
    s.block(v(0.0, -0.1, -20.0), v(8.0, 0.2, 80.0), STONE | MIRROR, Vec3::splat(0.5));
    for side in [-1.0, 1.0] {
        s.block(v(side * 5.0, 0.05, -20.0), v(2.0, 0.3, 80.0), STONE, Vec3::splat(0.8));
        for house in 0..8 {
            let n = house * 2 + (side > 0.0) as u32;
            let (z, high) = (4.0 - house as f32 * 7.0, 7.0 + (random(n) * 4.0).floor() * 1.5);
            s.block(v(side * 8.0, high / 2.0, z), v(4.0, high, 6.6), BRICK, Vec3::splat(0.7 + 0.5 * random(n + 40)));
            for floor in 0..(high / 2.2) as u32 {
                for window in 0..3 {
                    let k = n * 64 + floor * 8 + window;
                    let color = if random(k) > 0.55 { v(1.5, 0.95, 0.4) } else { v(0.02, 0.03, 0.05) };
                    let at = v(side * 5.99, 1.6 + floor as f32 * 2.1, z - 2.0 + window as f32 * 2.0);
                    s.block(at, v(0.06, 1.1, 0.8), WHITE | EMISSIVE, color);
                }
            }
        }
        for post in 0..5 {
            let z = 3.0 - post as f32 * 9.0 - (side > 0.0) as u32 as f32 * 4.5;
            s.column(v(side * 4.4, 0.2, z), 0.07, 3.6, STONE, Vec3::splat(0.3));
            s.block(v(side * 4.1, 3.8, z), v(0.8, 0.08, 0.08), STONE, Vec3::splat(0.3));
            s.block(v(side * 3.8, 3.7, z), v(0.3, 0.12, 0.2), WHITE | EMISSIVE, v(2.0, 1.4, 0.7));
            // The second on the left has a loose contact.
            let loose = post == 1 && side < 0.0 && random((shot.time * 11.0) as u32) > 0.6;
            s.lamp(v(side * 3.8, 3.5, z), 7.0, v(1.7, 1.0, 0.4) * if loose { 0.25 } else { 1.0 });
        }
    }
    for (at, color) in [(v(-5.8, 3.6, -1.6), v(2.0, 0.15, 0.8)), (v(5.8, 4.4, -5.0), v(0.1, 1.2, 2.0)), (v(-5.8, 4.8, -13.0), v(0.3, 2.0, 0.5))] {
        s.block(at, v(0.3, 2.0, 0.9), WHITE | EMISSIVE, color);
        let pulse = 0.65 + 0.2 * (shot.time * 2.0 + at.z).sin();
        s.lamp(at - v(at.x.signum() * 0.5, 0.0, 0.0), 6.0, color * pulse);
    }
    s.frame.globals.set_mirror(Vec3::ZERO, Vec3::Y, 0.75);
    s.frame.globals.set_shading(0.8, 0.5, 30.0);
    s.frame.globals.set_bloom(0.9, 0.5);
    s
}

/// A low sun through a row of columns.
fn temple(shot: &Shot) -> Scene {
    let sun = v(-0.75, 0.42, -0.5);
    let light = Light { ambient: v(0.2, 0.2, 0.28), dir: sun.normalize(), color: v(1.0, 0.68, 0.38) };
    let mut s = Scene::new(shot, 1.0, light, v(0.62, 0.36, 0.24), 90.0);
    s.block(v(0.0, -0.6, -10.0), v(160.0, 0.2, 160.0), STONE, v(0.9, 0.72, 0.5));
    for step in 0..3 {
        let grow = 2.0 - step as f32 * 0.8;
        s.block(v(0.0, -0.42 + step as f32 * 0.17, -4.0), v(9.0 + grow, 0.18, 21.0 + grow), STONE, ONE);
    }
    for i in 0..7 {
        for x in [-3.6, 3.6] {
            let at = v(x, 0.0, 4.5 - i as f32 * 2.9);
            if i == 2 && x > 0.0 {
                s.column(at, 0.45, 1.3, STONE, ONE);
                continue;
            }
            s.block(at + Vec3::Y * 0.12, v(1.2, 0.24, 1.2), STONE, ONE);
            s.column(at, 0.45, 4.6, STONE, ONE);
            s.block(at + Vec3::Y * 4.7, v(1.2, 0.3, 1.2), STONE, ONE);
        }
    }
    s.block(v(-3.6, 5.2, -4.2), v(1.3, 0.7, 19.0), STONE, ONE);
    s.block(v(3.6, 5.2, -8.0), v(1.3, 0.7, 11.4), STONE, ONE);
    for x in 0..4 {
        s.block(v(0.0, 5.65, -3.0 - x as f32 * 2.9), v(8.6, 0.3, 0.5), PLANKS, ONE);
    }
    s.block(v(0.0, 0.6, -10.0), v(1.6, 1.2, 1.6), STONE, ONE);
    let turn = Mat4::from_translation(v(0.0, 2.1 + (s.time * 1.2).sin() * 0.12, -10.0)) * Mat4::from_rotation_y(s.time * 0.5) * Mat4::from_rotation_x(0.6);
    s.moving(0).cube(&turn, Vec3::ZERO, Vec3::splat(1.0), TILES, v(1.5, 1.0, 0.4));
    let far = s.eye + sun.normalize() * 200.0;
    for (half, color) in [(75.0, v(0.6, 0.28, 0.1)), (14.0, v(2.0, 1.4, 0.8))] {
        sprite(&mut s.frame.add, s.right, s.up, far, half, 0.0, HALO | GLOWING | SKY, color.extend(1.0));
    }
    s.frame.globals.set_sun(sun, v(0.0, 0.0, -2.0), 20.0, 0.7);
    s.frame.globals.set_bloom(0.5, 0.75);
    s
}

/// Coloured spotlights on a polished floor.
fn stage(shot: &Shot) -> Scene {
    let mut s = Scene::new(shot, 0.95, night(), v(0.006, 0.006, 0.012), 60.0);
    s.block(v(0.0, -0.1, 0.0), v(18.0, 0.2, 14.0), PLANKS | MIRROR, Vec3::splat(0.9));
    s.block(v(0.0, 3.5, -5.0), v(18.0, 7.0, 0.3), BRICK, Vec3::splat(0.6));
    for step in 0..3 {
        let size = 4.6 - step as f32 * 1.2;
        s.block(v(0.0, 0.15 + step as f32 * 0.3, -1.0), v(size, 0.3, size * 0.8), TILES, ONE);
    }
    let turn = Mat4::from_translation(v(0.0, 2.1, -1.0)) * Mat4::from_rotation_y(s.time * 0.8) * Mat4::from_rotation_x(0.62);
    s.moving(0).cube(&turn, Vec3::ZERO, Vec3::splat(1.2), TILES, ONE);
    for x in [-6.0, 6.0] {
        s.block(v(x, 1.2, -3.0), v(1.5, 2.4, 1.2), PLANKS, Vec3::splat(0.4));
        for y in [0.7, 1.7] {
            s.block(v(x, y, -2.38), v(0.8, 0.8, 0.05), WHITE, Vec3::splat(0.15));
        }
    }
    s.block(v(0.0, 5.9, -2.0), v(15.0, 0.15, 0.15), STONE, Vec3::splat(0.4));
    let colors = [v(2.0, 0.15, 0.3), v(1.8, 0.8, 0.1), v(0.2, 1.7, 0.5), v(0.1, 0.8, 2.0), v(1.1, 0.2, 2.0)];
    for (i, color) in colors.into_iter().enumerate() {
        let x = i as f32 * 3.0 - 6.0;
        s.spot(v(x, 5.7, -2.0), v(-x * 0.55 + (s.time * 0.9 + x).sin() * 1.4, 0.0, 1.0 + (s.time * 0.7 + x * 2.0).cos()), 0.2, color);
    }
    s.frame.globals.set_mirror(Vec3::ZERO, Vec3::Y, 0.6);
    s.frame.globals.set_shading(0.9, 0.9, 40.0);
    s.frame.globals.set_bloom(1.0, 0.5);
    s
}

/// Settled and falling snow around a cabin, under the moon.
fn snow(shot: &Shot) -> Scene {
    let moon = v(0.55, 0.6, 0.45);
    let light = Light { ambient: v(0.16, 0.2, 0.32), dir: moon.normalize(), color: v(0.3, 0.38, 0.55) };
    let mut s = Scene::new(shot, 0.95, light, v(0.05, 0.07, 0.13), 60.0);
    s.block(v(0.0, -0.1, 0.0), v(90.0, 0.2, 90.0), STONE, v(0.6, 0.7, 0.6));
    s.block(v(0.0, 1.3, 0.0), v(5.0, 2.6, 4.0), PLANKS, v(0.7, 0.55, 0.45));
    for side in [-1.0, 1.0] {
        let roof = Mat4::from_translation(v(0.0, 3.35, side * 1.25)) * Mat4::from_rotation_x(side * 0.6);
        s.build(0).cube(&roof, Vec3::ZERO, v(5.8, 0.18, 3.1), PLANKS, Vec3::splat(0.6));
        for step in 0..6 {
            let y = 2.6 + step as f32 * 0.24 + 0.12;
            s.block(v(side * 2.4, y, 0.0), v(0.18, 0.24, 3.8 - step as f32 * 0.68), PLANKS, v(0.7, 0.55, 0.45));
        }
    }
    s.block(v(-1.5, 4.0, -0.8), v(0.6, 1.8, 0.6), BRICK, ONE);
    s.block(v(0.2, 1.0, 2.02), v(0.9, 2.0, 0.08), PLANKS, v(0.35, 0.2, 0.15));
    for at in [v(-1.5, 1.5, 2.02), v(1.6, 1.5, 2.02)] {
        s.block(at, v(0.9, 0.8, 0.06), WHITE | EMISSIVE, v(1.6, 0.95, 0.35));
        s.frame.globals.add_light(at + v(0.0, -0.3, 1.0), 4.5, v(1.4, 0.75, 0.25));
    }
    s.block(v(2.51, 1.5, 0.2), v(0.06, 0.8, 0.9), WHITE | EMISSIVE, v(1.6, 0.95, 0.35));
    s.frame.globals.add_light(v(3.5, 1.2, 0.2), 4.5, v(1.4, 0.75, 0.25));
    for tree in 0..34 {
        let (a, far) = (random(tree) * TAU, 6.5 + random(tree + 100) * 20.0);
        let at = v(a.cos() * far, 0.0, a.sin() * far - 3.0);
        // Not in front of the camera.
        if at.z > 3.0 && at.x > -3.0 {
            continue;
        }
        let high = 3.0 + random(tree + 200) * 3.0;
        s.column(at, 0.16, high * 0.4, PLANKS, Vec3::splat(0.4));
        let stand = Mat4::from_translation(at) * Mat4::from_rotation_x(-FRAC_PI_2);
        for layer in 0..3 {
            let (low, wide) = (high * (0.22 + layer as f32 * 0.24), 1.35 - layer as f32 * 0.35);
            s.build(0).turned(&stand, Vec2::ZERO, &[(low, wide), (low + high * 0.36, 0.0)], 8, STONE, v(0.2, 0.42, 0.28));
        }
    }
    // One box of flakes, repeated in all directions around the camera.
    for i in 0..1100 {
        let (box_, t) = (v(22.0, 14.0, 22.0), s.time);
        let sway = (t * 0.8 + i as f32).sin() * 0.3;
        let at = v(random(i), random(i + 2000), random(i + 4000)) * box_ + v(sway + t * 0.4, -t * (0.9 + 0.5 * random(i + 6000)), 0.0);
        let near = (at - s.eye).rem_euclid(box_) - box_ * 0.5;
        if near.length() > 1.5 && near.y + s.eye.y > 0.0 {
            sprite(&mut s.frame.blend, s.right, s.up, s.eye + near, 0.025, 0.0, WHITE | GLOWING, Vec4::new(0.75, 0.82, 0.95, 0.9));
        }
    }
    for i in 0..9 {
        let i = i as f32 + (s.time * 0.8).fract();
        let at = v(-1.5 + i * 0.16, 5.1 + i * 0.42, -0.8);
        let color = Vec4::new(0.3, 0.33, 0.4, (0.45 - i * 0.05) * i.min(1.0));
        sprite(&mut s.frame.blend, s.right, s.up, at, 0.35 + i * 0.13, 0.0, HALO | GLOWING, color);
    }
    s.frame.globals.spread[2] = 0.85;
    s.frame.globals.set_sun(moon, Vec3::ZERO, 16.0, 0.6);
    s.frame.globals.set_bloom(0.8, 0.6);
    s
}

/// The infection eats its way through a hall.
fn infection(shot: &Shot) -> Scene {
    let light = Light { ambient: v(0.16, 0.15, 0.17), dir: v(0.3, 0.9, 0.35).normalize(), color: v(0.12, 0.12, 0.14) };
    let mut s = Scene::new(shot, 1.1, light, v(0.004, 0.012, 0.008), 45.0);
    s.block(v(0.0, -0.1, -6.0), v(8.0, 0.2, 30.0), TILES | WORLD, Vec3::splat(0.8));
    s.block(v(0.0, 4.1, -6.0), v(8.0, 0.2, 30.0), STONE | WORLD, Vec3::splat(0.7));
    for x in [-4.1, 4.1] {
        s.block(v(x, 2.0, -6.0), v(0.2, 4.0, 30.0), BRICK | WORLD, ONE);
        for i in 0..6 {
            s.block(v(x * 0.9, 2.0, 5.0 - i as f32 * 4.0), v(0.6, 4.0, 0.6), STONE | WORLD, ONE);
        }
    }
    s.block(v(0.0, 2.0, -21.0), v(8.0, 4.0, 0.2), BRICK | WORLD, ONE);
    for (at, side) in [(v(1.9, 0.5, 2.0), 1.0), (v(2.4, 0.4, 0.6), 0.8), (v(1.9, 1.35, 2.0), 0.7), (v(-2.4, 0.5, -2.0), 1.0)] {
        s.block(at, Vec3::splat(side), PLANKS | WORLD, ONE);
    }
    for i in 0..3 {
        let z = 3.5 - i as f32 * 7.0;
        s.block(v(0.0, 3.95, z), v(1.8, 0.08, 0.35), WHITE | EMISSIVE, v(1.6, 1.5, 1.2));
        s.frame.globals.add_light(v(0.0, 3.5, z), 6.5, v(1.0, 0.92, 0.75));
    }
    s.lamp(v(1.0, 1.6, -13.0), 9.0, v(0.1, 1.6, 0.5));
    let grow = (s.time * 0.25 - 0.75).cos() * 3.0;
    let g = &mut s.frame.globals;
    g.spread[0] = 2.0;
    g.spread[1] = 9.0;
    g.circles[0] = [1.5, -13.0, 12.0 + grow, 0.0];
    g.circles[1] = [3.0, 0.0, 7.0 + grow, 0.0];
    // The "display" suffers too: colour split, scanlines, noise.
    g.post[0] = [0.25, 0.35, 0.1, 0.0];
    g.post[1][0] = 0.12;
    g.set_shading(0.7, 0.4, 30.0);
    g.set_bloom(0.9, 0.5);
    s
}

/// Glowing cubes that hang over black water.
fn neon(shot: &Shot) -> Scene {
    let mut s = Scene::new(shot, 0.95, night(), v(0.01, 0.006, 0.028), 80.0);
    s.block(v(0.0, -0.1, 0.0), v(120.0, 0.2, 120.0), STONE | MIRROR, Vec3::splat(0.35));
    for i in 0..12 {
        let a = i as f32 / 12.0;
        let turn = a * TAU + (s.time - 3.0) * 0.25;
        // Around the colour wheel.
        let hue = |shift: f32| ((a * TAU + shift).cos() * 0.5 + 0.5).powi(2);
        let color = v(hue(0.0), hue(2.1), hue(4.2)) * 1.8 + 0.08;
        let at = v(turn.cos() * 4.6, 2.3 + (turn * 2.0).sin() * 0.7, turn.sin() * 4.6 - 2.0);
        let m = Mat4::from_translation(at) * Mat4::from_rotation_y(turn * 1.7) * Mat4::from_rotation_x(turn);
        s.moving(EMISSIVE).cube(&m, Vec3::ZERO, Vec3::splat(0.5), WHITE, color);
        s.lamp(at, 5.0, color);
    }
    s.column(v(0.0, 0.0, -2.0), 0.9, 3.4, STONE, ONE);
    s.block(v(0.0, 3.5, -2.0), v(2.4, 0.3, 2.4), TILES, ONE);
    for i in 0..60 {
        let (a, far, high) = (i as f32 / 60.0 * TAU, 36.0 + random(i) * 9.0, 3.0 + random(i + 7) * 11.0);
        s.block(v(a.cos() * far, high / 2.0, a.sin() * far), v(3.0, high, 3.0), WHITE, v(0.25, 0.2, 0.6));
    }
    for i in 0..700 {
        let (a, y) = (random(i) * TAU, 0.05 + 0.95 * random(i + 1000));
        let flat = (1.0 - y * y).sqrt();
        let to = v(a.cos() * flat, y, a.sin() * flat);
        let right = to.cross(Vec3::Y).normalize_or(Vec3::X);
        let glow = (0.3 + 0.7 * random(i + 600)) * (0.8 + 0.2 * (s.time * 2.0 + i as f32).sin());
        sprite(&mut s.frame.add, right, right.cross(to), s.eye.with_y(0.0) + to * 200.0, 0.4, 0.0, WHITE | GLOWING | SKY, Vec4::new(glow, glow, glow * 1.2, 1.0));
    }
    s.frame.globals.set_mirror(Vec3::ZERO, Vec3::Y, 0.9);
    s.frame.globals.set_shading(1.0, 0.6, 24.0);
    s.frame.globals.set_bloom(1.3, 0.35);
    s
}

