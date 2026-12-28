//! Sounds, music and where they come from: beeps like those of an old console, made from a few numbers, or your own
//! recordings.
//!
//! ```no_run
//! use hotn::prelude::*;
//!
//! fn main() -> Result<(), String> {
//!     // Made once, at the start.
//!     let start = |_gfx: &mut Gfx| Ok((Sound::coin(), Tune::new(140.0).part(Wave::Triangle, "c4 e g e | a3 c4 e c")?.sound()));
//!     hotn::app::run("Beep", start, |(coin, tune), cx| {
//!         cx.sound.music(tune, 1.0); // goes on by itself, so it is fine to ask for it in every frame
//!         if cx.input.pressed(Key::Space) {
//!             cx.sound.play(coin);
//!         }
//!     })
//! }
//! ```
//!
//! [`Mixer`] plays them. `hotn::app` brings one along as `cx.sound`, and [`Mixer::new`] makes one for a window of your own.
//! [`Mixer::offscreen`] mixes into memory, for videos and tests.
use std::f32::consts::TAU;
use std::sync::Arc;

pub use crate::mixer::{Mixer, Play, Voice};

/// Samples per second of the sounds that are made here.
const RATE: u32 = 44100;
/// Nothing that is made here gets longer, in seconds.
const LONGEST: f32 = 600.0;

/// `v` between two limits, and the lower one if it is not a number.
pub(crate) fn within(v: f32, low: f32, high: f32) -> f32 {
    if v.is_nan() { low } else { v.clamp(low, high) }
}

/// Something to play. Copies are cheap, because they share the samples.
#[derive(Clone)]
pub struct Sound {
    /// One value for each channel, then the next moment.
    pub(crate) samples: Arc<[f32]>,
    pub(crate) channels: usize,
    pub(crate) rate: u32,
}

impl std::fmt::Debug for Sound {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Sound({:.2} s, {} Hz, {} channels)", self.seconds(), self.rate, self.channels)
    }
}

impl Sound {
    /// From samples between -1 and 1. With 2 `channels`, left and right take turns. `rate` is how many there are per second.
    pub fn from_samples(samples: &[f32], channels: usize, rate: u32) -> Result<Sound, String> {
        if !(1..=2).contains(&channels) || samples.len() % channels != 0 {
            return Err(format!("{} samples do not fit {channels} channels. There can be 1 or 2", samples.len()));
        }
        if !(1000..=384_000).contains(&rate) {
            return Err(format!("{rate} samples per second are too few or too many"));
        }
        // One bad number would silence everything that plays with it.
        let samples = samples.iter().map(|&s| if s.is_finite() { s.clamp(-8.0, 8.0) } else { 0.0 }).collect();
        Ok(Sound { samples, channels, rate })
    }

    /// Reads a WAV file with 8, 16, 24 or 32 bits. Of more than two channels it takes the first two.
    ///
    /// ```no_run
    /// # fn main() -> Result<(), String> {
    /// use hotn::sound::Sound;
    /// let door = Sound::from_wav(&std::fs::read("door.wav").map_err(|e| e.to_string())?)?;
    /// # Ok(()) }
    /// ```
    pub fn from_wav(file: &[u8]) -> Result<Sound, String> {
        if file.len() < 12 || &file[..4] != b"RIFF" || &file[8..12] != b"WAVE" {
            return Err("this is not a WAV file".into());
        }
        let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let mut rest = &file[12..];
        // Kind, channels, rate, bits.
        let mut format = None;
        while rest.len() >= 8 {
            let long = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]) as usize;
            let body = &rest[8..];
            // Programs that write into a pipe do not know the length and put in a huge one.
            let part = &body[..long.min(body.len())];
            if &rest[..4] == b"fmt " && part.len() >= 16 {
                let mut kind = u16_at(part, 0);
                if kind == 0xfffe && part.len() >= 26 {
                    kind = u16_at(part, 24);
                }
                format = Some((kind, u16_at(part, 2) as usize, u32::from_le_bytes([part[4], part[5], part[6], part[7]]), u16_at(part, 14)));
            } else if &rest[..4] == b"data" {
                let (kind, channels, rate, bits) = format.ok_or("the WAV file does not say what is in it")?;
                let read: fn(&[u8]) -> f32 = match (kind, bits) {
                    (1, 8) => |b| (b[0] as f32 - 128.0) / 128.0,
                    (1, 16) => |b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
                    (1, 24) => |b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
                    (1, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                    (3, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    _ => return Err(format!("WAV files of kind {kind} with {bits} bits are not supported. Save it as 16-bit PCM")),
                };
                if channels == 0 {
                    return Err("the WAV file has no channels".into());
                }
                let (wide, kept) = (bits as usize / 8, channels.min(2));
                let samples: Vec<f32> = part.chunks_exact(wide * channels).flat_map(|c| c.chunks_exact(wide).take(kept).map(read)).collect();
                return Sound::from_samples(&samples, kept, rate);
            }
            // Parts start at even places.
            rest = body.get(long.saturating_add(long & 1)..).unwrap_or(&[]);
        }
        Err("there is no sound in the WAV file".into())
    }

