//! Three stone basins in a cellar. Slime, water and lava pour in at the back and spill over in front.
use super::*;
use hotn::collide::{Body, World};
use hotn::liquid::Liquid;
use std::cell::RefCell;

/// Paint for the balls, because lamps light the texture and not the tint.
const RED: u32 = HALO + 18;
/// Middle of each basin, from left to right.
const X: [f32; 3] = [-2.5, 0.0, 2.5];
/// Size of a drop.
const DROP: f32 = 0.12;
/// Where the pipes end.
const PIPE: Vec3 = v(0.0, 2.45, -1.02);
/// How many balls swim in the water.
const BALLS: usize = 3;
const STEP: f32 = 1.0 / 60.0;
/// Seconds until everything flows.
const WARM: f32 = 1.5;

pub fn textures() -> Vec<Vec<u8>> {
    vec![hotn::texture::checker([235, 60, 45], [240, 236, 225], 4)]
}

/// The liquids and what swims in them. They depend on what was before, so they are kept from picture to picture.
struct Flow {
    time: f32,
    world: World,
    liquids: [Liquid; 3],
}

thread_local!(static FLOW: RefCell<Option<Flow>> = const { RefCell::new(None) });

impl Flow {
    fn new(time: f32) -> Flow {
        let mut stones = vec![];
        let mut b = Builder::new(&mut stones, night());
        walls(&mut |at, size, _| b.block(at, size, WHITE, ONE));
        let mut world = World::from_level(&hotn::mesh::Level::from_triangles(&stones));
        for i in 0..BALLS {
            world.add(Body::ball(v(X[1] - 0.4 + 0.4 * i as f32, 1.6 + 0.9 * i as f32, -0.45), 0.27 - 0.03 * i as f32));
        }
        let new = |i: usize, make: fn(&World, Vec3, Vec3, f32) -> Liquid| {
            let mut l = make(&world, v(X[i] - 1.2, -0.45, -1.4), v(X[i] + 1.2, 3.5, 2.2), DROP);
            l.fill(v(X[i] - 0.72, 0.8, -1.18), v(X[i] + 0.72, 1.42, -0.02));
            l
        };
        let mut slime = new(0, Liquid::slime);
        slime.thick = 0.42;
        let mut lava = new(2, Liquid::lava);
        lava.thick = 0.5;
        Flow { time, liquids: [slime, new(1, Liquid::water), lava], world }
    }

    /// One step. The guests move by themselves, but the liquids carry them too.
    fn step(&mut self, guests: &mut [Body]) {
        self.time += STEP;
        let near = |b: &Body| b.pos.x.abs() < 4.0 && b.pos.z.abs() < 2.8 && b.pos.y.abs() < 4.0;
        let bodies = &mut self.world.bodies;
        bodies.truncate(BALLS);
        bodies.extend(guests.iter().filter(|b| near(b)).map(|b| Body { fixed: true, ..*b }));
        self.world.step(STEP);
        let bodies = &mut self.world.bodies;
        for (b, guest) in bodies[BALLS..].iter_mut().zip(guests.iter().filter(|b| near(b))) {
            *b = *guest;
        }
        // Whoever went over the edge comes back from above.
        for b in &mut bodies[..BALLS] {
            if b.pos.y < 0.0 && b.speed.length() < 0.6 {
                *b = Body::ball(v(X[1] - 0.35, 3.6, -0.4), b.radius);
            }
        }
        for (i, l) in self.liquids.iter_mut().enumerate() {
            let wide = [0.17, 0.20, 0.17][i];
            l.pour(PIPE + Vec3::X * X[i], wide, v(0.0, -1.1, 1.0), STEP);
            l.step(STEP, bodies);
        }
        for (b, guest) in bodies[BALLS..].iter().zip(guests.iter_mut().filter(|b| near(b))) {
            guest.speed = b.speed;
        }
    }

    /// Goes on from the last picture. After a jump in time it starts again, a little earlier.
    fn run<'a>(flow: &'a mut Option<Flow>, time: f32, guests: &mut [Body]) -> &'a mut Flow {
        let begin = time - WARM;
        if !flow.as_ref().is_some_and(|f| (begin..=time + STEP).contains(&f.time)) {
            let f = flow.insert(Flow::new(begin));
            (0..(WARM / STEP) as u32).for_each(|_| f.step(&mut []));
        }
        let f = flow.as_mut().unwrap();
        for _ in 0..6 {
            if f.time + STEP * 0.5 < time {
                f.step(guests);
            }
        }
        // A computer that is too slow gets slow motion, and not ever more to do.
        f.time = f.time.max(time - STEP);
        f
    }
}

/// Moves the liquids along with someone who walks around, and with the balls they throw.
pub fn swim(time: f32, bodies: &mut [Body]) {
    FLOW.with_borrow_mut(|flow| {
        Flow::run(flow, time, bodies);
    });
}

