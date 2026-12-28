//! Plays sounds: how loud, from where, and with which echo.
use crate::camera::Camera;
use crate::sound::{within, Sound};
#[cfg(feature = "sound")]
use crate::speaker::Speaker;
use glam::Vec3;
use std::sync::{Arc, Mutex, MutexGuard};

/// Sounds at once. For more, the quietest one stops.
const MOST: usize = 64;
/// Loudness changes in steps of this many moments, with a straight line between them.
const CHUNK: usize = 128;
/// Samples per second in memory, as in most videos.
const OFFSCREEN: u32 = 48000;

/// Something that is playing, to change or stop it later. It is fine to keep it after the sound is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Voice(u64);

impl Voice {
    /// For other languages, which keep a number.
    #[doc(hidden)]
    pub fn number(self) -> u64 {
        self.0
    }

    #[doc(hidden)]
    pub fn from_number(n: u64) -> Voice {
        Voice(n)
    }
}

/// How to play a sound, for [`Mixer::play_with`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    /// 1 plays it as it is.
    pub volume: f32,
    /// 2 is twice as fast and an octave higher, 0.5 is half as fast.
    pub pitch: f32,
    /// From -1 for the left to 1 for the right. Only without `place`.
    pub pan: f32,
    /// Where it is, in metres. It gets quieter with distance, and comes from its side.
    pub place: Option<Vec3>,
    /// Up to this distance from `place` it is as loud as can be, in metres.
    pub near: f32,
    /// From this distance on it is silent.
    pub far: f32,
    /// Starts again at its end, until you stop it.
    pub repeat: bool,
}

impl Default for Play {
    fn default() -> Play {
        Play { volume: 1.0, pitch: 1.0, pan: 0.0, place: None, near: 2.0, far: 40.0, repeat: false }
    }
}

struct Playing {
    voice: Voice,
    sound: Sound,
    how: Play,
    music: bool,
    /// In samples of the sound.
    at: f64,
    /// Fades in and out: where it is, where it goes, and how much per second.
    level: f32,
    goal: f32,
    speed: f32,
    /// Left and right at the end of the last chunk, once there was one.
    loud: Option<(f32, f32)>,
}

impl Playing {
    fn fade(&mut self, goal: f32, seconds: f32) {
        // Even a sudden end takes a moment, or there is a click.
        (self.goal, self.speed) = (goal, 1.0 / within(seconds, 0.005, 600.0));
    }

    fn ending(&self) -> bool {
        self.goal == 0.0
    }

    /// How loud it is left and right, before it fades.
    fn sides(&self, ear: Vec3, right: Vec3) -> (f32, f32) {
        let (mut loud, mut pan) = (within(self.how.volume, 0.0, 8.0), within(self.how.pan, -1.0, 1.0));
        if let Some(place) = self.how.place {
            let to = place - ear;
            if !to.is_finite() {
                return (0.0, 0.0);
            }
            let away = to.length();
            let (near, far) = (within(self.how.near, 0.01, 1e6), within(self.how.far, 0.02, 1e6));
            // As in the open air, but with an end.
            let end = (1.0 - away / far.max(near * 1.01)).clamp(0.0, 1.0);
            loud *= near / away.max(near) * (end * 4.0).min(1.0);
            // Both ears hear everything, and what is very close has no side.
            pan = to.normalize_or_zero().dot(right) * 0.8 * away.min(1.0);
        }
        (loud * (1.0 - pan.max(0.0)).sqrt(), loud * (1.0 + pan.min(0.0)).sqrt())
    }
}

/// Four delays that feed each other, so that single echoes blur into a room.
struct Echo {
    lines: [Vec<f32>; 4],
    at: [usize; 4],
    dull: [f32; 4],
    amount: f32,
    seconds: f32,
    /// Moments until it has faded for good.
    left: usize,
}

impl Echo {
    fn new(rate: u32) -> Echo {
        let line = |ms: f32| vec![0.0; (ms * rate as f32 / 1000.0) as usize + 1];
        Echo { lines: [line(29.7), line(37.1), line(41.1), line(43.7)], at: [0; 4], dull: [0.0; 4], amount: 0.0, seconds: 1.0, left: 0 }
    }