    /// A WAV file with 16 bits, to save it or to look at it in another program.
    pub fn to_wav(&self) -> Vec<u8> {
        let long = (self.samples.len() * 2) as u32;
        let across = self.channels as u32 * 2;
        let mut out = Vec::with_capacity(44 + long as usize);
        out.extend(b"RIFF");
        out.extend((36 + long).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend((self.channels as u16).to_le_bytes());
        out.extend(self.rate.to_le_bytes());
        out.extend((self.rate * across).to_le_bytes());
        out.extend((across as u16).to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"data");
        out.extend(long.to_le_bytes());
        out.extend(self.samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()));
        out
    }

    /// How long it is.
    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.rate as f32
    }

    /// The samples, from -1 to 1. With 2 channels, left and right take turns.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    /// 1, or 2 for left and right.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Samples per second, for each channel.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Moments, whatever the number of channels.
    pub(crate) fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    /// Left and right at a moment. Silence after the end.
    pub(crate) fn at(&self, frame: usize) -> (f32, f32) {
        let i = frame * self.channels;
        match self.samples.get(i..i + self.channels) {
            Some(&[both]) => (both, both),
            Some(&[l, r]) => (l, r),
            _ => (0.0, 0.0),
        }
    }

    /// Both sounds as one, where `other` starts `after` seconds. For an explosion with a deep thump in it, or a coin that
    /// rings twice.
    pub fn plus(&self, other: &Sound, after: f32) -> Sound {
        let after = (within(after, 0.0, LONGEST) * self.rate as f32) as usize;
        let step = other.rate as f64 / self.rate as f64;
        let theirs = (other.frames() as f64 / step).ceil() as usize;
        let channels = self.channels.max(other.channels);
        let mut out = Vec::with_capacity(channels * self.frames().max(after + theirs));
        for i in 0..self.frames().max(after + theirs) {
            let (mut l, mut r) = self.at(i);
            if i >= after {
                let at = (i - after) as f64 * step;
                let (a, b, f) = (other.at(at as usize), other.at(at as usize + 1), at.fract() as f32);
                l += a.0 + (b.0 - a.0) * f;
                r += a.1 + (b.1 - a.1) * f;
            }
            out.push(l);
            if channels == 2 {
                out.push(r);
            }
        }
        Sound { samples: out.into(), channels, rate: self.rate }
    }
}

/// Ready-made ones. Each is a [`Synth`] or two, so read their code to make your own.
impl Sound {
    /// Someone jumps.
    pub fn jump() -> Sound {
        Synth { wave: Wave::Pulse, pitch: 260.0, slide: 5.0, hold: 0.06, fade: 0.14, volume: 0.35, ..Synth::default() }.sound()
    }

    /// A foot on the ground.
    pub fn step() -> Sound {
        Synth { wave: Wave::Noise, pitch: 500.0, slide: -8.0, fade: 0.07, volume: 0.3, ..Synth::default() }.sound()
    }

    /// Someone lands, or something heavy falls down.
    pub fn land() -> Sound {
        let thump = Synth { wave: Wave::Sine, pitch: 150.0, slide: -7.0, hold: 0.02, fade: 0.14, volume: 0.7, ..Synth::default() };
        thump.sound().plus(&Sound::step(), 0.0)
    }

