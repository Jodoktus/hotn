//! Plays all the ready-made sounds and a tune, without a window.
//!
//!     cargo run --release --example sound              # on the speakers
//!     cargo run --release --example sound -- all.wav   # into a file
use hotn::prelude::*;
use std::time::Duration;

fn main() -> Result<(), String> {
    let file = std::env::args().nth(1);
    let mixer = if file.is_some() { Mixer::offscreen() } else { Mixer::new() };
    let wait = |seconds: f32| {
        if file.is_none() {
            std::thread::sleep(Duration::from_secs_f32(seconds));
        }
        mixer.update(seconds);
    };

    for (name, sound) in [
        ("jump", Sound::jump()), ("step", Sound::step()), ("land", Sound::land()), ("hit", Sound::hit()), ("coin", Sound::coin()),
        ("power up", Sound::power_up()), ("laser", Sound::laser()), ("explosion", Sound::explosion()), ("splash", Sound::splash()), ("click", Sound::click()),
    ] {
        println!("{name}");
        mixer.play(&sound);
        wait(sound.seconds() + 0.3);
    }

    println!("a hum that goes around you, in a hall");
    mixer.set_echo(0.4, 1.5);
    let hum = Synth { wave: Wave::Saw, pitch: 110.0, vibrato: 0.3, hold: 1.0, fade: 0.01, ..Synth::default() }.sound();
    let voice = mixer.play_with(&hum, Play { repeat: true, place: Some(Vec3::Z), ..Play::default() });
    for i in 0..180 {
        let turn = i as f32 / 180.0 * std::f32::consts::TAU;
        mixer.change(voice, |p| p.place = Some(vec3(turn.sin(), 0.0, turn.cos()) * 3.0));
        wait(1.0 / 60.0);
    }
    mixer.stop(voice, 0.1);
    wait(1.5);

    println!("a tune, clear, then rough, then muffled");
    let tune = Tune::new(150.0)
        .part(Synth { wave: Wave::Pulse, volume: 0.22, ..Synth::default() }, "a4 - c5 e | d - c b4 | c5 - a4 - | e - . . | f4 - a c5 | b4 - g - | a4 - - - | . . . .")?
        .part(Synth { wave: Wave::Triangle, volume: 0.4, ..Synth::default() }, "a2 . a . | g . g . | f . f . | e . e . | d . d . | e . e . | a . a . | a . g .")?
        .part(Synth { wave: Wave::Noise, volume: 0.15, ..Synth::default() }, "k h s h k k s h")?
        .sound();
    mixer.music(&tune, 0.0);
    wait(tune.seconds());
    mixer.set_crushed(0.6);
    wait(tune.seconds() / 2.0);
    mixer.set_crushed(0.0);
    mixer.set_muffled(0.8);
    wait(tune.seconds() / 2.0);
    mixer.stop_music(1.0);
    wait(1.2);

    if let Some(file) = file {
        std::fs::write(&file, mixer.recording().to_wav()).map_err(|e| format!("{file}: {e}"))?;
        println!("saved {file}");
    }
    mixer.problem().map_or(Ok(()), Err)
}
