//! That nobody passes through anything in the scenes of the examples.
#[allow(dead_code)]
#[path = "../examples/scenes/mod.rs"]
mod scenes;
use glam::Vec3;
use scenes::liquid;
use scenes::play::Game;
use scenes::{Shot, SCENES};

const STEP: f32 = 1.0 / 60.0;

fn shot(eye: Vec3, time: f32, moving_only: bool) -> Shot {
    Shot { size: (480.0, 270.0), time, eye, ahead: Vec3::NEG_Z, roll: 0.0, moving_only }
}

#[test]
fn every_scene_holds_a_player() {
    for (name, eye, _, scene) in SCENES {
        let level = scene(&shot(eye, 0.0, false)).level();
        for way in 0..8 {
            let (s, c) = (way as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let mut game = Game::new(name, eye, &level);
            game.enter(eye, false);
            let mut walked = 0.0;
            for i in 0..420 {
                game.draw(&mut scene(&shot(eye, i as f32 * STEP, true)));
                // The city begins in the air, and the walk goes on from where someone lands.
                game.go(if game.world.bodies[0].grounded { Vec3::new(s, 0.0, c) * 3.0 } else { Vec3::ZERO });
                let before = game.world.bodies[0].pos;
                game.step(STEP);
                let b = game.world.bodies[0];
                let step = b.pos.distance(before);
                assert!(step < 1.1, "{name}, way {way}: thrown {step} m from {before} at step {i}");
                assert!(b.foot().y > -2.0, "{name}, way {way}: fell through the ground at {}", b.pos);
                walked += step;
            }
            assert!(walked > 1.0, "{name}, way {way}: cannot move at {}", game.world.bodies[0].pos);
        }
    }
}

#[test]
fn balls_stay_in_the_yard() {
    let (name, eye, _, scene) = SCENES[9];
    let mut game = Game::new(name, eye, &scene(&shot(eye, 0.0, false)).level());
    game.enter(eye, false);
    let mut low = 0;
    for i in 0..60 * 60 {
        game.draw(&mut scene(&shot(eye, i as f32 * STEP, true)));
        if i % 30 == 0 {
            let a = i as f32 * 0.02;
            game.throw(Vec3::new(a.sin() * 0.9, 0.2, -a.cos() * 0.9).normalize());
        }
        game.step(STEP);
        for (n, b) in game.world.bodies.iter().enumerate().take(27) {
            assert!(b.pos.y > -0.9 + b.radius, "ball {n} is in the ground at {}", b.pos);
            assert!(b.pos.z > -12.0, "ball {n} is behind the wall at {}", b.pos);
        }
        let waiting = game.world.bodies[1..=12].iter().filter(|b| b.pos.y > 2.0).count();
        assert!(waiting < 9, "{waiting} balls are stuck on the slopes after {i} steps");
        low += (game.world.bodies[1].pos.y < 0.5) as u32;
    }
    assert!(low > 300, "the balls get stuck on their way down");
}

#[test]
fn thrown_balls_swim_in_the_basins() {
    let (name, eye, _, scene) = SCENES[11];
    let mut game = Game::new(name, eye, &scene(&shot(eye, 0.0, false)).level());
    // Someone stands right behind the lava and drops a ball in.
    game.enter(Vec3::new(2.2, 2.6, 0.8), true);
    game.throw(Vec3::new(0.0, -0.4, -1.0).normalize());
    let ball = game.world.bodies.len() - 1;
    game.world.bodies[ball].speed *= 0.2;
    let mut high = 0.0;
    for i in 0..240 {
        let time = i as f32 * STEP;
        liquid::swim(time, &mut game.world.bodies);
        game.draw(&mut scene(&shot(eye, time, true)));
        game.step(STEP);
        if i >= 60 && game.world.bodies[ball].pos.z < 0.0 {
            high = game.world.bodies[ball].pos.y.max(high);
        }
    }
    // The bottom is at 0.8, and the ball has a radius of 0.2.
    assert!(high > 1.12, "the ball only gets to {high}");
}
