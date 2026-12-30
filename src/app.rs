//! Opens a window, or finds a place on a web page, and calls you for every frame. It needs the feature `window`,
//! which is on by default.
//!
//! ```no_run
//! use hotn::prelude::*;
//!
//! fn main() -> Result<(), String> {
//!     // The first closure runs once. What it returns comes back in every frame, as `score` here.
//!     hotn::app::run("My game", |_gfx| Ok(0), |score, cx| {
//!         if cx.input.pressed(Key::Space) {
//!             *score += 1;
//!         }
//!         cx.look(&Camera::new(vec3(0.0, 1.5, 4.0), Vec3::ZERO));
//!         let turn = Mat4::from_rotation_y(cx.time);
//!         cx.frame.shapes(Light::day()).cube(&turn, Vec3::ZERO, Vec3::ONE, WHITE, vec3(1.0, 0.4, 0.3));
//!         cx.ui().center(12.0, 2.0, [1.0; 4], &format!("score {score}"));
//!     })
//! }
//! ```
//!
//! To run your own window instead, see `examples/cube.rs`.
use crate::camera::Camera;
use crate::gfx::{Frame, Gfx};
use crate::mesh::Ui;
use crate::sound::Mixer;
use glam::Vec2;
use std::collections::HashSet;
use std::sync::Arc;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

/// A key, by its place on an American keyboard: `Key::KeyW`, `Key::Space`, `Key::Escape`.
pub use winit::keyboard::KeyCode as Key;

/// Finds a key by its name, for settings files and other languages. Knows the names of [`Key`], such as `KeyW` and
/// `ArrowUp`, and short ones: `w`, `7`, `up`, `shift`, `ctrl`, `alt`. Upper and lower case are the same.
///
/// ```
/// use hotn::app::{key_named, Key};
/// assert_eq!(key_named("w"), Some(Key::KeyW));
/// assert_eq!(key_named("Space"), Some(Key::Space));
/// assert_eq!(key_named("nonsense"), None);
/// ```
pub fn key_named(name: &str) -> Option<Key> {
    let name = name.to_ascii_lowercase();
    let full = match name.as_str() {
        "up" | "down" | "left" | "right" => format!("arrow{name}"),
        "shift" | "alt" => format!("{name}left"),
        "ctrl" | "control" => "controlleft".into(),
        "esc" => "escape".into(),
        "return" => "enter".into(),
        n if n.len() == 1 && n.as_bytes()[0].is_ascii_lowercase() => format!("key{n}"),
        n if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() => format!("digit{n}"),
        _ => name,
    };
    KEYS.iter().find(|k| format!("{k:?}").eq_ignore_ascii_case(&full)).copied()
}

/// What [`key_named`] knows.
#[rustfmt::skip]
const KEYS: &[Key] = {
    use Key::*;
    &[
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX,
        KeyY, KeyZ, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Space,
        Enter, Escape, Tab, Backspace, Delete, Insert, Home, End, PageUp, PageDown, ShiftLeft, ShiftRight, ControlLeft, ControlRight, AltLeft, AltRight,
        SuperLeft, SuperRight, CapsLock, Minus, Equal, BracketLeft, BracketRight, Backslash, Semicolon, Quote, Backquote, Comma, Period, Slash,
        IntlBackslash, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7,
        Numpad8, Numpad9, NumpadAdd, NumpadSubtract, NumpadMultiply, NumpadDivide, NumpadDecimal, NumpadEnter,
    ]
};

/// Opens a window called `title`. Short for [`App::new`] and [`App::run`].
pub fn run<S: 'static>(
    title: &str,
    start: impl FnOnce(&mut Gfx) -> Result<S, String> + 'static,
    draw: impl FnMut(&mut S, &mut Context) + 'static,
) -> Result<(), String> {
    App::new(title).run(start, draw)
}

/// A window, before it opens.
#[derive(Clone, Debug)]
// Browsers decide about size and waiting themselves.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct App {
    title: String,
    size: (u32, u32),
    vsync: bool,
    lines: u32,
    validate: bool,
    sound: Mixer,
    #[cfg(target_arch = "wasm32")]
    canvas: Option<web_sys::HtmlCanvasElement>,
    #[cfg(target_arch = "wasm32")]
    ended: Option<Ended>,
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct Ended(std::rc::Rc<dyn Fn(Result<(), String>)>);