    /// Something gets hit, or bounces.
    pub fn hit() -> Sound {
        let knock = Synth { wave: Wave::Triangle, pitch: 420.0, slide: -14.0, fade: 0.12, volume: 0.6, ..Synth::default() };
        let crack = Synth { wave: Wave::Noise, pitch: 1500.0, slide: -20.0, fade: 0.06, volume: 0.35, ..Synth::default() };
        knock.sound().plus(&crack.sound(), 0.0)
    }

    /// Something to collect.
    pub fn coin() -> Sound {
        let ring = |pitch, fade| Synth { wave: Wave::Square, pitch, hold: 0.06, fade, volume: 0.25, ..Synth::default() }.sound();
        ring(987.77, 0.02).plus(&ring(1318.51, 0.35), 0.08)
    }

    /// Something got better.
    pub fn power_up() -> Sound {
        let note = |pitch| Synth { wave: Wave::Pulse, pitch, slide: 0.6, hold: 0.05, fade: 0.12, volume: 0.28, ..Synth::default() }.sound();
        [392.0, 523.25, 659.25, 783.99, 1046.5].iter().enumerate().fold(note(329.63), |all, (i, &p)| all.plus(&note(p), 0.07 * (i + 1) as f32))
    }

    /// A shot of light.
    pub fn laser() -> Sound {
        Synth { wave: Wave::Saw, pitch: 1800.0, slide: -14.0, hold: 0.04, fade: 0.18, volume: 0.35, ..Synth::default() }.sound()
    }

    /// Something blows up.
    pub fn explosion() -> Sound {
        let boom = Synth { wave: Wave::Sine, pitch: 110.0, slide: -2.0, hold: 0.1, fade: 0.7, volume: 0.6, ..Synth::default() };
        Synth { wave: Wave::Noise, pitch: 900.0, slide: -3.0, hold: 0.08, fade: 1.1, volume: 0.6, ..Synth::default() }.sound().plus(&boom.sound(), 0.0)
    }

    /// Something falls into water.
    pub fn splash() -> Sound {
        let drop = Synth { wave: Wave::Sine, pitch: 300.0, slide: 6.0, fade: 0.12, volume: 0.35, ..Synth::default() };
        Synth { wave: Wave::Noise, pitch: 4000.0, slide: -3.0, attack: 0.02, fade: 0.45, volume: 0.35, ..Synth::default() }.sound().plus(&drop.sound(), 0.05)
    }

    /// A button, or a line in a menu.
    pub fn click() -> Sound {
        Synth { wave: Wave::Square, pitch: 700.0, hold: 0.01, fade: 0.03, volume: 0.25, ..Synth::default() }.sound()
    }
}

/// The shape of a tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wave {
    /// Hollow, the usual beep.
    #[default]
    Square,
    /// Thinner than `Square`. It is on for a quarter of the time.
    Pulse,
    /// Soft, good for a bass.
    Triangle,
    /// Bright and rough.
    Saw,
    /// As plain as it gets.
    Sine,
    /// Hiss, for steps, drums and explosions. Its pitch goes from a rumble at 100 to a hiss at 5000.
    Noise,
}

/// All waves with their names, for settings files and other languages.
pub const WAVES: [(&str, Wave); 6] = [
    ("square", Wave::Square), ("pulse", Wave::Pulse), ("triangle", Wave::Triangle), ("saw", Wave::Saw), ("sine", Wave::Sine), ("noise", Wave::Noise),
];

/// Makes a sound from a few numbers.
///
/// ```
/// use hotn::sound::{Synth, Wave};
/// let falling = Synth { wave: Wave::Triangle, pitch: 900.0, slide: -3.0, fade: 0.6, ..Synth::default() }.sound();
/// assert!((falling.seconds() - 0.6).abs() < 0.01);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Synth {
    /// The shape of the tone.
    pub wave: Wave,
    /// How high it starts, in hertz. 440 is the A that orchestras tune to.
    pub pitch: f32,
    /// How fast it goes up, or down below 0, in octaves per second.
    pub slide: f32,
    /// How far it trembles, in half tones.
    pub vibrato: f32,
    /// How often it trembles per second.
    pub vibrato_speed: f32,
    /// Seconds until it is loud.
    pub attack: f32,
    /// Seconds that it stays loud.
    pub hold: f32,
    /// Seconds until it is silent again.
    pub fade: f32,
    /// From 0 to 1.
    pub volume: f32,
}