    fn mix(&mut self, send: &[[f32; 2]], out: &mut [[f32; 2]], rate: u32) {
        if send.iter().any(|s| s[0].abs() + s[1].abs() > 1e-5) {
            self.left = (self.seconds * 2.0 * rate as f32) as usize + rate as usize / 10;
        }
        if self.left == 0 {
            return;
        }
        self.left = self.left.saturating_sub(send.len());
        // After `seconds`, it is down to a thousandth.
        let keep = [0, 1, 2, 3].map(|i| 0.001f32.powf(self.lines[i].len() as f32 / (self.seconds * rate as f32)));
        for (s, o) in send.iter().zip(out) {
            let mut v = [0.0; 4];
            for i in 0..4 {
                let old = self.lines[i][self.at[i]] * keep[i];
                // Walls swallow high tones first.
                self.dull[i] += (old - self.dull[i]) * 0.6;
                v[i] = self.dull[i];
            }
            o[0] += (v[0] + v[2]) * 0.5;
            o[1] += (v[1] + v[3]) * 0.5;
            let half = (v[0] + v[1] + v[2] + v[3]) * 0.5;
            for i in 0..4 {
                let new = s[i % 2] * self.amount + v[i] - half;
                let at = self.at[i];
                // Processors get slow with numbers that are almost nothing.
                self.lines[i][at] = if new.abs() < 1e-15 { 0.0 } else { new };
                self.at[i] = (at + 1) % self.lines[i].len();
            }
        }
        if self.left == 0 {
            self.lines.iter_mut().for_each(|l| l.fill(0.0));
            self.dull = [0.0; 4];
        }
    }
}

/// Everything that the thread of the speakers needs, too.
pub(crate) struct Core {
    rate: u32,
    voices: Vec<Playing>,
    count: u64,
    ear: Vec3,
    right: Vec3,
    volume: f32,
    music: f32,
    paused: bool,
    /// What the four above come to, from one chunk to the next.
    open: f32,
    echo: Echo,
    muffled: f32,
    /// Two for each side, one after the other.
    low: [[f32; 2]; 2],
    crushed: f32,
    crush_hold: (f32, [f32; 2]),
    /// Parts of a moment that `update` still owes.
    owed: f64,
    /// All that was mixed, if it goes into memory.
    kept: Option<Vec<f32>>,
    pub(crate) problem: Option<String>,
}

impl Core {
    fn new() -> Core {
        Core {
            rate: OFFSCREEN, voices: Vec::new(), count: 0, ear: Vec3::ZERO, right: Vec3::X, volume: 1.0, music: 1.0, paused: false, open: 1.0,
            echo: Echo::new(OFFSCREEN), muffled: 0.0, low: [[0.0; 2]; 2], crushed: 0.0, crush_hold: (1.0, [0.0; 2]), owed: 0.0, kept: None, problem: None,
        }
    }

    #[cfg_attr(not(feature = "sound"), allow(dead_code))]
    pub(crate) fn set_rate(&mut self, rate: u32) {
        if rate != self.rate {
            let old = std::mem::replace(&mut self.echo, Echo::new(rate));
            (self.echo.amount, self.echo.seconds) = (old.amount, old.seconds);
            self.rate = rate;
        }
    }

    fn start(&mut self, sound: &Sound, how: Play, music: bool, fade: f32) -> Voice {
        self.count += 1;
        let voice = Voice(self.count);
        if sound.samples.is_empty() {
            return voice;
        }
        if self.voices.len() >= MOST {
            let loud = |p: &Playing| p.loud.map_or(f32::MAX, |(l, r)| l + r);
            let quietest = self.voices.iter().enumerate().filter(|(_, p)| !p.music && !p.how.repeat).min_by(|a, b| loud(a.1).total_cmp(&loud(b.1)));
            match quietest {
                Some((i, _)) => self.voices.swap_remove(i),
                None => return voice,
            };
        }
        let mut p = Playing { voice, sound: sound.clone(), how, music, at: 0.0, level: 1.0, goal: 1.0, speed: 1.0, loud: None };
        if fade > 0.0 {
            p.level = 0.0;
            p.fade(1.0, fade);
        }
        self.voices.push(p);
        voice
    }

