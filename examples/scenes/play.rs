//! A sunny yard full of balls, and what lets people walk, jump and throw balls in every scene.
use super::*;
use hotn::collide::{Body, World};

/// 16 colours in one texture, because lamps light the texture and not the tint.
const COLORS: u32 = HALO + 16;
const PAINTS: [Vec3; 16] = [
    v(0.93, 0.93, 0.90), v(0.92, 0.25, 0.22), v(0.98, 0.75, 0.15), v(0.20, 0.55, 0.95), v(0.25, 0.75, 0.40), v(0.95, 0.45, 0.70), v(0.98, 0.52, 0.16),
    v(0.55, 0.38, 0.85), v(0.30, 0.32, 0.38), v(0.62, 0.64, 0.68), v(0.15, 0.70, 0.70), v(0.85, 0.80, 0.70), v(0.45, 0.30, 0.22), v(0.12, 0.13, 0.18),
    v(0.70, 0.85, 0.35), v(0.75, 0.88, 0.98),
];

/// How high the eyes are above the feet.
const EYES: f32 = 1.62;
/// Balls that run down the slopes at the back, over and over.
const RUNNERS: usize = 12;
/// More than this many thrown balls, and the oldest goes.
const THROWN: usize = 40;
const START: Vec3 = v(-3.6, 6.4, -11.4);
const POST: Vec3 = v(3.0, 0.0, -2.5);

pub fn textures() -> Vec<Vec<u8>> {
    vec![(0..TEX_SIZE * TEX_SIZE).flat_map(|i| {
        let (x, y) = (i % TEX_SIZE, i / TEX_SIZE);
        let cell = TEX_SIZE / 4;
        let c = PAINTS[y / cell * 4 + x / cell] * (0.93 + 0.07 * random((x / 2 + y / 2 * 131) as u32)) * 255.0;
        [c.x as u8, c.y as u8, c.z as u8, 255]
    }).collect()]
}

fn paint(vertices: &mut [Vertex], color: usize) {
    for p in vertices {
        let at = |uv: f32, cell: usize| (cell as f32 + 0.15 + 0.7 * uv.rem_euclid(1.0)) / 4.0;
        (p.uv, p.tex) = ([at(p.uv[0], color % 4), at(p.uv[1], color / 4)], COLORS);
    }
}

fn ball(s: &mut Scene, body: &Body, color: usize) {
    const RINGS: usize = 7;
    const SIDES: usize = 12;
    let m = Mat4::from_scale_rotation_translation(Vec3::splat(body.radius), body.turn, body.pos);
    let at = |ring: usize, side: usize| {
        let (up, around) = ((ring as f32 / RINGS as f32 - 0.5) * PI, side as f32 / SIDES as f32 * TAU);
        v(up.cos() * around.sin(), up.sin(), up.cos() * around.cos())
    };
    let mut b = s.moving(0);
    for ring in 0..RINGS {
        for side in 0..SIDES {
            let quad = [at(ring, side), at(ring, side + 1), at(ring + 1, side + 1), at(ring + 1, side)];
            let quad = match ring {
                0 => vec![quad[0], quad[2], quad[3]],
                _ if ring == RINGS - 1 => vec![quad[0], quad[1], quad[2]],
                _ => quad.to_vec(),
            };
            let from = b.out.len();
            b.face(&m, &quad, &[Vec2::splat(0.5); 4], WHITE, ONE);
            // Striped, or nobody would see it roll.
            let white = side / 2 % 2 == 0 && ring > 0 && ring < RINGS - 1;
            paint(&mut b.out[from..], if white { 0 } else { color });
        }
    }
}