impl Default for Synth {
    /// A short beep.
    fn default() -> Synth {
        Synth { wave: Wave::Square, pitch: 440.0, slide: 0.0, vibrato: 0.0, vibrato_speed: 6.0, attack: 0.0, hold: 0.0, fade: 0.2, volume: 0.3 }
    }
}

impl From<Wave> for Synth {
    fn from(wave: Wave) -> Synth {
        Synth { wave, ..Synth::default() }
    }
}

impl Synth {
    /// Works it out.
    pub fn sound(&self) -> Sound {
        // Without these few samples at both ends, there is a click.
        let attack = within(self.attack, 0.001, LONGEST / 3.0);
        let (hold, fade) = (within(self.hold, 0.0, LONGEST / 3.0), within(self.fade, 0.004, LONGEST / 3.0));
        let (pitch, volume) = (within(self.pitch, 1.0, 20000.0), within(self.volume, 0.0, 1.0));
        let (slide, vibrato, shake) = (within(self.slide, -100.0, 100.0), within(self.vibrato, 0.0, 48.0), within(self.vibrato_speed, 0.0, 1000.0));
        // Several values for each sample, so that high tones do not whistle.
        const FINE: usize = 4;
        let tick = 1.0 / (RATE as usize * FINE) as f32;
        let frames = ((attack + hold + fade) * RATE as f32) as usize;
        let (mut phase, mut register, mut noise) = (0.0f32, 1u16, 1.0f32);
        let samples = (0..frames).map(|i| {
            let t = i as f32 / RATE as f32;
            let octaves = slide * t + vibrato / 12.0 * (t * shake * TAU).sin();
            // Noise takes a new value 8 times per wave.
            let speed = (pitch * octaves.exp2()).clamp(1.0, 20000.0) * if self.wave == Wave::Noise { 8.0 } else { 1.0 };
            let mut sum = 0.0;
            for _ in 0..FINE {
                phase += speed * tick;
                while phase >= 1.0 {
                    phase -= 1.0;
                    // How old consoles made noise: 15 bits that go round, with two of them mixed.
                    let bit = (register ^ (register >> 1)) & 1;
                    register = (register >> 1) | (bit << 14);
                    noise = if register & 1 == 0 { 1.0 } else { -1.0 };
                }
                sum += match self.wave {
                    Wave::Square => if phase < 0.5 { 1.0 } else { -1.0 },
                    // Without its middle, which would be a click at both ends.
                    Wave::Pulse => if phase < 0.25 { 1.5 } else { -0.5 },
                    Wave::Triangle => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
                    Wave::Saw => 1.0 - 2.0 * phase,
                    Wave::Sine => (phase * TAU).sin(),
                    Wave::Noise => noise,
                };
            }
            let loud = if t < attack { t / attack } else { (1.0 - (t - attack - hold).max(0.0) / fade).max(0.0) };
            // Ears hear a straight line as too long and then too sudden.
            sum / FINE as f32 * loud * loud * volume
        }).collect();
        Sound { samples, channels: 1, rate: RATE }
    }
}

/// Music from letters.
///
/// ```
/// use hotn::sound::{Synth, Tune, Wave};
/// # fn main() -> Result<(), String> {
/// let song = Tune::new(120.0)
///     .part(Wave::Square, "c5 - e g | a - g . | f - a c6 | g5 - - .")?
///     .part(Synth { wave: Wave::Triangle, volume: 0.5, ..Synth::default() }, "c3 . g . | f . c . | f . c . | g . g .")?
///     .part(Wave::Noise, "k . h . s . h h")?
///     .sound();
/// assert_eq!(song.seconds(), 4.0);
/// # Ok(()) }
/// ```
///
/// Everything between spaces is one step, and two steps are a beat:
///
/// | Write | For |
/// |---|---|
/// | `c4`, `f#5`, `eb3` | A note, with `#` or `b` after the letter, and the octave. Without one it stays in the last |
/// | `c4+e+g` | Several notes at once |
/// | `-` | The note before goes on |
/// | `.` | Silence |
/// | `k`, `s`, `h` | Drums: kick, snare and hi-hat, whatever the wave |
/// | `\|` | Nothing. It helps to read it |
///
/// Short parts start again until the longest is over, so a bass or a beat needs to be written only once.
#[derive(Clone, Debug)]
pub struct Tune {
    /// Seconds.
    step: f32,
    parts: Vec<(Synth, Vec<Step>)>,
}