    fn find(&mut self, voice: Voice) -> Option<&mut Playing> {
        self.voices.iter_mut().find(|p| p.voice == voice && !p.ending())
    }

    /// For as long as nobody hears anything: what plays once is over, and the rest waits.
    #[cfg(all(target_arch = "wasm32", feature = "sound"))]
    pub(crate) fn wait(&mut self) {
        self.voices.retain(|p| (p.how.repeat || p.music) && !p.ending());
    }

    /// Fills `out` with left and right for the next moments.
    pub(crate) fn mix(&mut self, out: &mut [[f32; 2]]) {
        for part in out.chunks_mut(CHUNK) {
            self.mix_chunk(part);
        }
    }

    fn mix_chunk(&mut self, out: &mut [[f32; 2]]) {
        out.fill([0.0; 2]);
        let long = out.len() as f32;
        let seconds = long / self.rate as f32;
        // A hundredth of a second for sudden changes.
        let goal = if self.paused { 0.0 } else { self.volume };
        let (from, by) = (self.open, (goal - self.open).clamp(-seconds * 100.0, seconds * 100.0));
        self.open += by;
        if self.paused && from == 0.0 {
            return;
        }
        let mut send = [[0.0f32; 2]; CHUNK];
        let send = &mut send[..out.len()];
        let echoes = self.echo.amount > 0.0;
        let (ear, right, music, rate) = (self.ear, self.right, self.music, self.rate as f64);
        self.voices.retain_mut(|p| {
            let way = (p.goal - p.level).clamp(-p.speed * seconds, p.speed * seconds);
            p.level += way;
            let (l, r) = p.sides(ear, right);
            let level = p.level * if p.music { music } else { 1.0 };
            let new = (l * level, r * level);
            // New ones start at once, unless they fade in.
            let old = p.loud.unwrap_or(if p.level < 1.0 { (0.0, 0.0) } else { new });
            p.loud = Some(new);
            let step = p.sound.rate as f64 / rate * within(p.how.pitch, 0.01, 100.0) as f64;
            let frames = p.sound.frames();
            if old == (0.0, 0.0) && new == (0.0, 0.0) {
                // Too far away to hear, but it goes on.
                p.at += step * long as f64;
                if p.how.repeat {
                    p.at %= frames as f64;
                }
            } else {
                let (dl, dr) = ((new.0 - old.0) / long, (new.1 - old.1) / long);
                let (mut l, mut r) = old;
                for (o, s) in out.iter_mut().zip(send.iter_mut()) {
                    if p.at >= frames as f64 {
                        if !p.how.repeat {
                            break;
                        }
                        p.at %= frames as f64;
                    }
                    let i = p.at as usize;
                    let next = if i + 1 == frames && p.how.repeat { 0 } else { i + 1 };
                    let (a, b, f) = (p.sound.at(i), p.sound.at(next), (p.at - i as f64) as f32);
                    l += dl;
                    r += dr;
                    let v = [(a.0 + (b.0 - a.0) * f) * l, (a.1 + (b.1 - a.1) * f) * r];
                    o[0] += v[0];
                    o[1] += v[1];
                    if echoes && !p.music {
                        s[0] += v[0];
                        s[1] += v[1];
                    }
                    p.at += step;
                }
            }
            (p.how.repeat || p.at < frames as f64) && !(p.ending() && p.level <= 0.0)
        });
        self.echo.mix(send, out, self.rate);
        self.finish(out, from, by / long);
    }