#[cfg(target_arch = "wasm32")]
impl std::fmt::Debug for Ended {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Ended")
    }
}

impl App {
    /// A window of 1280 by 720 that waits for the screen.
    pub fn new(title: &str) -> App {
        App {
            title: title.into(), size: (1280, 720), vsync: true, lines: crate::gfx::LINES, validate: false, sound: Mixer::new(),
            #[cfg(target_arch = "wasm32")]
            canvas: None,
            #[cfg(target_arch = "wasm32")]
            ended: None,
        }
    }

    /// Width and height of the window. In browsers, the page decides.
    pub fn size(self, width: u32, height: u32) -> App {
        App { size: (width, height), ..self }
    }

    /// Whether to wait for the screen, which avoids torn pictures. It is on unless you turn it off.
    pub fn vsync(self, on: bool) -> App {
        App { vsync: on, ..self }
    }

    /// How many rows of pixels the picture has, more or less. [`Gfx::set_lines`] says more, and changes it later.
    pub fn lines(self, lines: u32) -> App {
        App { lines, ..self }
    }

    /// Lets Vulkan's validation layer check every call, if it is installed. Slow, and off by default.
    pub fn validate(self, on: bool) -> App {
        App { validate: on, ..self }
    }

    /// Uses this mixer as [`Context::sound`], so that you can keep a copy of it for other places.
    pub fn sound(self, mixer: &Mixer) -> App {
        App { sound: mixer.clone(), ..self }
    }

    /// Draws on this canvas instead of a new one at the end of the page. The page has to give it a size in CSS.
    #[cfg(target_arch = "wasm32")]
    pub fn canvas(self, canvas: web_sys::HtmlCanvasElement) -> App {
        App { canvas: Some(canvas), ..self }
    }

    /// Calls this once it stops, or if it cannot start. Otherwise mistakes go to the console, and to the element
    /// with the id `message` if the page has one.
    #[cfg(target_arch = "wasm32")]
    pub fn ended(self, ended: impl Fn(Result<(), String>) + 'static) -> App {
        App { ended: Some(Ended(std::rc::Rc::new(ended))), ..self }
    }

    /// Opens the window and stays until it is closed.
    ///
    /// `start` runs once, to load textures and a level. What it returns is yours: it comes back in every call of
    /// `draw`, which fills [`Context::frame`]. That frame is empty each time and knows the time already.
    ///
    /// In browsers this returns at once, and the frames come later.
    pub fn run<S: 'static>(
        self,
        start: impl FnOnce(&mut Gfx) -> Result<S, String> + 'static,
        draw: impl FnMut(&mut S, &mut Context) + 'static,
    ) -> Result<(), String> {
        let el = EventLoop::with_user_event().build().map_err(|e| e.to_string())?;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut shell = Shell {
            gfx: None, window: None, app: self, proxy: el.create_proxy(), start: Some(start), state: None, draw, frame: Frame::default(),
            input: Input::default(), begun: Instant::now(), last: Instant::now(), error: None,
        };
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::EventLoopExtWebSys;
            std::panic::set_hook(Box::new(|p| tell(&format!("Something went wrong: {p}"))));
            // Each frame asks for the next one. `Poll` would ask thousands of times in between.
            el.set_control_flow(ControlFlow::Wait);
            el.spawn_app(shell);
            Ok(())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            el.set_control_flow(ControlFlow::Poll);
            let ran = el.run_app(&mut shell);
            // Someone may have kept a copy of the mixer.
            shell.app.sound.stop_all(0.0);
            ran.map_err(|e| e.to_string())?;
            shell.error.map_or(Ok(()), Err)
        }
    }
}

/// What you get for every frame.
pub struct Context<'a> {
    /// The renderer, for loading more while the program runs.
    pub gfx: &'a mut Gfx,
    /// What to draw. It is empty at the start of each frame.
    pub frame: &'a mut Frame,
    /// Keys and mouse.
    pub input: &'a Input,
    /// Plays sounds and music. The speakers open with the first one.
    pub sound: &'a Mixer,
    /// Seconds since the first frame.
    pub time: f32,
    /// Seconds since the last frame, at most 0.1. Multiply speeds by it.
    pub seconds: f32,
    quit: &'a mut bool,
}