/// What starts at one moment, and for how many steps it goes on.
#[derive(Clone, Debug, Default)]
struct Step {
    pitches: Vec<f32>,
    drum: Option<char>,
    long: usize,
}

impl Tune {
    /// `speed` is in beats per minute. 120 is a march, 160 is fast.
    pub fn new(speed: f32) -> Tune {
        Tune { step: 30.0 / within(speed, 10.0, 1000.0), parts: Vec::new() }
    }

    /// Adds an instrument and what it plays. Give it a [`Wave`], or a [`Synth`] for more say in it, whose `pitch` and
    /// `hold` come from the notes.
    pub fn part(mut self, instrument: impl Into<Synth>, notes: &str) -> Result<Tune, String> {
        let mut steps: Vec<Step> = Vec::new();
        // Which step sounds, for `-`.
        let (mut sounding, mut octave) = (None::<usize>, 4);
        for word in notes.split_whitespace().filter(|w| *w != "|") {
            let mut step = Step::default();
            match word {
                "." => sounding = None,
                "-" => if let Some(s) = sounding {
                    steps[s].long += 1;
                },
                "k" | "s" | "h" => {
                    step.drum = word.chars().next();
                    sounding = None;
                }
                _ => {
                    for name in word.split('+') {
                        step.pitches.push(pitch(name, &mut octave).ok_or_else(|| {
                            format!("{name:?} in step {} is not a note. Write \"c4\", \"f#5\", \"-\", \".\", or \"k\", \"s\" and \"h\" for drums", steps.len() + 1)
                        })?);
                    }
                    step.long = 1;
                    sounding = Some(steps.len());
                }
            }
            steps.push(step);
        }
        if steps.is_empty() {
            return Err("there are no notes in this part".into());
        }
        if steps.len() as f32 * self.step > LONGEST {
            return Err(format!("this part is longer than {} minutes", LONGEST / 60.0));
        }
        self.parts.push((instrument.into(), steps));
        Ok(self)
    }

    /// Plays it into a sound that can go round without a gap.
    pub fn sound(&self) -> Sound {
        let steps = self.parts.iter().map(|p| p.1.len()).max().unwrap_or(0);
        let start = |i: usize| (i as f64 * self.step as f64 * RATE as f64).round() as usize;
        let mut out = vec![0.0f32; start(steps)];
        for (instrument, part) in &self.parts {
            // Melodies repeat themselves, so most notes are there already.
            let mut made: Vec<((u32, usize), Sound)> = Vec::new();
            for i in 0..steps {
                let step = &part[i % part.len()];
                let mut play = |key: (u32, usize), make: &dyn Fn() -> Sound| {
                    let found = made.iter().position(|m| m.0 == key).unwrap_or_else(|| {
                        made.push((key, make()));
                        made.len() - 1
                    });
                    // What still rings at the end belongs to the beginning of the next round.
                    let (from, long) = (start(i), out.len());
                    for (n, s) in made[found].1.samples.iter().enumerate() {
                        out[(from + n) % long] += s;
                    }
                };
                if let Some(d) = step.drum {
                    play((d as u32, 0), &|| drum(d, instrument.volume));
                }
                for &pitch in &step.pitches {
                    let hold = (step.long as f32 * self.step - instrument.attack.max(0.0)) * 0.8;
                    play((pitch.to_bits(), step.long), &|| Synth { pitch, hold, ..*instrument }.sound());
                }
            }
        }
        Sound { samples: out.into(), channels: 1, rate: RATE }
    }
}