/// Stairs, slopes, a lift and a turning arm in the sun.
pub fn draw(shot: &Shot) -> Scene {
    let sun = v(0.55, 0.75, 0.5);
    let light = Light { ambient: v(0.42, 0.47, 0.58), dir: sun.normalize(), color: v(0.75, 0.68, 0.52) };
    let mut s = Scene::new(shot, 1.1, light, v(0.42, 0.66, 0.90), 120.0);
    let still = |s: &mut Scene, m: Mat4, size: Vec3, color: usize| if !s.moving_only {
        let from = s.mesh.len();
        s.build(0).cube(&m, Vec3::ZERO, size, WHITE, ONE);
        paint(&mut s.mesh[from..], color);
    };
    let at = Mat4::from_translation;
    s.block(v(0.0, -0.5, -2.0), v(24.0, 1.0, 22.0), TILES, v(0.95, 0.92, 0.85));
    still(&mut s, at(v(0.0, -0.8, -2.0)), v(300.0, 0.4, 300.0), 14);
    for (p, size) in [
        (v(-12.2, 0.7, -2.0), v(0.4, 1.4, 22.8)), (v(12.2, 0.7, -2.0), v(0.4, 1.4, 22.8)), (v(0.0, 0.7, 9.2), v(24.0, 1.4, 0.4)),
        (v(0.0, 3.5, -12.2), v(24.8, 7.0, 0.4)),
    ] {
        s.block(p, size, BRICK, v(1.1, 1.0, 0.95));
        still(&mut s, at(p + Vec3::Y * (size.y / 2.0 + 0.06)), size.with_y(0.12) + v(0.16, 0.0, 0.16), 11);
    }
    // Up the stairs, over the top and down the slope.
    for i in 0..8 {
        let high = (i + 1) as f32 * 0.25;
        still(&mut s, at(v(-9.5, high / 2.0, 3.4 - i as f32 * 0.4)), v(3.0, high, 0.4), 1 + i % 7);
    }
    still(&mut s, at(v(-9.5, 1.0, -1.1)), v(3.0, 2.0, 2.6), 3);
    let tilt = (2.0f32 / 5.0).atan();
    let slope = at(v(-9.5, 1.0, -4.9)) * Mat4::from_rotation_x(-tilt) * at(v(0.0, -0.1, 0.0));
    still(&mut s, slope, v(3.0, 0.2, 5.0f32.hypot(2.0)), 6);
    // Three slopes that lead balls down the wall, each the other way.
    for i in 0..3 {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let m = at(v(-0.5 * side, 5.2 - i as f32 * 1.55, -11.4)) * Mat4::from_rotation_z(-0.13 * side);
        still(&mut s, m, v(8.0, 0.12, 1.2), 1 + i as usize * 2);
        still(&mut s, m * at(v(0.0, 0.15, 0.62)), v(8.0, 0.3, 0.06), 0);
    }
    for x in [-5.2, 5.2] {
        let high = if x > 0.0 { 4.6 } else { 6.6 };
        still(&mut s, at(v(x, 6.6 - high / 2.0, -11.4)), v(0.16, high, 1.3), 9);
    }
    for (p, high, color) in [(v(6.5, 0.0, -7.0), 0.5, 5), (v(7.9, 0.0, -7.0), 1.0, 7), (v(9.3, 0.0, -7.0), 1.5, 4), (v(-2.0, 0.0, -5.5), 0.8, 2), (v(-4.6, 0.0, 4.5), 0.35, 10)] {
        still(&mut s, at(p + Vec3::Y * (high / 2.0)), v(1.3, high, 1.3), color);
    }
    s.column(POST, 0.22, 0.75, STONE, ONE);
    // What moves pushes everybody aside, without a word about it anywhere.
    let arm = at(POST + Vec3::Y * 0.35) * Mat4::from_rotation_y(s.time * 0.9);
    let up = (0.5 - 0.5 * (s.time * 0.7).cos()) * 2.0;
    for (m, size, color) in [(arm, v(6.6, 0.3, 0.24), 1), (at(v(9.5, up - 1.35, 2.0)), v(2.4, 3.0, 2.4), 2)] {
        let from = s.frame.solid.len();
        s.moving(0).cube(&m, Vec3::ZERO, size, WHITE, ONE);
        paint(&mut s.frame.solid[from..], color);
    }
    s.frame.globals.set_sun(sun, v(0.0, 0.0, -3.0), 18.0, 0.55);
    s.frame.globals.set_bloom(0.25, 0.9);
    s
}

/// Everything in a scene that can bump into something. The first body is the player.
pub struct Game {
    pub world: World,
    pub flying: bool,
    /// Of each body.
    colors: Vec<usize>,
    /// The balls that the scene itself brings.
    own: usize,
    clock: f32,
    next: usize,
    thrown: usize,
    /// The eyes follow the feet a little later, so that stairs do not shake the picture.
    lag: f32,
}

