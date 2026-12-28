//! A small game to start from: walk, jump, and throw balls, with sounds and a tune.
//!
//!     cargo run --release --example game
//!
//! WASD to walk, Space to jump, drag to look around, right click or F to throw, M for the music, Escape to close.
use hotn::prelude::*;

/// Everything the game remembers from one frame to the next.
struct Game {
    world: World,
    me: usize,
    yaw: f32,
    pitch: f32,
    tiles: u32,
    /// How far it is to the next step, in metres.
    stride: f32,
    music: bool,
    sounds: Sounds,
}

/// Made once, and played often.
struct Sounds {
    step: Sound,
    jump: Sound,
    land: Sound,
    throw: Sound,
    bounce: Sound,
    tune: Sound,
}

fn sounds() -> Result<Sounds, String> {
    // Letters are notes, and k, s and h are drums. Short parts repeat themselves.
    let tune = Tune::new(132.0)
        .part(Synth { wave: Wave::Pulse, volume: 0.14, ..Synth::default() },
            "a4 - c5 e | d - c b4 | c5 - a4 - | e - . . | f4 - a c5 | b4 - g - | a4 - - - | . . . .")?
        .part(Synth { wave: Wave::Triangle, volume: 0.35, ..Synth::default() },
            "a2 . a . | g . g . | f . f . | e . e . | d . d . | e . e . | a . a . | a . g .")?
        .part(Synth { wave: Wave::Noise, volume: 0.08, ..Synth::default() }, "k h s h k k s h")?
        .sound();
    let throw = Synth { wave: Wave::Noise, pitch: 700.0, slide: 9.0, fade: 0.15, volume: 0.25, ..Synth::default() }.sound();
    Ok(Sounds { step: Sound::step(), jump: Sound::jump(), land: Sound::land(), throw, bounce: Sound::hit(), tune })
}

fn start(gfx: &mut Gfx) -> Result<Game, String> {
    let tiles = gfx.load_textures(&[texture::checker([225, 220, 205], [120, 130, 150], 8)])?;
    // What stands still is drawn from here, and is solid, too.
    let level = Level::build(Light::day(), |b| {
        b.block(vec3(0.0, -0.5, 0.0), vec3(24.0, 1.0, 24.0), tiles, Vec3::ONE);
        for (x, z, wide, deep) in [(0.0, -12.0, 24.0, 0.4), (0.0, 12.0, 24.0, 0.4), (-12.0, 0.0, 0.4, 24.0), (12.0, 0.0, 0.4, 24.0)] {
            b.block(vec3(x, 1.0, z), vec3(wide, 2.0, deep), WHITE, vec3(0.75, 0.35, 0.28));
        }
        for step in 0..6 {
            let high = 0.3 * (step + 1) as f32;
            b.block(vec3(-4.0 + step as f32 * 0.8, high / 2.0, -6.0), vec3(0.8, high, 3.0), WHITE, vec3(0.3, 0.55, 0.9));
        }
    });
    gfx.set_level(&level)?;
    let mut world = World::from_level(&level);
    let me = world.add(Body::player(vec3(0.0, 0.1, 8.0)));
    Ok(Game { world, me, yaw: 0.0, pitch: 0.0, tiles, stride: 0.0, music: true, sounds: sounds()? })
}

fn draw(game: &mut Game, cx: &mut Context) {
    if cx.input.pressed(Key::Escape) {
        cx.quit();
    }
    // Look around.
    if cx.input.mouse_down() {
        let by = cx.input.mouse_moved() * 0.008;
        game.yaw -= by.x;
        game.pitch = (game.pitch + by.y).clamp(-1.5, 1.5);
    }
    let ahead = vec3(game.yaw.sin(), 0.0, -game.yaw.cos());
    let right = vec3(game.yaw.cos(), 0.0, game.yaw.sin());

    // Walk and jump.
    let go = cx.input.wasd();
    let me = &mut game.world.bodies[game.me];
    me.walk((right * go.x + ahead * go.y) * 4.0);
    if cx.input.pressed(Key::Space) && me.jump(1.1) {
        cx.sound.play(&game.sounds.jump);
    }
    if me.grounded {
        game.stride -= go.length() * 4.0 * cx.seconds;
        if game.stride < 0.0 {
            game.stride += 1.9;
            cx.sound.play_with(&game.sounds.step, Play { volume: 0.7, ..Play::default() });
        }
    }

    // Throw.
    let camera = Camera::turned(me.eye(), game.yaw, game.pitch);
    if cx.input.right_clicked() || cx.input.pressed(Key::KeyF) {
        let mut ball = Body::ball(camera.eye + camera.ahead * 0.7, 0.25);
        ball.speed = camera.ahead * 12.0;
        if game.world.is_free(&ball) {
            game.world.add(ball);
            cx.sound.play(&game.sounds.throw);
        }
    }

    cx.look(&camera);
    cx.frame.globals.set_fog(vec3(0.42, 0.66, 0.90), 30.0, 120.0);
    cx.frame.globals.set_sun(Light::day().dir, Vec3::ZERO, 18.0, 0.55);
    cx.frame.draw_level();

    // An arm that turns. Whatever is in `solid` now pushes bodies out of its way.
    let mut shapes = cx.frame.shapes(Light::day());
    shapes.cube(&Mat4::from_rotation_y(cx.time), vec3(0.0, 0.4, 0.0), vec3(6.0, 0.3, 0.3), WHITE, vec3(0.9, 0.2, 0.2));
    game.world.set_moving(&cx.frame.solid);
    // Whoever is stopped or turned around in one step has hit something.
    let before: Vec<Vec3> = game.world.bodies.iter().map(|b| b.speed).collect();
    let flew = !game.world.bodies[game.me].grounded;
    game.world.step(cx.seconds);
    if flew && game.world.bodies[game.me].grounded && before[game.me].y < -2.0 {
        cx.sound.play(&game.sounds.land);
    }
    for (ball, before) in game.world.bodies.iter().zip(&before).skip(1) {
        let hard = ball.speed.distance(*before);
        if hard > 1.5 {
            let how = Play { place: Some(ball.pos), volume: (hard / 10.0).min(1.0), pitch: 0.8 + hard * 0.03, ..Play::default() };
            cx.sound.play_with(&game.sounds.bounce, how);
        }
    }

    // It plays already most of the time, and then nothing happens.
    if cx.input.pressed(Key::KeyM) {
        game.music = !game.music;
    }
    if game.music {
        cx.sound.music(&game.sounds.tune, 0.5);
    } else {
        cx.sound.stop_music(0.5);
    }

    let mut shapes = cx.frame.shapes(Light::day());
    for ball in &game.world.bodies[1..] {
        shapes.ball(ball, game.tiles, vec3(1.0, 0.7, 0.2));
    }
    let bottom = cx.size().1;
    cx.ui().center(bottom - 20.0, 1.0, [1.0; 4], "wasd to walk, space to jump, drag to look, f to throw, m for music");
}

fn main() -> Result<(), String> {
    hotn::app::run("Game", start, draw)
}