fn drum(which: char, volume: f32) -> Sound {
    let volume = within(volume, 0.0, 1.0);
    let noise = |pitch, fade, volume| Synth { wave: Wave::Noise, pitch, fade, volume, ..Synth::default() }.sound();
    let tone = |pitch, slide, fade, volume| Synth { wave: Wave::Sine, pitch, slide, fade, volume, ..Synth::default() }.sound();
    match which {
        'k' => tone(170.0, -14.0, 0.22, (volume * 2.0).min(1.0)),
        's' => noise(1800.0, 0.16, volume).plus(&tone(220.0, -4.0, 0.1, volume), 0.0),
        _ => noise(9000.0, 0.05, volume * 0.6),
    }
}

/// The pitch of a note such as `f#5`. Without a number it is in `octave`, otherwise it changes that.
fn pitch(name: &str, octave: &mut i32) -> Option<f32> {
    let mut left = name.chars();
    let mut half = match left.next()? {
        'c' => 0, 'd' => 2, 'e' => 4, 'f' => 5, 'g' => 7, 'a' => 9, 'b' => 11,
        _ => return None,
    };
    let mut rest = left.as_str();
    if let Some(r) = rest.strip_prefix('#') {
        (half, rest) = (half + 1, r);
    } else if let Some(r) = rest.strip_prefix('b') {
        (half, rest) = (half - 1, r);
    }
    match rest.as_bytes() {
        [] => {}
        [n @ b'0'..=b'9'] => *octave = (n - b'0') as i32,
        _ => return None,
    }
    // Counted from the A at 440 Hz.
    Some(440.0 * (((*octave - 4) * 12 + half - 9) as f32 / 12.0).exp2())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often it goes up through zero per second, which is the pitch of a plain tone.
    fn heard(s: &Sound) -> f32 {
        s.samples.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / s.seconds()
    }

    #[test]
    fn tones_have_their_pitch() {
        for wave in [Wave::Square, Wave::Pulse, Wave::Triangle, Wave::Saw, Wave::Sine] {
            let s = Synth { wave, hold: 1.0, fade: 0.01, ..Synth::default() }.sound();
            assert!((heard(&s) - 440.0).abs() < 6.0, "{wave:?} {}", heard(&s));
            let middle = s.samples.iter().sum::<f32>() / s.samples.len() as f32;
            assert!(middle.abs() < 0.005, "{wave:?} {middle}");
        }
        let up = Synth { wave: Wave::Sine, slide: 1.0, hold: 1.0, fade: 0.01, ..Synth::default() }.sound();
        assert!(heard(&up) > 600.0, "{}", heard(&up));
    }

    #[test]
    fn ready_made_sounds_are_short_and_not_too_loud() {
        for (name, s) in [
            ("jump", Sound::jump()), ("step", Sound::step()), ("land", Sound::land()), ("hit", Sound::hit()), ("coin", Sound::coin()),
            ("power_up", Sound::power_up()), ("laser", Sound::laser()), ("explosion", Sound::explosion()), ("splash", Sound::splash()), ("click", Sound::click()),
        ] {
            let peak = s.samples.iter().fold(0.0f32, |a, s| a.max(s.abs()));
            assert!((0.1..1.25).contains(&peak) && s.seconds() < 1.5, "{name} {peak} {s:?}");
            // No clicks: silent at both ends.
            assert!(s.samples[0].abs() < 0.05 && s.samples[s.samples.len() - 1].abs() < 0.01, "{name}");
        }
    }

    #[test]
    fn strange_numbers_do_no_harm() {
        let n = f32::NAN;
        let s = Synth { wave: Wave::Saw, pitch: n, slide: n, vibrato: n, vibrato_speed: n, attack: n, hold: n, fade: n, volume: n }.sound();
        assert!(s.samples.iter().all(|s| s.is_finite()));
        let s = Synth { pitch: 1e30, slide: 1e30, vibrato: -5.0, ..Synth::default() }.sound();
        assert!(s.samples.iter().all(|s| s.is_finite()));
        assert_eq!(Sound::from_samples(&[n, f32::INFINITY, 0.5], 1, 8000).unwrap().samples(), [0.0, 0.0, 0.5]);
        assert!(Sound::from_samples(&[0.0; 3], 2, 8000).is_err() && Sound::from_samples(&[], 1, 0).is_err());
    }

    #[test]
    fn wav_files_come_back() {
        let s = Sound::from_samples(&[0.0, 0.5, -0.5, 1.0, -1.0, 0.25], 2, 22050).unwrap();
        let back = Sound::from_wav(&s.to_wav()).unwrap();
        assert_eq!((back.channels(), back.rate()), (2, 22050));
        assert!(back.samples.iter().zip(s.samples.iter()).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn wav_files_of_all_kinds() {
        let file = |kind: u16, bits: u16, channels: u16, data: &[u8]| {
            let mut f = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
            f.extend([kind.to_le_bytes(), channels.to_le_bytes()].concat());
            f.extend(8000u32.to_le_bytes());
            f.extend([0; 6]);
            f.extend(bits.to_le_bytes());
            f.extend(b"data");
            f.extend((data.len() as u32).to_le_bytes());
            f.extend(data);
            f
        };
        let read = |f: &[u8]| Sound::from_wav(f).map(|s| s.samples.to_vec());
        assert_eq!(read(&file(1, 8, 1, &[128, 0, 192])).unwrap(), [0.0, -1.0, 0.5]);
        assert_eq!(read(&file(1, 24, 1, &[0, 0, 0x40, 0, 0, 0x80])).unwrap(), [0.5, -1.0]);
        assert_eq!(read(&file(1, 32, 1, &[0, 0, 0, 0xc0])).unwrap(), [-0.5]);
        assert_eq!(read(&file(3, 32, 1, &0.25f32.to_le_bytes())).unwrap(), [0.25]);
        // Three channels, of which two stay.
        assert_eq!(read(&file(1, 8, 3, &[192, 64, 0])).unwrap(), [0.5, -0.5]);
        assert!(read(&file(2, 4, 1, &[0; 8])).unwrap_err().contains("16-bit"));
        assert!(read(&file(1, 16, 0, &[0; 8])).is_err());
        // Cut off anywhere, it is a mistake or a shorter sound, but never a panic.
        let whole = file(1, 16, 2, &[1; 16]);
        for n in 0..whole.len() {
            let _ = read(&whole[..n]);
        }
    }

    #[test]
    fn notes_have_names() {
        let mut octave = 4;
        let mut p = |n: &str| pitch(n, &mut octave).map(|p| p.round() as i32);
        assert_eq!([p("a4"), p("c5"), p("a"), p("bb3"), p("b"), p("f#")], [Some(440), Some(523), Some(880), Some(233), Some(247), Some(185)]);
        assert_eq!([p("h"), p("c10"), p("c4x"), p("é"), p("")], [None; 5]);
    }

    #[test]
    fn tunes_go_round() {
        let tune = Tune::new(120.0).part(Wave::Sine, "a4 - - - | . . . .").unwrap().part(Wave::Noise, "k h").unwrap();
        let s = tune.sound();
        assert_eq!(s.seconds(), 2.0);
        // The last note rings on in the beginning.
        let end = Tune::new(120.0).part(Synth { wave: Wave::Sine, fade: 0.5, ..Synth::default() }, ". . . a4").unwrap().sound();
        assert!(end.samples[..4000].iter().any(|s| s.abs() > 0.05));
        // Held notes are longer than short ones.
        let loud = |notes| Tune::new(120.0).part(Wave::Sine, notes).unwrap().sound().samples.iter().filter(|s| s.abs() > 0.02).count();
        assert!(loud("a4 - - .") > loud("a4 . . .") * 3 / 2);
        assert!(Tune::new(120.0).part(Wave::Sine, "a4 x").unwrap_err().contains("\"x\" in step 2"));
        assert!(Tune::new(120.0).part(Wave::Sine, " | ").is_err());
        assert_eq!(Tune::new(f32::NAN).sound().seconds(), 0.0);
    }

    #[test]
    fn sounds_can_be_put_together() {
        let a = Sound::from_samples(&[0.1; 100], 1, 1000).unwrap();
        let b = Sound::from_samples(&[0.2, 0.4].repeat(200), 2, 2000).unwrap();
        let both = a.plus(&b, 0.05);
        assert_eq!((both.channels(), both.frames()), (2, 150));
        assert_eq!([both.at(0), both.at(120)], [(0.1, 0.1), (0.2, 0.4)]);
        assert!((both.at(60).1 - 0.5).abs() < 1e-6);
    }
}