impl Game {
    /// `level` is what `Scene::level` gives.
    pub fn new(scene: &str, start: Vec3, level: &(Vec<LevelVertex>, Vec<u32>)) -> Game {
        let mut world = World::new(&level.0, &level.1);
        if scene != "city" {
            // Finds the ground, and lets it go on where the scene ends.
            world.bodies.push(Body::player(start));
            (0..180).for_each(|_| world.step(1.0 / 60.0));
            let b = world.bodies[0];
            // The stage begins behind its own edge.
            let y = if b.grounded { b.foot().y } else { 0.0 } - 0.02;
            let (mut vertices, mut indices) = level.clone();
            let from = vertices.len() as u32;
            let corners = [[-999.0, y, 999.0], [999.0, y, 999.0], [999.0, y, -999.0], [-999.0, y, -999.0]];
            vertices.extend(corners.map(|p| LevelVertex::new(p, [0.0; 2], WHITE, [0.0; 3], [0.0; 3], 9.0, [0.0, 9.0], 0.0)));
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| from + i));
            world = World::new(&vertices, &indices);
        }
        // Nobody is there until someone takes over.
        world.bodies.push(Body { fixed: true, ..Body::player(v(0.0, -1000.0, 0.0)) });
        if scene == "play" {
            for i in 0..RUNNERS {
                world.bodies.push(Body::ball(v(-6.0 + i as f32, 1.0, 1.5 + random(i as u32 + 9) * 5.0), 0.2 + 0.05 * (i % 3) as f32));
            }
            for i in 0..14 {
                let at = v(random(i) * 16.0 - 6.0, 1.5 + random(i + 50) * 3.0, random(i + 90) * 10.0 - 7.0);
                world.bodies.push(Body::ball(at, 0.22 + 0.4 * random(i + 20).powi(2)));
            }
        }
        let colors = (0..world.bodies.len()).map(|i| 1 + i % 7).collect();
        Game { own: world.bodies.len(), world, flying: false, colors, clock: 0.0, next: 0, thrown: 0, lag: 0.0 }
    }

    /// Someone takes over, with their eyes here.
    pub fn enter(&mut self, eye: Vec3, flying: bool) {
        self.flying = flying;
        self.lag = 0.0;
        self.world.bodies[0] = if flying {
            Body { gravity: 0.0, bounce: 0.0, grip: 0.0, ..Body::ball(eye, 0.3) }
        } else {
            // A little higher, so that nobody starts with their feet in the ground.
            Body::player(eye - Vec3::Y * (EYES - 0.3))
        };
    }

    pub fn eye(&self) -> Vec3 {
        let b = &self.world.bodies[0];
        if self.flying { b.pos } else { b.foot() + Vec3::Y * (EYES + self.lag) }
    }

    /// How fast the player wants to go. Walking, `go.y` above 0 jumps.
    pub fn go(&mut self, go: Vec3) {
        let b = &mut self.world.bodies[0];
        if self.flying {
            b.speed = go;
        } else {
            (b.speed.x, b.speed.z) = (go.x, go.z);
            if go.y > 0.0 && b.grounded {
                b.speed.y = 4.8;
            }
        }
    }

    pub fn throw(&mut self, ahead: Vec3) {
        let mut b = Body::ball(self.eye() + ahead * 0.75 - Vec3::Y * 0.1, 0.2);
        b.speed = ahead * 14.0 + self.world.bodies[0].speed * 0.5;
        if !self.world.is_free(&b) {
            return;
        }
        if self.world.bodies.len() - self.own >= THROWN {
            self.remove(self.own);
        }
        self.world.bodies.push(b);
        self.colors.push(1 + self.thrown % 7);
        self.thrown += 1;
    }

    fn remove(&mut self, i: usize) {
        self.world.bodies.remove(i);
        self.colors.remove(i);
    }

    pub fn step(&mut self, seconds: f32) {
        if self.own > 1 {
            self.clock += seconds;
            // What leaves the yard drops into the middle again. Large balls would jam the slopes.
            for b in self.world.bodies[1..self.own].iter_mut().filter(|b| b.pos.x.abs() > 12.5 || b.pos.z > 9.6) {
                (b.pos, b.speed) = (v(-1.0, 5.0, 2.0), Vec3::ZERO);
            }
            if self.clock > 1.1 {
                self.clock = 0.0;
                self.next = self.next % RUNNERS + 1;
                let b = &mut self.world.bodies[self.next];
                (b.pos, b.speed) = (START, Vec3::ZERO);
            }
        }
        let foot = self.world.bodies[0].foot().y;
        self.world.step(seconds);
        let b = &self.world.bodies[0];
        let moved = b.foot().y - foot;
        self.lag *= (-12.0 * seconds).exp();
        if b.grounded && moved.abs() > 0.05 {
            self.lag = (self.lag - moved).clamp(-0.45, 0.45);
        }
        for i in (self.own..self.world.bodies.len()).rev() {
            if self.world.bodies[i].pos.y < -20.0 {
                self.remove(i);
            }
        }
    }

    /// Adds the balls to the picture. What moves in the scene pushes from here on.
    pub fn draw(&mut self, s: &mut Scene) {
        self.world.set_moving(&s.frame.solid);
        for (b, color) in self.world.bodies.iter().zip(&self.colors).skip(1) {
            ball(s, b, *color);
        }
    }

    /// Lets time pass without a picture, up to the time of the shot.
    pub fn run(&mut self, shot: &Shot, seconds: f32) {
        const STEP: f32 = 1.0 / 60.0;
        let count = (seconds / STEP) as u32;
        for i in 0..count {
            let time = shot.time - (count - i) as f32 * STEP;
            self.world.set_moving(&draw(&Shot { time, moving_only: true, ..*shot }).frame.solid);
            self.step(STEP);
        }
    }
}