    /// What happens to everything together.
    fn finish(&mut self, out: &mut [[f32; 2]], mut open: f32, by: f32) {
        // Open lets 20 kHz through, and closed 300 Hz.
        let cutoff = 20000.0 * (300.0f32 / 20000.0).powf(self.muffled);
        let soft = 1.0 - (-std::f32::consts::TAU * cutoff / self.rate as f32).exp();
        // A sample every so often, and fewer steps between silent and loud.
        let every = 1.0 + self.crushed * (self.rate as f32 / 5500.0 - 1.0);
        let steps = (15.0 - 11.5 * self.crushed).exp2();
        for o in out {
            open += by;
            for (side, v) in o.iter_mut().enumerate() {
                let low = &mut self.low[side];
                low[0] += (*v - low[0]) * soft;
                low[1] += (low[0] - low[1]) * soft;
                if low[1].abs() < 1e-15 {
                    low[1] = 0.0;
                }
                if self.muffled > 0.0 {
                    *v = low[1];
                }
            }
            if self.crushed > 0.0 {
                self.crush_hold.0 += 1.0;
                if self.crush_hold.0 >= every {
                    self.crush_hold = (self.crush_hold.0 % every, o.map(|v| (v * steps).round() / steps));
                }
                *o = self.crush_hold.1;
            }
            *o = o.map(|v| round_off(v * open));
        }
    }
}

/// Leaves quiet parts alone, and bends loud ones so that they stay under 1.
fn round_off(v: f32) -> f32 {
    const FROM: f32 = 0.7;
    let over = v.abs() - FROM;
    if over <= 0.0 { v } else { (FROM + (1.0 - FROM) * (over / (1.0 - FROM)).tanh()).copysign(v) }
}

/// Plays sounds and music, on the speakers or into memory. Copies share everything.
///
/// ```
/// use hotn::prelude::*;
/// let mixer = Mixer::offscreen();
/// mixer.play(&Sound::coin());
/// mixer.play_at(&Sound::explosion(), vec3(8.0, 0.0, 0.0)); // from the right
/// mixer.update(1.0);
/// let heard = mixer.recording();
/// assert_eq!(heard.seconds(), 1.0);
/// std::fs::write(std::env::temp_dir().join("heard.wav"), heard.to_wav()).unwrap();
/// ```
#[derive(Clone)]
pub struct Mixer(Arc<Inner>);

struct Inner {
    core: Arc<Mutex<Core>>,
    offscreen: bool,
    /// Opened with the first sound, so that silent programs leave the speakers alone.
    #[cfg(feature = "sound")]
    speaker: Mutex<Option<Speaker>>,
}

impl std::fmt::Debug for Mixer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let core = self.core();
        write!(f, "Mixer({} playing, problem: {:?})", core.voices.len(), core.problem)
    }
}

impl Default for Mixer {
    fn default() -> Mixer {
        Mixer::new()
    }
}