impl Context<'_> {
    /// Width and height of the interface, in its pixels: [`Gfx::ui_size`].
    pub fn size(&self) -> (f32, f32) {
        self.gfx.ui_size()
    }

    /// Draws this frame from `camera`, and hears from there, too.
    pub fn look(&mut self, camera: &Camera) {
        self.sound.listen(camera);
        self.frame.look(camera, self.gfx.small_size());
    }

    /// For text and boxes in front of everything.
    pub fn ui(&mut self) -> Ui<'_> {
        self.frame.overlay(self.gfx.ui_size())
    }

    /// Closes the window after this frame. In browsers it only stops if the page brought its own canvas.
    pub fn quit(&mut self) {
        *self.quit = true;
    }
}

/// Keys and mouse. The first finger on a touch screen counts as the mouse.
#[derive(Clone, Debug, Default)]
pub struct Input {
    down: HashSet<Key>,
    pressed: HashSet<Key>,
    mouse: Vec2,
    moved: Vec2,
    wheel: f32,
    held: [bool; 2],
    clicked: [bool; 2],
    finger: Option<u64>,
}

impl Input {
    /// Whether the key is down.
    pub fn down(&self, key: Key) -> bool {
        self.down.contains(&key)
    }

    /// Whether the key went down since the last frame.
    pub fn pressed(&self, key: Key) -> bool {
        self.pressed.contains(&key)
    }

    /// Where WASD and the arrow keys want to go: `x` to the right, `y` ahead. Never longer than 1.
    pub fn wasd(&self) -> Vec2 {
        let on = |a, b| (self.down(a) || self.down(b)) as u32 as f32;
        Vec2::new(
            on(Key::KeyD, Key::ArrowRight) - on(Key::KeyA, Key::ArrowLeft),
            on(Key::KeyW, Key::ArrowUp) - on(Key::KeyS, Key::ArrowDown),
        ).clamp_length_max(1.0)
    }

    /// Where the mouse is, in pixels of the small picture, as for [`Ui`].
    pub fn mouse(&self) -> Vec2 {
        self.mouse
    }

    /// How far the mouse went since the last frame, in the same pixels.
    pub fn mouse_moved(&self) -> Vec2 {
        self.moved
    }

    /// How far the wheel turned since the last frame, in lines. Away from you is above 0.
    pub fn wheel(&self) -> f32 {
        self.wheel
    }

    /// Whether the left button is down.
    pub fn mouse_down(&self) -> bool {
        self.held[0]
    }

    /// Whether the left button went down since the last frame.
    pub fn clicked(&self) -> bool {
        self.clicked[0]
    }

    /// Whether the right button is down.
    pub fn right_down(&self) -> bool {
        self.held[1]
    }

    /// Whether the right button went down since the last frame.
    pub fn right_clicked(&self) -> bool {
        self.clicked[1]
    }

    fn key(&mut self, key: Key, down: bool) {
        if !down {
            self.down.remove(&key);
        } else if self.down.insert(key) {
            self.pressed.insert(key);
        }
    }

    fn button(&mut self, i: usize, down: bool) {
        self.held[i] = down;
        self.clicked[i] |= down;
    }

    fn move_to(&mut self, at: Vec2) {
        self.moved += at - self.mouse;
        self.mouse = at;
    }

    /// Forgets what only holds for one frame.
    fn next(&mut self) {
        self.pressed.clear();
        (self.moved, self.wheel, self.clicked) = (Vec2::ZERO, 0.0, [false; 2]);
    }

    /// A key let go in another window would stay down for ever.
    fn let_go(&mut self) {
        self.down.clear();
        (self.held, self.finger) = ([false; 2], None);
    }
}

/// The renderer, once it is ready. Browsers take a while.
type Ready = Result<Gfx, String>;

