//! Brings what the mixer makes to the speakers: ALSA on Linux, cpal on Windows and Macs, and Web Audio in browsers.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use desktop::Speaker;
#[cfg(target_arch = "wasm32")]
pub(crate) use web::Speaker;

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use crate::mixer::{lock, Core};
    use std::sync::{Arc, Mutex, Weak};
    use std::time::Duration;

    /// A thread that plays for as long as the mixer is there.
    pub(crate) struct Speaker;

    impl Speaker {
        pub(crate) fn open(core: &Arc<Mutex<Core>>) -> Speaker {
            let weak = Arc::downgrade(core);
            let thread = std::thread::Builder::new().name("hotn sound".into()).spawn(move || {
                // Returns when something breaks, such as headphones that someone pulls out. New ones may come.
                while weak.strong_count() > 0 {
                    let result = play(&weak);
                    let Some(core) = weak.upgrade() else { return };
                    if let Err(e) = result {
                        lock(&core).problem = Some(e);
                    }
                    drop(core);
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
            if let Err(e) = thread {
                lock(core).problem = Some(format!("no thread for sound: {e}"));
            }
            Speaker
        }
    }

    /// From now on, the speakers ask for sound.
    fn begin(core: &Weak<Mutex<Core>>, rate: u32) {
        if let Some(core) = core.upgrade() {
            let mut core = lock(&core);
            core.set_rate(rate);
            core.problem = None;
        }
    }

    /// False if the mixer is gone.
    fn fill(core: &Weak<Mutex<Core>>, out: &mut [[f32; 2]]) -> bool {
        let Some(core) = core.upgrade() else { return false };
        // Not all under one lock, so that the program never waits long.
        for part in out.chunks_mut(256) {
            lock(&core).mix(part);
        }
        true
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn play(core: &Weak<Mutex<Core>>) -> Result<(), String> {
        use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr};
        type Pcm = *mut c_void;
        const RATE: u32 = 48000;
        const MICROSECONDS: c_uint = 40_000;
        const READ_WRITE_INTERLEAVED: c_int = 3;
        const FLOAT: c_int = if cfg!(target_endian = "little") { 14 } else { 15 };

        /// Otherwise ALSA writes to the terminal when there is no sound card. It gets more values than these, which C allows.
        extern "C" fn quiet(_: *const c_char, _: c_int, _: *const c_char, _: c_int, _: *const c_char) {}

        struct Open<'a>(Pcm, libloading::Symbol<'a, unsafe extern "C" fn(Pcm) -> c_int>);
        impl Drop for Open<'_> {
            fn drop(&mut self) {
                unsafe { (self.1)(self.0) };
            }
        }

        // The types are those of alsa/pcm.h, which have not changed since 1.0.
        unsafe {
            let alsa = libloading::Library::new("libasound.so.2").map_err(|e| format!("no ALSA for sound: {e}"))?;
            // Its plugins leave threads behind, so it has to stay.
            let alsa = std::mem::ManuallyDrop::new(alsa);
            macro_rules! find {
                ($name:literal, $type:ty) => {
                    alsa.get::<$type>(concat!($name, "\0").as_bytes()).map_err(|e| format!("this ALSA is too old: {e}"))?
                };
            }
            let set_quiet = find!("snd_lib_error_set_handler", unsafe extern "C" fn(*const c_void) -> c_int);
            let open = find!("snd_pcm_open", unsafe extern "C" fn(*mut Pcm, *const c_char, c_int, c_int) -> c_int);
            let set = find!("snd_pcm_set_params", unsafe extern "C" fn(Pcm, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int);
            let write = find!("snd_pcm_writei", unsafe extern "C" fn(Pcm, *const c_void, c_ulong) -> c_long);
            let recover = find!("snd_pcm_recover", unsafe extern "C" fn(Pcm, c_int, c_int) -> c_int);
            let close = find!("snd_pcm_close", unsafe extern "C" fn(Pcm) -> c_int);
            let text = find!("snd_strerror", unsafe extern "C" fn(c_int) -> *const c_char);
            let check = |what: &str, code: c_int| {
                if code < 0 { Err(format!("{what}: {}", CStr::from_ptr(text(code)).to_string_lossy())) } else { Ok(()) }
            };
            set_quiet(quiet as *const c_void);
            let mut pcm: Pcm = std::ptr::null_mut();
            check("no speakers", open(&mut pcm, c"default".as_ptr(), 0, 0))?;
            let pcm = Open(pcm, close);
            check("the speakers do not take this sound", set(pcm.0, FLOAT, READ_WRITE_INTERLEAVED, 2, RATE, 1, MICROSECONDS))?;
            begin(core, RATE);
            let mut out = [[0.0f32; 2]; 480];
            while fill(core, &mut out) {
                let mut left = &out[..];
                while !left.is_empty() {
                    // Waits until there is room.
                    match write(pcm.0, left.as_ptr().cast(), left.len() as c_ulong) {
                        n if n >= 0 => left = &left[(n as usize).min(left.len())..],
                        // The computer was too busy, or slept.
                        n => check("the speakers are gone", recover(pcm.0, n as c_int, 1))?,
                    }
                }
            }
        }
        Ok(())
    }

    #[cfg(any(windows, target_vendor = "apple"))]
    fn play(core: &Weak<Mutex<Core>>) -> Result<(), String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use cpal::{ErrorKind, SampleFormat};
        use std::sync::mpsc;

        let device = cpal::default_host().default_output_device().ok_or("no speakers")?;
        let config = device.default_output_config().map_err(|e| format!("no speakers: {e}"))?;
        let (rate, format) = (config.sample_rate(), config.sample_format());
        let (broken, breaks) = mpsc::channel();

        fn stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
            device: &cpal::Device, config: cpal::StreamConfig, core: Weak<Mutex<Core>>, broken: mpsc::Sender<String>,
        ) -> Result<cpal::Stream, cpal::Error> {
            let channels = config.channels.max(1) as usize;
            let mut mixed = Vec::new();
            device.build_output_stream(
                config,
                move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                    mixed.clear();
                    mixed.resize(out.len() / channels, [0.0f32; 2]);
                    fill(&core, &mut mixed);
                    for (o, m) in out.chunks_mut(channels).zip(&mixed) {
                        for (i, o) in o.iter_mut().enumerate() {
                            // Left and right come first, whatever else there is.
                            *o = T::from_sample(match i {
                                _ if channels == 1 => (m[0] + m[1]) / 2.0,
                                0 | 1 => m[i],
                                _ => 0.0,
                            });
                        }
                    }
                },
                move |e| if !matches!(e.kind(), ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                    let _ = broken.send(format!("the speakers are gone: {e}"));
                },
                None,
            )
        }
        let make = match format {
            SampleFormat::F32 => stream::<f32>,
            SampleFormat::I16 => stream::<i16>,
            SampleFormat::I32 => stream::<i32>,
            other => return Err(format!("speakers that want {other} are not supported")),
        };
        let stream = make(&device, config.into(), core.clone(), broken).map_err(|e| format!("the speakers do not open: {e}"))?;
        begin(core, rate);
        stream.play().map_err(|e| format!("the speakers do not start: {e}"))?;
        while core.strong_count() > 0 {
            match breaks.recv_timeout(Duration::from_millis(100)) {
                Ok(e) => return Err(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the speakers are gone".into()),
            }
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "freebsd", windows, target_vendor = "apple")))]
    fn play(core: &Weak<Mutex<Core>>) -> Result<(), String> {
        let _ = (begin, fill);
        let _ = core;
        Err("hotn cannot play sound on this system yet".into())
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use crate::mixer::{lock, Core};
    use std::sync::{Arc, Mutex};
    use wasm_bindgen::prelude::*;
    use web_sys::{AudioContext, AudioContextState, Event, Window};

    /// Browsers stay silent until someone clicks, taps or presses a key.
    const GESTURES: [&str; 4] = ["pointerdown", "pointerup", "touchend", "keydown"];

    /// Mixes a little ahead of time in every frame, and lines the pieces up.
    pub(crate) struct Speaker(Option<Output>);

    struct Output {
        audio: AudioContext,
        window: Window,
        wake: Closure<dyn FnMut(Event)>,
        /// When the next piece starts, in samples.
        next: f64,
        /// Seconds to be ahead. More if frames take long.
        ahead: f64,
    }

    impl Drop for Output {
        fn drop(&mut self) {
            for name in GESTURES {
                let _ = self.window.remove_event_listener_with_callback_and_bool(name, self.wake.as_ref().unchecked_ref(), true);
            }
            let _ = self.audio.close();
        }
    }

    fn output() -> Result<Output, JsValue> {
        let window = web_sys::window().ok_or("there is no web page")?;
        let audio = AudioContext::new()?;
        let same = audio.clone();
        // Before the page gets to see the event, because it may keep it for itself.
        let wake = Closure::<dyn FnMut(Event)>::new(move |_| if same.state() != AudioContextState::Running {
            let _ = same.resume();
        });
        for name in GESTURES {
            window.add_event_listener_with_callback_and_bool(name, wake.as_ref().unchecked_ref(), true)?;
        }
        Ok(Output { audio, window, wake, next: 0.0, ahead: 0.05 })
    }

    impl Speaker {
        pub(crate) fn open(core: &Arc<Mutex<Core>>) -> Speaker {
            match output() {
                Ok(o) => {
                    lock(core).set_rate(o.audio.sample_rate() as u32);
                    // This may be the click that it waited for.
                    let _ = o.audio.resume();
                    Speaker(Some(o))
                }
                Err(e) => {
                    let why = e.as_string().or_else(|| js_message(&e)).unwrap_or_default();
                    lock(core).problem = Some(format!("this browser cannot play sound: {why}"));
                    Speaker(None)
                }
            }
        }

        pub(crate) fn update(&mut self, core: &Arc<Mutex<Core>>) {
            let Some(o) = &mut self.0 else { return };
            let mut core = lock(core);
            if o.audio.state() != AudioContextState::Running {
                core.wait();
                return;
            }
            if o.fill(&mut core).is_err() {
                core.problem = Some("this browser cannot play sound".into());
                self.0 = None;
            }
        }
    }

    fn js_message(e: &JsValue) -> Option<String> {
        e.dyn_ref::<js_sys::Error>().map(|e| String::from(e.message()))
    }

    impl Output {
        fn fill(&mut self, core: &mut Core) -> Result<(), JsValue> {
            let rate = self.audio.sample_rate();
            let now = (self.audio.current_time() * rate as f64).round();
            if self.next < now {
                // There was a gap. The first time is none.
                if self.next > 0.0 && now - self.next < rate as f64 {
                    self.ahead = (self.ahead * 1.5).min(0.25);
                }
                self.next = now + (rate * 0.01).round() as f64;
            }
            let count = (now + self.ahead * rate as f64 - self.next).ceil();
            if count < 1.0 {
                return Ok(());
            }
            let mut out = vec![[0.0f32; 2]; count as usize];
            core.mix(&mut out);
            let piece = self.audio.create_buffer(2, out.len() as u32, rate)?;
            for side in 0..2 {
                let one: Vec<f32> = out.iter().map(|s| s[side]).collect();
                piece.copy_to_channel(&one, side as i32)?;
            }
            let source = self.audio.create_buffer_source()?;
            source.set_buffer(Some(&piece));
            source.connect_with_audio_node(&self.audio.destination())?;
            source.start_with_when(self.next / rate as f64)?;
            self.next += count;
            Ok(())
        }
    }
}
