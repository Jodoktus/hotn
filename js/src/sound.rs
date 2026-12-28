//! Sounds, tunes and the mixer that plays them.
use crate::{mistake, v3, Camera, Res};
use engine::sound::{self, Play, Synth};
use js_sys::{Float32Array, Object, Reflect};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
export type Wave = "square" | "pulse" | "triangle" | "saw" | "sine" | "noise";

export interface SynthOptions {
    /** The shape of the tone. "square" if you leave it out. */
    wave?: Wave;
    /** How high it starts, in hertz. 440 if you leave it out. */
    pitch?: number;
    /** How fast it goes up, or down below 0, in octaves per second. */
    slide?: number;
    /** How far it trembles, in half tones. */
    vibrato?: number;
    /** How often it trembles per second. */
    vibratoSpeed?: number;
    /** Seconds until it is loud. */
    attack?: number;
    /** Seconds that it stays loud. */
    hold?: number;
    /** Seconds until it is silent again. 0.2 if you leave it out. */
    fade?: number;
    /** From 0 to 1. 0.3 if you leave it out. */
    volume?: number;
}

export interface PlayOptions {
    /** 1 plays it as it is. */
    volume?: number;
    /** 2 is twice as fast and an octave higher, 0.5 is half as fast. */
    pitch?: number;
    /** From -1 for the left to 1 for the right. Only without `place`. */
    pan?: number;
    /** Where it is, in metres. It gets quieter with distance, and comes from its side. */
    place?: Vec3;
    /** Up to this distance it is as loud as can be. 2 if you leave it out. */
    near?: number;
    /** From this distance on it is silent. 40 if you leave it out. */
    far?: number;
    /** Starts again at its end, until you stop it. */
    repeat?: boolean;
}
"#;

/// Goes through an object such as `{ volume: 0.5 }`. `set` returns false for names it does not know.
fn options(all: &JsValue, mut set: impl FnMut(&str, &JsValue) -> Res<bool>) -> Res<()> {
    if all.is_null_or_undefined() {
        return Ok(());
    }
    let all: &Object = all.dyn_ref().ok_or_else(|| mistake("options have to be an object, such as { volume: 0.5 }"))?;
    for name in Object::keys(all) {
        let value = Reflect::get(all, &name).map_err(|_| mistake("options cannot be read"))?;
        let name = name.as_string().unwrap_or_default();
        if !value.is_undefined() && !set(&name, &value)? {
            return Err(mistake(&format!("there is no option called {name:?}")));
        }
    }
    Ok(())
}

fn number(name: &str, v: &JsValue) -> Res<f32> {
    v.as_f64().map(|v| v as f32).ok_or_else(|| mistake(&format!("{name} has to be a number")))
}

fn wave(v: &JsValue) -> Res<sound::Wave> {
    let name = v.as_string().unwrap_or_default();
    sound::WAVES.iter().find(|w| w.0 == name).map(|w| w.1).ok_or_else(|| {
        mistake(&format!("there is no wave called {name:?}. There are {}", sound::WAVES.map(|w| w.0).join(", ")))
    })
}

fn synth(all: &JsValue) -> Res<Synth> {
    let mut s = Synth::default();
    options(all, |name, v| {
        if name == "wave" {
            s.wave = wave(v)?;
            return Ok(true);
        }
        let to = match name {
            "pitch" => &mut s.pitch,
            "slide" => &mut s.slide,
            "vibrato" => &mut s.vibrato,
            "vibratoSpeed" => &mut s.vibrato_speed,
            "attack" => &mut s.attack,
            "hold" => &mut s.hold,
            "fade" => &mut s.fade,
            "volume" => &mut s.volume,
            _ => return Ok(false),
        };
        *to = number(name, v)?;
        Ok(true)
    })?;
    Ok(s)
}

fn play(mut p: Play, all: &JsValue) -> Res<Play> {
    options(all, |name, v| {
        let to = match name {
            "place" => {
                p.place = if v.is_null() { None } else { Some(v3(&Float32Array::new(v).to_vec())?) };
                return Ok(true);
            }
            "repeat" => {
                p.repeat = v.is_truthy();
                return Ok(true);
            }
            "volume" => &mut p.volume,
            "pitch" => &mut p.pitch,
            "pan" => &mut p.pan,
            "near" => &mut p.near,
            "far" => &mut p.far,
            _ => return Ok(false),
        };
        *to = number(name, v)?;
        Ok(true)
    })?;
    Ok(p)
}

/// Something to play. Make it once, and play it as often as you like.
#[wasm_bindgen]
pub struct Sound(sound::Sound);