/// The lock, also if a thread went down while it had it. The numbers in there are fine either way.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Mixer {
    /// For the speakers. They are opened with the first sound.
    pub fn new() -> Mixer {
        #[allow(unused_mut)]
        let mut core = Core::new();
        #[cfg(not(feature = "sound"))]
        {
            core.problem = Some("hotn was built without the feature `sound`".into());
        }
        Mixer::from_core(core, false)
    }

    /// Mixes into memory. [`Mixer::update`] moves it on, and [`Mixer::recording`] returns what there was to hear.
    pub fn offscreen() -> Mixer {
        Mixer::from_core(Core { kept: Some(Vec::new()), ..Core::new() }, true)
    }

    // Browsers have one thread, and what plays there cannot go to another.
    #[allow(clippy::arc_with_non_send_sync)]
    fn from_core(core: Core, offscreen: bool) -> Mixer {
        Mixer(Arc::new(Inner {
            core: Arc::new(Mutex::new(core)), offscreen,
            #[cfg(feature = "sound")]
            speaker: Mutex::new(None),
        }))
    }

    fn core(&self) -> MutexGuard<'_, Core> {
        lock(&self.0.core)
    }

    fn start(&self, sound: &Sound, how: Play, music: bool, fade: f32) -> Voice {
        #[cfg(feature = "sound")]
        if !self.0.offscreen {
            lock(&self.0.speaker).get_or_insert_with(|| Speaker::open(&self.0.core));
        }
        self.core().start(sound, how, music, fade)
    }

    /// Plays it once.
    pub fn play(&self, sound: &Sound) -> Voice {
        self.play_with(sound, Play::default())
    }

    /// Plays it once from this place. [`Mixer::listen`] says where the ears are.
    pub fn play_at(&self, sound: &Sound, place: Vec3) -> Voice {
        self.play_with(sound, Play { place: Some(place), ..Play::default() })
    }

    /// Plays it as you like it.
    ///
    /// ```
    /// use hotn::prelude::*;
    /// fn engine(mixer: &Mixer, hum: &Sound, car: Vec3) -> Voice {
    ///     mixer.play_with(hum, Play { place: Some(car), repeat: true, volume: 0.6, ..Play::default() })
    /// }
    /// ```
    pub fn play_with(&self, sound: &Sound, how: Play) -> Voice {
        self.start(sound, how, false, 0.0)
    }

    /// Plays it over and over, while the music from before fades out. Both take `fade` seconds. Nothing happens if it
    /// plays already, so you can call it in every frame.
    pub fn music(&self, sound: &Sound, fade: f32) {
        {
            let mut core = self.core();
            let mut plays = false;
            for p in core.voices.iter_mut().filter(|p| p.music && !p.ending()) {
                if Arc::ptr_eq(&p.sound.samples, &sound.samples) {
                    plays = true;
                } else {
                    p.fade(0.0, fade);
                }
            }
            if plays {
                return;
            }
        }
        self.start(sound, Play { repeat: true, ..Play::default() }, true, fade);
    }

    /// Fades the music out.
    pub fn stop_music(&self, fade: f32) {
        self.core().voices.iter_mut().filter(|p| p.music && !p.ending()).for_each(|p| p.fade(0.0, fade));
    }

    /// Stops it, and takes `fade` seconds for that. 0 is at once.
    pub fn stop(&self, voice: Voice, fade: f32) {
        if let Some(p) = self.core().find(voice) {
            p.fade(0.0, fade);
        }
    }

    /// Stops everything, also the music.
    pub fn stop_all(&self, fade: f32) {
        self.core().voices.iter_mut().filter(|p| !p.ending()).for_each(|p| p.fade(0.0, fade));
    }

    /// Whether it is still to be heard. No longer once you stopped it.
    pub fn is_playing(&self, voice: Voice) -> bool {
        self.core().find(voice).is_some()
    }

    /// Changes how something plays while it does. Nothing happens if it is over.
    ///
    /// ```
    /// use hotn::prelude::*;
    /// fn every_frame(mixer: &Mixer, engine: Voice, car: Vec3, speed: f32) {
    ///     mixer.change(engine, |p| {
    ///         p.place = Some(car);
    ///         p.pitch = 0.8 + speed * 0.05;
    ///     });
    /// }
    /// ```
    pub fn change(&self, voice: Voice, change: impl FnOnce(&mut Play)) {
        // Outside of the lock, because `change` could use the mixer.
        let Some(mut how) = self.core().find(voice).map(|p| p.how) else { return };
        change(&mut how);
        if let Some(p) = self.core().find(voice) {
            p.how = how;
        }
    }

    /// Puts the ears where the camera is. [`Context::look`](crate::app::Context::look) does it for you.
    pub fn listen(&self, camera: &Camera) {
        let mut core = self.core();
        // Up and down do not matter, but a camera on its side would swap left and right halfway.
        (core.ear, core.right) = (camera.eye, Camera { roll: 0.0, ..*camera }.right());
    }

    /// Loudness of everything. 1 is normal.
    pub fn set_volume(&self, volume: f32) {
        self.core().volume = within(volume, 0.0, 4.0);
    }

    /// Loudness of the music alone. 1 is normal.
    pub fn set_music_volume(&self, volume: f32) {
        self.core().music = within(volume, 0.0, 4.0);
    }

    /// Stops the time for all sounds, for a menu. They go on where they were.
    pub fn pause(&self, on: bool) {
        self.core().paused = on;
    }

    /// The echo of a room, for everything but the music. `amount` is from 0 to 1, and `seconds` is how long it takes to fade:
    /// 0.4 is a small room, 1.5 a hall and 4 a cathedral.
    pub fn set_echo(&self, amount: f32, seconds: f32) {
        let echo = &mut self.core().echo;
        (echo.amount, echo.seconds) = (within(amount, 0.0, 1.0), within(seconds, 0.05, 20.0));
    }

    /// Takes the high tones away, as under water or behind a door. From 0 to 1.
    pub fn set_muffled(&self, amount: f32) {
        self.core().muffled = within(amount, 0.0, 1.0);
    }

    /// Makes everything rough, like the few bits of an old console. From 0 to 1.
    pub fn set_crushed(&self, amount: f32) {
        self.core().crushed = within(amount, 0.0, 1.0);
    }

    /// Call it after each frame, with the seconds that it took. `hotn::app` does it for you.
    ///
    /// On the desktop, sounds go on without it. Browsers and [`Mixer::offscreen`] need it.
    pub fn update(&self, seconds: f32) {
        #[cfg(all(target_arch = "wasm32", feature = "sound"))]
        if let Some(s) = &mut *lock(&self.0.speaker) {
            s.update(&self.0.core);
        }
        let mut core = self.core();
        // Without speakers, sounds have to end anyway. Someone could wait for it.
        if !self.0.offscreen && core.problem.is_none() {
            return;
        }
        core.owed += within(seconds, 0.0, 600.0) as f64 * core.rate as f64;
        // Sixty times a sixtieth is a little less than one.
        let mut left = (core.owed + 0.01) as usize;
        core.owed -= left as f64;
        let mut out = [[0.0; 2]; CHUNK];
        while left > 0 {
            let part = &mut out[..left.min(CHUNK)];
            core.mix(part);
            if let Some(kept) = &mut core.kept {
                kept.extend(part.iter().flatten());
            }
            left -= part.len();
        }
    }

    /// All that there was to hear since the last call, in stereo. Only after [`Mixer::offscreen`], otherwise it is empty.
    pub fn recording(&self) -> Sound {
        let mut core = self.core();
        let samples = core.kept.as_mut().map(std::mem::take).unwrap_or_default();
        Sound { samples: samples.into(), channels: 2, rate: OFFSCREEN }
    }

    /// Why nothing is to be heard, if there is a reason, such as a computer without speakers. Games can go on without sound.
    pub fn problem(&self) -> Option<String> {
        self.core().problem.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32) -> Sound {
        Sound::from_samples(&vec![0.5; (seconds * 48000.0) as usize], 1, 48000).unwrap()
    }

    fn after(m: &Mixer, seconds: f32) -> Vec<[f32; 2]> {
        m.update(seconds);
        m.recording().samples().chunks(2).map(|c| [c[0], c[1]]).collect()
    }

    fn end(m: &Mixer, seconds: f32) -> [f32; 2] {
        *after(m, seconds).last().unwrap()
    }

    fn loudest(v: &[[f32; 2]]) -> f32 {
        v.iter().flatten().fold(0.0, |a, b| a.max(b.abs()))
    }

    #[test]
    fn it_plays_and_ends() {
        let m = Mixer::offscreen();
        let v = m.play(&tone(0.1));
        let heard = after(&m, 0.05);
        assert_eq!(heard.len(), 2400);
        assert!(heard.iter().all(|s| *s == [0.5, 0.5]) && m.is_playing(v));
        let heard = after(&m, 0.1);
        assert_eq!((heard[2399], heard[2400]), ([0.5, 0.5], [0.0, 0.0]));
        assert!(!m.is_playing(v) && m.problem().is_none());
    }

    #[test]
    fn frames_add_up() {
        let m = Mixer::offscreen();
        (0..60).for_each(|_| m.update(1.0 / 60.0));
        assert_eq!(m.recording().seconds(), 1.0);
        (0..700).for_each(|_| m.update(0.01 / 7.0));
        assert!((m.recording().seconds() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn sounds_come_from_their_side() {
        let m = Mixer::offscreen();
        m.listen(&Camera::new(Vec3::ZERO, Vec3::NEG_Z));
        let v = m.play_at(&tone(9.0), Vec3::X * 2.0);
        let [l, r] = end(&m, 0.1);
        assert!(r > 0.49 && l < r * 0.6, "{l} {r}");
        // Turn around.
        m.listen(&Camera::new(Vec3::ZERO, Vec3::Z));
        let [l, r] = end(&m, 0.1);
        assert!(l > 0.49 && r < l * 0.6, "{l} {r}");
        // Twice as far is half as loud, and far away there is nothing.
        m.change(v, |p| p.place = Some(Vec3::X * -4.0));
        assert!((end(&m, 0.1)[1] - 0.25).abs() < 0.01);
        m.change(v, |p| p.place = Some(Vec3::X * 40.0));
        assert_eq!(end(&m, 0.1), [0.0, 0.0]);
        assert!(m.is_playing(v));
        // In your own head it is on both sides, and nonsense is silent.
        m.change(v, |p| p.place = Some(Vec3::ZERO));
        assert_eq!(end(&m, 0.1), [0.5, 0.5]);
        m.change(v, |p| p.place = Some(Vec3::NAN));
        assert_eq!(end(&m, 0.1), [0.0, 0.0]);
    }

    #[test]
    fn pitch_changes_the_length() {
        let m = Mixer::offscreen();
        let v = m.play_with(&tone(1.0), Play { pitch: 2.0, ..Play::default() });
        m.update(0.49);
        assert!(m.is_playing(v));
        m.update(0.02);
        assert!(!m.is_playing(v));
    }

    #[test]
    fn repeating_leaves_no_gap() {
        let m = Mixer::offscreen();
        // One wave of 100 Hz.
        let wave: Vec<f32> = (0..441).map(|i| (i as f32 / 441.0 * std::f32::consts::TAU).sin() * 0.5).collect();
        let v = m.play_with(&Sound::from_samples(&wave, 1, 44100).unwrap(), Play { repeat: true, ..Play::default() });
        let heard = after(&m, 1.0);
        let jump = heard.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.01, "{jump}");
        m.stop(v, 0.0);
        assert!(!m.is_playing(v));
        let heard = after(&m, 0.1);
        let jump = heard.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.02 && loudest(&heard[1000..]) == 0.0, "{jump}");
    }

    #[test]
    fn music_fades_from_one_to_the_next() {
        let m = Mixer::offscreen();
        let (a, b) = (tone(0.3), tone(0.7));
        m.music(&a, 0.0);
        assert_eq!(end(&m, 0.1), [0.5, 0.5]);
        for _ in 0..10 {
            m.music(&a.clone(), 1.0);
        }
        assert_eq!(end(&m, 0.5), [0.5, 0.5]);
        m.music(&b, 1.0);
        let heard = after(&m, 1.1);
        assert!(heard.iter().all(|s| (s[0] - 0.5).abs() < 0.01));
        // Back before the first is gone.
        m.music(&a, 1.0);
        m.update(0.2);
        m.music(&b, 1.0);
        m.recording();
        assert!((end(&m, 1.1)[0] - 0.5).abs() < 0.01);
        m.set_music_volume(0.5);
        assert!((end(&m, 0.1)[0] - 0.25).abs() < 0.01);
        m.stop_music(0.2);
        assert_eq!(end(&m, 0.3), [0.0, 0.0]);
    }

    #[test]
    fn many_sounds_stay_below_the_limit() {
        let m = Mixer::offscreen();
        let music = tone(0.5);
        m.music(&music, 0.0);
        let hum = m.play_with(&tone(0.5), Play { repeat: true, ..Play::default() });
        for _ in 0..500 {
            m.play(&tone(1.0));
        }
        assert_eq!(m.core().voices.len(), MOST);
        assert!(m.is_playing(hum) && m.core().voices.iter().any(|p| p.music));
        let peak = loudest(&after(&m, 0.1));
        assert!(peak > 0.9 && peak <= 1.0, "{peak}");
    }

    #[test]
    fn a_pause_stops_the_time() {
        let m = Mixer::offscreen();
        let v = m.play(&tone(0.5));
        m.update(0.1);
        m.pause(true);
        m.update(5.0);
        assert!(m.is_playing(v));
        m.recording();
        assert_eq!(end(&m, 0.1), [0.0, 0.0]);
        m.pause(false);
        assert_eq!(end(&m, 0.1), [0.5, 0.5]);
        m.set_volume(0.0);
        assert_eq!(end(&m, 0.1), [0.0, 0.0]);
        m.update(0.3);
        assert!(!m.is_playing(v));
    }

    #[test]
    fn echoes_ring_on_and_fade() {
        let m = Mixer::offscreen();
        let click = Sound::from_samples(&[1.0; 480], 1, 48000).unwrap();
        m.set_echo(0.5, 1.0);
        m.play(&click);
        let heard = after(&m, 3.0);
        let part = |from: f32| loudest(&heard[(from * 48000.0) as usize..][..4800]);
        assert!(part(0.1) > 0.02 && part(0.1) > part(0.5) * 2.0 && part(0.5) > part(1.0) * 2.0, "{} {} {}", part(0.1), part(0.5), part(1.0));
        assert_eq!(part(2.8), 0.0);
        // The longest there is does not build up.
        m.set_echo(1.0, 20.0);
        m.play_with(&Sound::explosion(), Play { repeat: true, ..Play::default() });
        assert!(loudest(&after(&m, 30.0)) <= 1.0);
        // Not for the music.
        let m = Mixer::offscreen();
        m.set_echo(1.0, 1.0);
        m.music(&tone(0.5), 0.0);
        m.update(0.2);
        m.stop_music(0.0);
        m.update(0.1);
        m.recording();
        assert_eq!(loudest(&after(&m, 0.2)), 0.0);
    }

    #[test]
    fn effects_change_what_they_should() {
        // How far the values jump, which is a lot for high tones.
        let rough = |high: f32, set: &dyn Fn(&Mixer)| {
            let m = Mixer::offscreen();
            set(&m);
            m.play(&crate::sound::Synth { wave: crate::sound::Wave::Sine, pitch: high, hold: 1.0, ..Default::default() }.sound());
            loudest(&after(&m, 0.5)[4800..])
        };
        let plain = rough(4000.0, &|_| {});
        assert!(rough(4000.0, &|m| m.set_muffled(1.0)) < plain * 0.05);
        assert!(rough(100.0, &|m| m.set_muffled(1.0)) > plain * 0.8);
        let m = Mixer::offscreen();
        m.set_crushed(1.0);
        m.play(&crate::sound::Synth { hold: 1.0, volume: 0.9, wave: crate::sound::Wave::Sine, ..Default::default() }.sound());
        let mut values: Vec<i32> = after(&m, 0.5).iter().map(|s| (s[0] * 10000.0) as i32).collect();
        values.sort();
        values.dedup();
        assert!(values.len() < 30, "{}", values.len());
    }

    #[test]
    fn nonsense_does_no_harm() {
        let (m, n) = (Mixer::offscreen(), f32::NAN);
        for v in [n, f32::INFINITY, -1.0] {
            m.set_volume(v);
            m.set_music_volume(v);
            m.set_echo(v, v);
            m.set_muffled(v);
            m.set_crushed(v);
            m.play_with(&tone(0.1), Play { volume: v, pitch: v, pan: v, place: Some(Vec3::splat(v)), near: v, far: v, repeat: true });
            m.music(&tone(0.1), v);
            m.update(v.min(0.1));
            m.update(0.1);
        }
        assert!(m.recording().samples().iter().all(|s| s.is_finite()));
        // Still works.
        m.stop_all(0.0);
        (m.set_volume(1.0), m.set_echo(0.0, 1.0), m.set_muffled(0.0), m.set_crushed(0.0));
        m.play(&Sound::from_samples(&[], 1, 8000).unwrap());
        m.update(60.0);
        m.recording();
        m.play(&tone(1.0));
        assert_eq!(end(&m, 0.5), [0.5, 0.5]);
    }
}
