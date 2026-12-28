//! Times the calls that fill a frame and move bodies. It needs no graphics card.
//!
//!     cargo run --release --example api
//!
//! The number behind each time is a checksum of the result. It has to stay the same if only the speed changes.
use hotn::prelude::*;
use std::hash::{DefaultHasher, Hasher};
use std::time::Instant;

/// Shapes in a frame. Only a few, so that the lists fit into the cache as those of a real frame do.
const N: u32 = 20;

/// Prints how long one call takes, in nanoseconds, from the best of many tries.
fn time(name: &str, calls: u32, mut work: impl FnMut() -> u64) {
    let (mut best, mut sum) = (f64::MAX, 0);
    for _ in 0..if calls == N { 200 } else { 8 } {
        let start = Instant::now();
        sum = work();
        best = best.min(start.elapsed().as_nanos() as f64 / calls as f64);
    }
    println!("{name:10} {best:9.0} ns  {sum:016x}");
}

fn sum(numbers: impl Iterator<Item = f32>) -> u64 {
    let mut h = DefaultHasher::new();
    numbers.for_each(|n| h.write_u32(n.to_bits()));
    h.finish()
}

fn drawn(f: &Frame) -> u64 {
    let all = [&f.solid, &f.add, &f.blend, &f.ui];
    sum(all.into_iter().flatten().flat_map(|v| [v.pos[0], v.pos[1], v.pos[2], v.uv[0], v.uv[1], f32::from_bits(v.tex), v.color[0], v.color[1], v.color[2], v.color[3]]))
}

/// A floor of tiles with blocks on it.
fn level() -> Level {
    Level::build(Light::day(), |b| {
        for x in -20..20 {
            for z in -20..20 {
                b.block(vec3(x as f32, -0.5, z as f32), Vec3::ONE, WHITE, Vec3::ONE);
                if (x * 7 + z * 3) % 11 == 0 {
                    b.block(vec3(x as f32, 0.3, z as f32), Vec3::splat(0.6), WHITE, Vec3::ONE);
                }
            }
        }
    })
}

fn main() {
    let mut f = Frame::default();
    let mut draw = |name: &str, work: &dyn Fn(&mut Frame, f32)| {
        time(name, N, || {
            f.clear();
            f.look(&Camera::new(vec3(2.0, 1.5, 4.0), Vec3::ZERO), (480.0, 270.0));
            (0..N).for_each(|i| work(&mut f, i as f32));
            // Only a part, because the checksum should not be what is timed.
            f.solid.len() as u64 ^ (f.add.len() as u64) << 20 ^ (f.ui.len() as u64) << 40
        });
        println!("{:27}{:016x}", "", drawn(&f));
    };
    let turned = |i: f32| Mat4::from_rotation_y(i) * Mat4::from_translation(vec3(i, 0.0, 1.0));
    draw("block", &|f, i| f.shapes(Light::day()).block(vec3(i, 0.0, 0.0), Vec3::ONE, WHITE, Vec3::ONE));
    draw("cube", &|f, i| f.shapes(Light::day()).cube(&turned(i), Vec3::ZERO, vec3(1.0, 2.0, 0.5), WHITE, vec3(0.5, 0.6, 0.7)));
    draw("sphere", &|f, i| f.shapes(Light::day()).sphere(&turned(i), 0.4, WHITE, Vec3::ONE));
    let profile = [(-1.0, 0.0), (-0.5, 0.5), (0.5, 0.4), (1.0, 0.0)];
    draw("turned", &|f, i| f.shapes(Light::day()).turned(&turned(i), glam::Vec2::ZERO, &profile, 12, WHITE, Vec3::ONE));
    draw("glow", &|f, i| f.glow(vec3(i, 0.0, 0.0), 0.5, Vec3::ONE));
    draw("beam", &|f, i| f.beam(vec3(i, 0.0, 0.0), Vec3::ONE, 0.1, Vec3::ONE));
    draw("spotlight", &|f, i| { f.spotlight(vec3(i, 3.0, 0.0), Vec3::ZERO, 0.4, Vec3::ONE); });
    draw("label", &|f, i| f.overlay((480.0, 270.0)).label(i, 8.0, 1.0, [1.0; 4], "Score 1234, żółć!"));
    draw("neon", &|f, i| f.overlay((480.0, 270.0)).neon(i, 8.0, 1.0, [1.0, 0.2, 0.5], 1.0, "Open all night"));

    let level = level();
    time("new world", 1, || World::from_level(&level).bodies.len() as u64);
    let steps = |name: &str, balls: i32, wide: i32| {
        time(name, 60, || {
            let mut w = World::from_level(&level);
            for i in 0..balls {
                w.add(Body::ball(vec3((i % wide) as f32 * 0.7 - wide as f32 * 0.35, 1.0 + (i / wide / wide) as f32, (i / wide % wide) as f32 * 0.7 - wide as f32 * 0.35), 0.25));
            }
            w.add(Body::player(vec3(0.0, 1.0, 9.0)));
            for _ in 0..60 {
                w.step(1.0 / 60.0);
            }
            sum(w.bodies.iter().flat_map(|b| b.pos.to_array()))
        });
    };
    steps("10 balls", 10, 4);
    steps("100 balls", 100, 8);
    steps("1000 balls", 1000, 20);

    // A pool of 3000 drops that has calmed down, with a ball in it.
    let pool = Level::build(Light::day(), |b| {
        b.block(vec3(0.0, -0.1, 0.0), vec3(3.0, 0.2, 3.0), WHITE, Vec3::ONE);
        for side in [-1.4, 1.4] {
            b.block(vec3(side, 0.5, 0.0), vec3(0.2, 1.0, 3.0), WHITE, Vec3::ONE);
            b.block(vec3(0.0, 0.5, side), vec3(3.0, 1.0, 0.2), WHITE, Vec3::ONE);
        }
    });
    let mut world = World::from_level(&pool);
    world.add(Body::ball(vec3(0.0, 1.0, 0.0), 0.25));
    let mut water = Liquid::water(&world, vec3(-2.0, -0.5, -2.0), vec3(2.0, 3.0, 2.0), 0.12);
    water.fill(vec3(-1.3, 0.0, -1.3), vec3(1.3, 0.8, 1.3));
    let splash = |world: &mut World, water: &mut Liquid| {
        world.step(1.0 / 60.0);
        water.step(1.0 / 60.0, &mut world.bodies);
    };
    (0..60).for_each(|_| splash(&mut world, &mut water));
    // It goes on moving, so the checksum fits only as long as the number of tries is the same.
    time("water", 4, || {
        (0..4).for_each(|_| splash(&mut world, &mut water));
        sum(water.drops().flat_map(|d| d.to_array()))
    });
    time("draw water", 1, || {
        f.clear();
        f.look(&Camera::new(vec3(2.0, 1.5, 4.0), Vec3::ZERO), (480.0, 270.0));
        water.draw(&mut f, Light::day());
        f.blend.len() as u64
    });
    println!("{:27}{:016x}", "", drawn(&f));
}