#[wasm_bindgen]
impl Sound {
    /// From samples between -1 and 1. With 2 channels, left and right take turns. For MP3 and other files, let the browser
    /// decode them first, with `decodeAudioData`.
    #[wasm_bindgen(js_name = fromSamples)]
    pub fn from_samples(
        #[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] samples: &[f32], channels: Option<usize>, rate: Option<u32>,
    ) -> Res<Sound> {
        sound::Sound::from_samples(samples, channels.unwrap_or(1), rate.unwrap_or(44100)).map(Sound).map_err(|e| mistake(&e))
    }

    /// Reads a WAV file: `Sound.fromWav(new Uint8Array(await (await fetch("door.wav")).arrayBuffer()))`.
    #[wasm_bindgen(js_name = fromWav)]
    pub fn from_wav(file: &[u8]) -> Res<Sound> {
        sound::Sound::from_wav(file).map(Sound).map_err(|e| mistake(&e))
    }

    /// Makes a sound from a few numbers: `Sound.synth({ wave: "saw", pitch: 900, slide: -5 })`.
    pub fn synth(#[wasm_bindgen(unchecked_param_type = "SynthOptions")] options: &JsValue) -> Res<Sound> {
        Ok(Sound(synth(options)?.sound()))
    }

    /// Someone jumps.
    pub fn jump() -> Sound {
        Sound(sound::Sound::jump())
    }

    /// A foot on the ground.
    pub fn step() -> Sound {
        Sound(sound::Sound::step())
    }

    /// Someone lands, or something heavy falls down.
    pub fn land() -> Sound {
        Sound(sound::Sound::land())
    }

    /// Something gets hit, or bounces.
    pub fn hit() -> Sound {
        Sound(sound::Sound::hit())
    }

    /// Something to collect.
    pub fn coin() -> Sound {
        Sound(sound::Sound::coin())
    }

    /// Something got better.
    #[wasm_bindgen(js_name = powerUp)]
    pub fn power_up() -> Sound {
        Sound(sound::Sound::power_up())
    }

    /// A shot of light.
    pub fn laser() -> Sound {
        Sound(sound::Sound::laser())
    }

    /// Something blows up.
    pub fn explosion() -> Sound {
        Sound(sound::Sound::explosion())
    }

    /// Something falls into water.
    pub fn splash() -> Sound {
        Sound(sound::Sound::splash())
    }

    /// A button, or a line in a menu.
    pub fn click() -> Sound {
        Sound(sound::Sound::click())
    }

    /// Both sounds as one, where `other` starts `after` seconds.
    pub fn plus(&self, other: &Sound, after: Option<f32>) -> Sound {
        Sound(self.0.plus(&other.0, after.unwrap_or(0.0)))
    }

    /// A WAV file with 16 bits.
    #[wasm_bindgen(js_name = toWav)]
    pub fn to_wav(&self) -> Vec<u8> {
        self.0.to_wav()
    }

    #[wasm_bindgen(getter)]
    pub fn seconds(&self) -> f32 {
        self.0.seconds()
    }

    #[wasm_bindgen(getter)]
    pub fn channels(&self) -> usize {
        self.0.channels()
    }

    /// Samples per second.
    #[wasm_bindgen(getter)]
    pub fn rate(&self) -> u32 {
        self.0.rate()
    }

    #[wasm_bindgen(getter)]
    pub fn samples(&self) -> Vec<f32> {
        self.0.samples().to_vec()
    }
}

/// Music from letters: `new Tune(120).part("square", "c4 e g - | a . a+c5 -").sound()`.
///
/// Everything between spaces is a step, and two steps are a beat: a note such as `c4`, `f#5` or `eb3`, several as
/// `c4+e+g`, `-` to hold it, `.` for silence, and `k`, `s` and `h` for drums. Short parts start again until the longest is over.
#[wasm_bindgen]
pub struct Tune(sound::Tune);

#[wasm_bindgen]
impl Tune {
    /// `speed` is in beats per minute.
    #[wasm_bindgen(constructor)]
    pub fn new(speed: f32) -> Tune {
        Tune(sound::Tune::new(speed))
    }

    /// Adds an instrument and its notes, and returns a new tune. The one from before stays as it was.
    pub fn part(&self, #[wasm_bindgen(unchecked_param_type = "Wave | SynthOptions")] instrument: &JsValue, notes: &str) -> Res<Tune> {
        let synth = if instrument.is_string() { Synth::from(wave(instrument)?) } else { synth(instrument)? };
        self.0.clone().part(synth, notes).map(Tune).map_err(|e| mistake(&e))
    }

    pub fn sound(&self) -> Sound {
        Sound(self.0.sound())
    }
}

/// Something that is playing, to change or stop it later.
#[wasm_bindgen]
pub struct Voice(sound::Voice);

/// Plays sounds and music. Get it from `cx.sound`. Browsers stay silent until someone clicks, taps or presses a key.
#[wasm_bindgen]
pub struct Mixer(pub(crate) sound::Mixer);

