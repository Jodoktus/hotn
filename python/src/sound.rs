//! Sounds, tunes and the mixer that plays them.
use crate::V3;
use engine::sound;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;

fn mistake(e: String) -> PyErr {
    PyValueError::new_err(e)
}

fn wave(name: &str) -> PyResult<sound::Wave> {
    sound::WAVES.iter().find(|w| w.0 == name).map(|w| w.1).ok_or_else(|| {
        mistake(format!("there is no wave called {name:?}. There are {}", sound::WAVES.map(|w| w.0).join(", ")))
    })
}

/// Something to play.
#[pyclass(frozen, module = "hotn")]
pub struct Sound(sound::Sound);

#[pymethods]
impl Sound {
    #[staticmethod]
    #[pyo3(signature = (samples, channels=1, rate=44100))]
    fn from_samples(samples: &Bound<'_, PyAny>, channels: usize, rate: u32) -> PyResult<Sound> {
        let samples: Vec<f32> = samples.try_iter()?.map(|v| v?.extract()).collect::<PyResult<_>>()?;
        sound::Sound::from_samples(&samples, channels, rate).map(Sound).map_err(mistake)
    }

    #[staticmethod]
    fn from_wav(file: &[u8]) -> PyResult<Sound> {
        sound::Sound::from_wav(file).map(Sound).map_err(mistake)
    }

    #[staticmethod]
    #[pyo3(signature = (wave="square", pitch=440.0, slide=0.0, vibrato=0.0, vibrato_speed=6.0, attack=0.0, hold=0.0, fade=0.2, volume=0.3))]
    #[allow(clippy::too_many_arguments)]
    fn synth(
        py: Python, wave: &str, pitch: f32, slide: f32, vibrato: f32, vibrato_speed: f32, attack: f32, hold: f32, fade: f32, volume: f32,
    ) -> PyResult<Sound> {
        let synth = sound::Synth { wave: self::wave(wave)?, pitch, slide, vibrato, vibrato_speed, attack, hold, fade, volume };
        Ok(Sound(py.detach(|| synth.sound())))
    }

    #[staticmethod]
    fn jump() -> Sound {
        Sound(sound::Sound::jump())
    }

    #[staticmethod]
    fn step() -> Sound {
        Sound(sound::Sound::step())
    }

    #[staticmethod]
    fn land() -> Sound {
        Sound(sound::Sound::land())
    }

    #[staticmethod]
    fn hit() -> Sound {
        Sound(sound::Sound::hit())
    }

    #[staticmethod]
    fn coin() -> Sound {
        Sound(sound::Sound::coin())
    }

    #[staticmethod]
    fn power_up() -> Sound {
        Sound(sound::Sound::power_up())
    }

    #[staticmethod]
    fn laser() -> Sound {
        Sound(sound::Sound::laser())
    }

    #[staticmethod]
    fn explosion() -> Sound {
        Sound(sound::Sound::explosion())
    }

    #[staticmethod]
    fn splash() -> Sound {
        Sound(sound::Sound::splash())
    }

    #[staticmethod]
    fn click() -> Sound {
        Sound(sound::Sound::click())
    }

    #[pyo3(signature = (other, after=0.0))]
    fn plus(&self, other: &Sound, after: f32) -> Sound {
        Sound(self.0.plus(&other.0, after))
    }

    fn to_wav<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.0.to_wav())
    }

    #[getter]
    fn seconds(&self) -> f32 {
        self.0.seconds()
    }

    #[getter]
    fn channels(&self) -> usize {
        self.0.channels()
    }

    #[getter]
    fn rate(&self) -> u32 {
        self.0.rate()
    }

    #[getter]
    fn samples(&self) -> Vec<f32> {
        self.0.samples().to_vec()
    }

    fn __repr__(&self) -> String {
        format!("{:?}", self.0)
    }
}

/// Music from letters.
#[pyclass(module = "hotn")]
pub struct Tune(sound::Tune);

#[pymethods]
impl Tune {
    #[new]
    fn new(speed: f32) -> Tune {
        Tune(sound::Tune::new(speed))
    }