struct Shell<S, F, D> {
    // Holds the Vulkan surface, so it has to be dropped before the window.
    gfx: Option<Gfx>,
    window: Option<Arc<Window>>,
    app: App,
    proxy: EventLoopProxy<Ready>,
    start: Option<F>,
    state: Option<S>,
    draw: D,
    frame: Frame,
    input: Input,
    begun: Instant,
    last: Instant,
    error: Option<String>,
}

impl<S, F: FnOnce(&mut Gfx) -> Result<S, String>, D: FnMut(&mut S, &mut Context)> Shell<S, F, D> {
    #[cfg(not(target_arch = "wasm32"))]
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let size = winit::dpi::LogicalSize::new(self.app.size.0, self.app.size.1);
        let look = Window::default_attributes().with_title(&self.app.title).with_inner_size(size);
        let window = Arc::new(el.create_window(look).map_err(|e| e.to_string())?);
        let size = window.inner_size();
        let gfx = Gfx::new(Some(&*window), (size.width, size.height), self.app.vsync, self.app.validate);
        self.window = Some(window);
        let _ = self.proxy.send_event(gfx);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        use winit::platform::web::{WindowAttributesExtWebSys, WindowExtWebSys};
        let look = Window::default_attributes().with_title(&self.app.title);
        let look = match &self.app.canvas {
            Some(own) => look.with_canvas(Some(own.clone())),
            None => look.with_append(true),
        };
        let window = el.create_window(look).map_err(|e| e.to_string())?;
        let canvas = window.canvas().ok_or("no canvas")?;
        window.focus_window();
        self.window = Some(Arc::new(window));
        let proxy = self.proxy.clone();
        wasm_bindgen_futures::spawn_local(async move {
            // The first `Resized` brings the real size.
            let _ = proxy.send_event(Gfx::for_canvas(canvas, (1, 1)).await);
        });
        Ok(())
    }

    fn begin(&mut self, ready: Ready) -> Result<(), String> {
        let mut gfx = ready?;
        #[cfg(target_arch = "wasm32")]
        gfx.set_stretched(true);
        if let Some(w) = &self.window {
            let size = w.inner_size();
            gfx.resize(size.width, size.height);
        }
        gfx.set_lines(self.app.lines)?;
        let start = self.start.take().ok_or("started twice")?;
        self.state = Some(start(&mut gfx)?);
        self.gfx = Some(gfx);
        (self.begun, self.last) = (Instant::now(), Instant::now());
        tell("");
        Ok(())
    }

    /// False if it is time to go.
    fn draw(&mut self) -> Result<bool, String> {
        let (Some(gfx), Some(state)) = (&mut self.gfx, &mut self.state) else { return Ok(true) };
        let (now, size) = (Instant::now(), gfx.small_size());
        let seconds = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.frame.clear();
        let mut quit = false;
        // Minimised otherwise. Drawing finds out when that is over.
        if size.0 >= 2.0 && size.1 >= 2.0 {
            let time = now.duration_since(self.begun).as_secs_f32();
            self.frame.globals.set_time(time);
            (self.draw)(state, &mut Context { gfx, frame: &mut self.frame, input: &self.input, sound: &self.app.sound, time, seconds, quit: &mut quit });
            self.input.next();
        }
        self.app.sound.update(seconds);
        gfx.draw(&mut self.frame, false)?;
        Ok(!quit)
    }

    fn fail(&mut self, el: &ActiveEventLoop, result: Result<(), String>) {
        if let Err(e) = result {
            self.gfx = None;
            #[cfg(target_arch = "wasm32")]
            match self.app.ended.take() {
                Some(ended) => ended.0(Err(e.clone())),
                None => tell(&e),
            }
            self.error = Some(e);
            el.exit();
        }
    }

    /// From pixels of the window to those of the interface.
    fn small(&self, x: f64, y: f64) -> Vec2 {
        let (Some(gfx), Some(w)) = (&self.gfx, &self.window) else { return Vec2::ZERO };
        #[allow(unused_mut)]
        let mut height = w.inner_size().height as f32;
        #[cfg(target_arch = "wasm32")]
        {
            // `inner_size` can be in other pixels, for one when a browser pretends to be a phone.
            use winit::platform::web::WindowExtWebSys;
            if let Some(c) = w.canvas() {
                height = c.client_height() as f32 * w.scale_factor() as f32;
            }
        }
        Vec2::new(x as f32, y as f32) * gfx.ui_size().1 / height.max(1.0)
    }
}