#[wasm_bindgen]
impl Mixer {
    /// For pages that do not use `run`. Call `update` in every frame.
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Mixer {
        Mixer(sound::Mixer::new())
    }

    /// Mixes into memory. `update` moves it on, and `recording` returns what there was to hear.
    pub fn offscreen() -> Mixer {
        Mixer(sound::Mixer::offscreen())
    }

    /// Plays it once: `cx.sound.play(coin)`, or `cx.sound.play(engine, { place: [1, 0, 3], repeat: true })`.
    pub fn play(&self, sound: &Sound, #[wasm_bindgen(unchecked_param_type = "PlayOptions | undefined")] options: &JsValue) -> Res<Voice> {
        Ok(Voice(self.0.play_with(&sound.0, play(Play::default(), options)?)))
    }

    /// Plays it once from this place.
    #[wasm_bindgen(js_name = playAt)]
    pub fn play_at(&self, sound: &Sound, #[wasm_bindgen(unchecked_param_type = "Vec3")] place: &[f32]) -> Res<Voice> {
        Ok(Voice(self.0.play_at(&sound.0, v3(place)?)))
    }

    /// Changes what is in `options` while it plays. Nothing happens if it is over.
    pub fn change(&self, voice: &Voice, #[wasm_bindgen(unchecked_param_type = "PlayOptions")] options: &JsValue) -> Res<()> {
        let mut result = Ok(());
        self.0.change(voice.0, |p| match play(*p, options) {
            Ok(new) => *p = new,
            Err(e) => result = Err(e),
        });
        result
    }

    /// Plays it over and over, while the music from before fades out. Nothing happens if it plays already, so you can
    /// call it in every frame. `fade` is in seconds, and 1 if you leave it out.
    pub fn music(&self, sound: &Sound, fade: Option<f32>) {
        self.0.music(&sound.0, fade.unwrap_or(1.0));
    }

    #[wasm_bindgen(js_name = stopMusic)]
    pub fn stop_music(&self, fade: Option<f32>) {
        self.0.stop_music(fade.unwrap_or(1.0));
    }

    /// Stops it, at once or in `fade` seconds.
    pub fn stop(&self, voice: &Voice, fade: Option<f32>) {
        self.0.stop(voice.0, fade.unwrap_or(0.0));
    }

    /// Stops everything, also the music.
    #[wasm_bindgen(js_name = stopAll)]
    pub fn stop_all(&self, fade: Option<f32>) {
        self.0.stop_all(fade.unwrap_or(0.0));
    }

    #[wasm_bindgen(js_name = isPlaying)]
    pub fn is_playing(&self, voice: &Voice) -> bool {
        self.0.is_playing(voice.0)
    }

    /// Puts the ears where the camera is. `cx.look` does it for you.
    pub fn listen(&self, camera: &Camera) {
        self.0.listen(&camera.0);
    }

    /// Loudness of everything. 1 is normal.
    #[wasm_bindgen(js_name = setVolume)]
    pub fn set_volume(&self, volume: f32) {
        self.0.set_volume(volume);
    }

    /// Loudness of the music alone. 1 is normal.
    #[wasm_bindgen(js_name = setMusicVolume)]
    pub fn set_music_volume(&self, volume: f32) {
        self.0.set_music_volume(volume);
    }

    /// Stops the time for all sounds, or lets it go on with `false`.
    pub fn pause(&self, on: Option<bool>) {
        self.0.pause(on.unwrap_or(true));
    }

    /// The echo of a room, for everything but the music. `amount` is from 0 to 1, and `seconds` is how long it takes to fade.
    #[wasm_bindgen(js_name = setEcho)]
    pub fn set_echo(&self, amount: f32, seconds: Option<f32>) {
        self.0.set_echo(amount, seconds.unwrap_or(1.0));
    }

    /// Takes the high tones away, as under water. From 0 to 1.
    #[wasm_bindgen(js_name = setMuffled)]
    pub fn set_muffled(&self, amount: f32) {
        self.0.set_muffled(amount);
    }

    /// Makes everything rough, like the few bits of an old console. From 0 to 1.
    #[wasm_bindgen(js_name = setCrushed)]
    pub fn set_crushed(&self, amount: f32) {
        self.0.set_crushed(amount);
    }

    /// Call it after each frame, with the seconds that it took. `run` does it for you.
    pub fn update(&self, seconds: f32) {
        self.0.update(seconds);
    }

    /// All that there was to hear since the last call, in stereo. Only after `Mixer.offscreen`.
    pub fn recording(&self) -> Sound {
        Sound(self.0.recording())
    }

    /// Why nothing is to be heard, if there is a reason.
    #[wasm_bindgen(getter)]
    pub fn problem(&self) -> Option<String> {
        self.0.problem()
    }
}