    #[pyo3(signature = (wave, notes, volume=0.3, slide=0.0, vibrato=0.0, vibrato_speed=6.0, attack=0.0, fade=0.2))]
    #[allow(clippy::too_many_arguments)]
    fn part<'py>(
        mut this: PyRefMut<'py, Self>, wave: &str, notes: &str, volume: f32, slide: f32, vibrato: f32, vibrato_speed: f32, attack: f32, fade: f32,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let synth = sound::Synth { wave: self::wave(wave)?, volume, slide, vibrato, vibrato_speed, attack, fade, ..sound::Synth::default() };
        this.0 = this.0.clone().part(synth, notes).map_err(mistake)?;
        Ok(this)
    }

    fn sound(&self, py: Python) -> Sound {
        let tune = &self.0;
        Sound(py.detach(|| tune.sound()))
    }
}

/// Something that is playing.
#[pyclass(frozen, eq, hash, from_py_object, module = "hotn")]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Voice(sound::Voice);

/// Plays sounds and music.
#[pyclass(frozen, module = "hotn")]
pub struct Mixer(pub sound::Mixer);

#[pymethods]
impl Mixer {
    #[new]
    fn new() -> Mixer {
        Mixer(sound::Mixer::new())
    }

    #[staticmethod]
    fn offscreen() -> Mixer {
        Mixer(sound::Mixer::offscreen())
    }

    #[pyo3(signature = (sound, volume=1.0, pitch=1.0, pan=0.0, place=None, near=2.0, far=40.0, repeat=false))]
    #[allow(clippy::too_many_arguments)]
    fn play(&self, sound: &Sound, volume: f32, pitch: f32, pan: f32, place: Option<V3>, near: f32, far: f32, repeat: bool) -> Voice {
        Voice(self.0.play_with(&sound.0, sound::Play { volume, pitch, pan, place: place.map(V3::v), near, far, repeat }))
    }

    fn play_at(&self, sound: &Sound, place: V3) -> Voice {
        Voice(self.0.play_at(&sound.0, place.v()))
    }

    #[pyo3(signature = (voice, volume=None, pitch=None, pan=None, place=None, near=None, far=None, repeat=None))]
    #[allow(clippy::too_many_arguments)]
    fn change(
        &self, voice: Voice, volume: Option<f32>, pitch: Option<f32>, pan: Option<f32>, place: Option<V3>, near: Option<f32>, far: Option<f32>,
        repeat: Option<bool>,
    ) {
        self.0.change(voice.0, |p| {
            p.volume = volume.unwrap_or(p.volume);
            p.pitch = pitch.unwrap_or(p.pitch);
            p.pan = pan.unwrap_or(p.pan);
            p.place = place.map(V3::v).or(p.place);
            p.near = near.unwrap_or(p.near);
            p.far = far.unwrap_or(p.far);
            p.repeat = repeat.unwrap_or(p.repeat);
        });
    }

    #[pyo3(signature = (sound, fade=1.0))]
    fn music(&self, sound: &Sound, fade: f32) {
        self.0.music(&sound.0, fade);
    }

    #[pyo3(signature = (fade=1.0))]
    fn stop_music(&self, fade: f32) {
        self.0.stop_music(fade);
    }

    #[pyo3(signature = (voice, fade=0.0))]
    fn stop(&self, voice: Voice, fade: f32) {
        self.0.stop(voice.0, fade);
    }

    #[pyo3(signature = (fade=0.0))]
    fn stop_all(&self, fade: f32) {
        self.0.stop_all(fade);
    }

    fn is_playing(&self, voice: Voice) -> bool {
        self.0.is_playing(voice.0)
    }

    fn listen(&self, camera: &crate::Camera) {
        self.0.listen(&camera.0);
    }

    fn set_volume(&self, volume: f32) {
        self.0.set_volume(volume);
    }

    fn set_music_volume(&self, volume: f32) {
        self.0.set_music_volume(volume);
    }

    #[pyo3(signature = (on=true))]
    fn pause(&self, on: bool) {
        self.0.pause(on);
    }

    #[pyo3(signature = (amount, seconds=1.0))]
    fn set_echo(&self, amount: f32, seconds: f32) {
        self.0.set_echo(amount, seconds);
    }

    fn set_muffled(&self, amount: f32) {
        self.0.set_muffled(amount);
    }

    fn set_crushed(&self, amount: f32) {
        self.0.set_crushed(amount);
    }

    fn update(&self, py: Python, seconds: f32) {
        py.detach(|| self.0.update(seconds));
    }

    fn recording(&self) -> Sound {
        Sound(self.0.recording())
    }

    #[getter]
    fn problem(&self) -> Option<String> {
        self.0.problem()
    }
}