/// Everything that is made of stone: where, how large, and what it looks like.
fn walls(block: &mut dyn FnMut(Vec3, Vec3, u32)) {
    // The floor, with a drain across.
    block(v(0.0, -0.4, 7.25), v(16.0, 0.8, 12.0), STONE | MIRROR);
    block(v(0.0, -0.4, -4.65), v(16.0, 0.8, 10.0), STONE);
    block(v(0.0, -0.7, 0.8), v(16.0, 0.2, 1.0), STONE);
    for x in X {
        block(v(x, 0.4, -0.6), v(1.8, 0.8, 1.5), BRICK);
        for side in [-1.0, 1.0] {
            block(v(x + side * 0.825, 1.075, -0.6), v(0.15, 0.55, 1.5), STONE);
            block(v(x + side * 0.5, 1.075, 0.075), v(0.5, 0.55, 0.15), STONE);
        }
        block(v(x, 1.075, -1.275), v(1.5, 0.55, 0.15), STONE);
        // What spills over runs off a lip.
        block(v(x, 0.95, 0.15), v(0.5, 0.3, 0.3), STONE);
    }
    block(v(0.0, 2.5, -1.75), v(16.0, 5.0, 0.8), BRICK);
}

pub fn draw(shot: &Shot) -> Scene {
    let mut s = Scene::new(shot, 1.0, night(), v(0.010, 0.012, 0.022), 40.0);
    walls(&mut |at, size, tex| s.block(at, size, tex, Vec3::splat(if tex == BRICK { 0.8 } else { 1.0 })));
    for side in [-1.0, 1.0] {
        s.block(v(side * 8.2, 2.5, 5.0), v(0.4, 5.0, 16.0), BRICK, Vec3::splat(0.6));
        s.column(v(side * 5.6, 0.0, 2.6), 0.42, 5.0, STONE, ONE);
    }
    s.block(v(0.0, 2.5, 13.2), v(16.0, 5.0, 0.4), BRICK, Vec3::splat(0.5));
    s.block(v(0.0, 5.1, 5.0), v(17.0, 0.2, 17.0), PLANKS, Vec3::splat(0.4));
    if !s.moving_only {
        for x in X {
            // The pipe looks out of the wall, a little downwards.
            let m = Mat4::from_translation(v(x, PIPE.y + 0.26, -1.4)) * Mat4::from_rotation_x(0.75);
            let shape = [(0.0, 0.25), (0.42, 0.25), (0.42, 0.30), (0.50, 0.30), (0.50, 0.21), (0.2, 0.21), (0.2, 0.0)];
            let mut b = s.build(0);
            b.density = 2.0;
            b.turned(&m, Vec2::ZERO, &shape, 14, STONE, v(0.62, 0.60, 0.66));
        }
    }

    FLOW.with_borrow_mut(|flow| {
        let f = Flow::run(flow, shot.time, &mut []);
        for body in &f.world.bodies[..BALLS] {
            let mut b = Scene::builder(&mut s.frame.solid, s.light, 0);
            b.ball(body, RED, ONE);
        }
        let mut order = [0, 1, 2];
        order.sort_by(|a, b| (X[*b] - s.eye.x).abs().total_cmp(&(X[*a] - s.eye.x).abs()));
        for i in order {
            f.liquids[i].draw(&mut s.frame, Light { ambient: v(0.16, 0.18, 0.24), dir: Vec3::Y, color: v(0.10, 0.11, 0.14) });
        }
    });

    let flicker = 1.0 + 0.10 * (s.time * 7.0).sin() * (s.time * 4.3).cos();
    let g = &mut s.frame.globals;
    g.add_light(v(X[2], 1.75, 0.0), 4.6, v(1.5, 0.50, 0.11) * flicker);
    g.add_light(v(X[2], 0.35, 1.3), 3.2, v(1.5, 0.42, 0.08) * flicker);
    g.add_light(v(X[0], 1.7, 0.3), 3.4, v(0.30, 1.05, 0.18));
    g.add_light(v(X[0], 0.3, 1.5), 2.4, v(0.18, 0.70, 0.10));
    s.spot(v(-0.3, 4.9, 2.6), v(X[1], 0.9, -0.5), 0.36, v(0.85, 1.05, 1.35));
    s.spot(v(-3.6, 4.9, 2.8), v(X[0], 1.0, -0.4), 0.30, v(0.65, 0.75, 0.70));
    for side in [-1.0, 1.0] {
        s.lamp(v(side * 5.6, 3.0, 3.2), 5.5, v(1.0, 0.62, 0.30));
    }
    s.frame.globals.set_mirror(Vec3::ZERO, Vec3::Y, 0.55);
    s.frame.globals.set_puddles(0.6, 1.0);
    s.frame.globals.set_shading(0.8, 0.7, 24.0);
    s.frame.globals.set_bloom(0.55, 0.75);
    s
}