impl<S, F: FnOnce(&mut Gfx) -> Result<S, String>, D: FnMut(&mut S, &mut Context)> ApplicationHandler<Ready> for Shell<S, F, D> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let result = self.open(el);
            self.fail(el, result);
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ready: Ready) {
        let result = self.begin(ready);
        self.fail(el, result);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => if let Some(g) = &mut self.gfx {
                g.resize(s.width, s.height);
            },
            WindowEvent::KeyboardInput { event, .. } => if let PhysicalKey::Code(key) = event.physical_key {
                self.input.key(key, event.state == ElementState::Pressed);
            },
            WindowEvent::Focused(false) => self.input.let_go(),
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => self.input.button(0, down),
                    MouseButton::Right => self.input.button(1, down),
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let at = self.small(position.x, position.y);
                self.input.move_to(at);
            }
            WindowEvent::MouseWheel { delta, .. } => self.input.wheel += match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
            },
            WindowEvent::Touch(t) => {
                let at = self.small(t.location.x, t.location.y);
                match t.phase {
                    TouchPhase::Started if self.input.finger.is_none() => {
                        // The finger jumps here, which is no movement.
                        (self.input.finger, self.input.mouse) = (Some(t.id), at);
                        self.input.button(0, true);
                    }
                    TouchPhase::Moved if self.input.finger == Some(t.id) => self.input.move_to(at),
                    TouchPhase::Ended | TouchPhase::Cancelled if self.input.finger == Some(t.id) => {
                        self.input.finger = None;
                        self.input.button(0, false);
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => match self.draw() {
                Ok(true) => {}
                Ok(false) => {
                    #[cfg(target_arch = "wasm32")]
                    if self.app.canvas.is_none() {
                        return;
                    }
                    // Before the window, whose canvas it draws on.
                    self.gfx = None;
                    el.exit();
                    #[cfg(target_arch = "wasm32")]
                    if let Some(ended) = self.app.ended.take() {
                        ended.0(Ok(()));
                    }
                }
                Err(e) => self.fail(el, Err(e)),
            },
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let (Some(w), Some(_)) = (&self.window, &self.gfx) {
            w.request_redraw();
        }
    }
}

/// Shows a message in the browser's console, and on the page if it has an element with the id `message`.
#[cfg(target_arch = "wasm32")]
fn tell(message: &str) {
    if !message.is_empty() {
        web_sys::console::error_1(&message.into());
    }
    let page = web_sys::window().and_then(|w| w.document());
    if let Some(e) = page.and_then(|d| d.get_element_by_id("message")) {
        e.set_text_content(Some(message));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tell(_: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_pressed_once() {
        let mut i = Input::default();
        i.key(Key::KeyW, true);
        // Held keys repeat.
        i.key(Key::KeyW, true);
        assert!(i.pressed(Key::KeyW) && i.down(Key::KeyW));
        i.next();
        i.key(Key::KeyW, true);
        assert!(!i.pressed(Key::KeyW) && i.down(Key::KeyW));
        assert_eq!(i.wasd(), Vec2::Y);
        i.key(Key::ArrowRight, true);
        assert!((i.wasd().length() - 1.0).abs() < 1e-6);
        i.let_go();
        assert_eq!(i.wasd(), Vec2::ZERO);
    }

    #[test]
    fn keys_have_names() {
        for key in KEYS {
            assert_eq!(key_named(&format!("{key:?}")), Some(*key));
        }
        assert_eq!([key_named("UP"), key_named("7"), key_named("shift"), key_named("")], [Some(Key::ArrowUp), Some(Key::Digit7), Some(Key::ShiftLeft), None]);
    }

    #[test]
    fn quick_clicks_are_not_lost() {
        let mut i = Input::default();
        i.button(0, true);
        i.button(0, false);
        assert!(i.clicked() && !i.mouse_down());
        i.next();
        assert!(!i.clicked());
    }
}
