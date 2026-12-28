//! Fly through the scenes of the gallery, in a window or in a browser.
//!
//!     cargo run --release --example fly     # in a window
//!     examples/web/build.sh                 # makes a page for browsers
//!
//! WASD to walk, Space to jump, Shift to go faster, drag to look around, click or tap to throw a ball. G
//! switches between walking and flying, where E and Q go up and down. 1 to 9, 0, Tab or the arrows at the
//! top change the scene. In some scenes the camera moves by itself until you take over, and C hands it back.
//! V, or a tap on the name of the scene, goes through the filters: letters, comic dots, a blueprint and more.
//! F hides or shows the frame rate. On a touch screen, drag on the left half to move.
mod scenes;
use glam::{Vec2, Vec3};
use hotn::filter::Filter;
use hotn::gfx::{Frame, Gfx};
use hotn::mesh::Ui;
use scenes::play::Game;
use scenes::{city, fight, liquid, walk, Shot, SCENES};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const KALEIDOSCOPE: &str = "
fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let middle = picture_size() * 0.5;
    let q = at - middle;
    // Eight slices, and every other one is the wrong way round.
    let slice = 6.2832 / 8.0;
    let turn = atan2(q.y, q.x) / slice + seconds() * 0.05;
    let angle = abs(fract(turn) - 0.5) * slice;
    let seen = picture_at(middle + length(q) * vec2<f32>(cos(angle), sin(angle)));
    return mix(seen, color, interface_at(at));
}";

/// The renderer, once it is ready. Browsers take a while.
type Ready = Result<Gfx, String>;

struct Finger {
    start: Vec2,
    now: Vec2,
    since: Instant,
    moves: bool,
}

/// Counts frames, and gives the numbers twice a second so that they can be read.
#[derive(Default)]
struct Rate {
    frames: u32,
    seconds: f32,
    slowest: f32,
    /// Seconds that this program itself was busy, without the graphics card.
    work: f32,
    /// Frames per second, the longest wait for one, and the usual work for one. Both in milliseconds.
    shown: Option<[f32; 3]>,
}

impl Rate {
    fn add(&mut self, seconds: f32) {
        // The window was hidden for a while, which says nothing about the speed.
        if seconds > 1.0 {
            *self = Rate::default();
            return;
        }
        self.frames += 1;
        self.seconds += seconds;
        self.slowest = self.slowest.max(seconds);
        if self.seconds >= 0.5 {
            let shown = Some([self.frames as f32 / self.seconds, self.slowest * 1000.0, self.work * 1000.0 / self.frames as f32]);
            *self = Rate { shown, ..Rate::default() };
        }
    }
}

struct Fly {
    // Holds the Vulkan surface, so it has to be dropped before the window.
    gfx: Option<Gfx>,
    window: Option<Arc<Window>>,
    proxy: EventLoopProxy<Ready>,
    scene: usize,
    /// Whether the scene's fixed parts are on the graphics card.
    loaded: bool,
    /// What can bump into something, once the scene is there.
    game: Option<Game>,
    eye: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    keys: HashSet<KeyCode>,
    mouse: Vec2,
    dragging: bool,
    /// How far the mouse went since the button went down. A click does not go far.
    dragged: f32,
    fingers: HashMap<u64, Finger>,
    /// Looks around by itself until someone takes over.
    idle: bool,
    start: Instant,
    /// When the flight through the city or the fight began.
    flight: Instant,
    last: Instant,
    rate: Rate,
    show_rate: bool,
    filter: Filter,
    /// Turns the picture into a kaleidoscope. The last filter that V gets to.
    own: Filter,
    error: Option<String>,
}

impl Fly {
    fn new(proxy: EventLoopProxy<Ready>, scene: usize) -> Fly {
        let mut f = Fly {
            gfx: None, window: None, proxy, scene: 0, loaded: false, game: None, eye: Vec3::ZERO, yaw: 0.0, pitch: 0.0, roll: 0.0,
            keys: HashSet::new(), mouse: Vec2::ZERO, dragging: false, dragged: 0.0, fingers: HashMap::new(), idle: true,
            start: Instant::now(), flight: Instant::now(), last: Instant::now(), rate: Rate::default(), show_rate: true,
            filter: Filter::None, own: Filter::None, error: None,
        };
        f.go_to(scene);
        f
    }

    fn go_to(&mut self, scene: usize) {
        self.scene = scene % SCENES.len();
        let (_, eye, at, _) = SCENES[self.scene];
        let d = (at - eye).normalize();
        (self.eye, self.yaw, self.pitch) = (eye, d.x.atan2(-d.z), d.y.asin());
        (self.loaded, self.idle, self.roll, self.flight) = (false, true, 0.0, Instant::now());
        self.game = None;
    }

    fn in_city(&self) -> bool {
        SCENES[self.scene].0 == "city"
    }

    /// Where the camera is in scenes that move it by themselves, which way it looks, and how far it leans.
    fn guide(&self, time: f32) -> Option<(Vec3, Vec3, f32)> {
        match SCENES[self.scene].0 {
            "city" => Some(city::flight(self.flight.elapsed().as_secs_f32())),
            "walk" => Some(walk::follow(time)).map(|(eye, ahead)| (eye, ahead, 0.0)),
            "fight" => Some(fight::watch(time)),
            _ => None,
        }
    }

    /// Width and height of the window, in the pixels that the mouse and fingers are measured in.
    fn extent(&self) -> Vec2 {
        let Some(w) = &self.window else { return Vec2::splat(720.0) };
        #[cfg(target_arch = "wasm32")]
        {
            // `inner_size` can be in other pixels than these, for one when a browser pretends to be a phone.
            use winit::platform::web::WindowExtWebSys;
            if let Some(c) = w.canvas() {
                return Vec2::new(c.client_width() as f32, c.client_height() as f32).max(Vec2::ONE) * w.scale_factor() as f32;
            }
        }
        let size = w.inner_size();
        Vec2::new(size.width as f32, size.height as f32).max(Vec2::ONE)
    }

    fn look(&mut self, by: Vec2) {
        // The same drag turns as far on every screen.
        let by = by / self.extent().y * 2.2;
        self.yaw -= by.x;
        self.pitch = (self.pitch + by.y).clamp(-1.5, 1.5);
        self.take_over();
    }

    fn take_over(&mut self) {
        if let (true, Some(game)) = (self.idle, &mut self.game) {
            self.idle = false;
            // The city begins high up in the air.
            game.enter(self.eye, SCENES[self.scene].0 == "city");
        }
    }

    fn throw(&mut self) {
        self.take_over();
        let ahead = self.ahead();
        if let Some(game) = &mut self.game {
            game.throw(ahead);
        }
    }

    fn next_filter(&mut self) {
        let all: Vec<Filter> = Filter::ALL.into_iter().chain([self.own, Filter::None]).collect();
        let now = all.iter().position(|f| *f == self.filter).unwrap_or(0);
        self.filter = all[(now + 1) % all.len()];
    }

    /// A click or tap. True if it hit one of the arrows at the top, or the name between them.
    fn press(&mut self, at: Vec2) -> bool {
        let size = self.extent();
        if at.y > size.y * 0.13 {
            return false;
        }
        let away = at.x - size.x / 2.0;
        // The arrows are 50 of the small picture's 270 or so rows from the middle.
        let unit = size.y / 270.0;
        if away.abs() < 25.0 * unit {
            self.next_filter();
            return true;
        }
        if !(25.0 * unit..80.0 * unit).contains(&away.abs()) {
            return false;
        }
        self.go_to(self.scene + if away > 0.0 { 1 } else { SCENES.len() - 1 });
        true
    }

    fn walk(&mut self, seconds: f32) {
        let on = |k: &[KeyCode]| k.iter().any(|k| self.keys.contains(k)) as u32 as f32;
        let mut go = Vec3::new(
            on(&[KeyCode::KeyD, KeyCode::ArrowRight]) - on(&[KeyCode::KeyA, KeyCode::ArrowLeft]),
            on(&[KeyCode::KeyE, KeyCode::Space]) - on(&[KeyCode::KeyQ]),
            on(&[KeyCode::KeyW, KeyCode::ArrowUp]) - on(&[KeyCode::KeyS, KeyCode::ArrowDown]),
        );
        let height = self.extent().y;
        for f in self.fingers.values().filter(|f| f.moves) {
            let push = ((f.now - f.start) / height * 7.0).clamp_length_max(1.0);
            go += Vec3::new(push.x, 0.0, -push.y);
        }
        let fast = on(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]) > 0.0;
        if go != Vec3::ZERO {
            self.take_over();
        }
        let (city, ahead, right) = (self.in_city(), self.ahead(), Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()));
        let Some(game) = &mut self.game else { return };
        if !self.idle {
            let speed = match (game.flying, fast) {
                (true, true) => 12.0,
                (_, true) => 7.0,
                _ => 4.0,
            } * if city && game.flying { 4.0 } else { 1.0 };
            // Whoever walks does not get slower by looking down.
            let ahead = if game.flying { ahead } else { Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos()) };
            let along = (right * go.x + ahead * go.z + if game.flying { Vec3::Y * go.y } else { Vec3::ZERO }).clamp_length_max(1.0) * speed;
            game.go(if game.flying { along } else { along.with_y(go.y) });
        }
        game.step(seconds);
        if self.idle {
            return;
        }
        // Not lost in the fog, and not below the ground.
        let far = if city { Vec3::new(370.0, 220.0, 370.0) } else { Vec3::new(50.0, 25.0, 60.0) };
        let b = &mut game.world.bodies[0];
        b.pos = b.pos.clamp(-far, far);
        if b.foot().y < -8.0 {
            game.enter(SCENES[self.scene].1, game.flying);
        }
        self.eye = game.eye();
    }

    fn ahead(&self) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        Vec3::new(s * self.pitch.cos(), self.pitch.sin(), -c * self.pitch.cos())
    }

    fn draw(&mut self) -> Result<(), String> {
        let now = Instant::now();
        let seconds = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.rate.add(seconds);
        let seconds = seconds.min(0.1);
        self.walk(seconds);
        // A fight starts with the first round.
        let fight = SCENES[self.scene].0 == "fight";
        let time = if fight { self.flight } else { self.start }.elapsed().as_secs_f32();
        let guide = self.guide(time);
        if let (true, Some((eye, d, roll))) = (self.idle, guide) {
            (self.eye, self.yaw, self.pitch, self.roll) = (eye, d.x.atan2(-d.z), d.y.asin(), roll);
        } else {
            // Whoever takes over in a curve gets a level camera soon.
            self.roll *= (-4.0 * seconds).exp();
            if self.idle {
                self.yaw += (time * 0.4).cos() * 0.05 * seconds;
            }
        }
        let ahead = self.ahead();
        let Some(gfx) = &mut self.gfx else { return Ok(()) };
        let (w, h) = gfx.small_size();
        if w < 2.0 || h < 2.0 {
            // Minimised. Drawing finds out when that is over.
            return gfx.draw(&mut Frame::default(), false).map(|_| ());
        }
        let (name, start, _, scene) = SCENES[self.scene];
        if let ("liquid", Some(game)) = (name, &mut self.game) {
            liquid::swim(time, &mut game.world.bodies);
        }
        let mut s = scene(&Shot { size: (w, h), time, eye: self.eye, ahead, roll: self.roll, moving_only: self.loaded });
        if !self.loaded {
            let level = s.level();
            gfx.set_static(&level.0, &level.1)?;
            self.loaded = true;
            self.game = Some(Game::new(name, start, &level));
        }
        if let Some(game) = &mut self.game {
            game.draw(&mut s);
        }
        s.frame.level.push((0, u32::MAX));
        let mut ui = Ui { out: &mut s.frame.ui, w, h };
        ui.center(10.0, 1.0, [1.0, 0.85, 0.5, 1.0], name);
        ui.label(w / 2.0 - 50.0, 10.0, 1.0, [1.0; 4], "<");
        ui.label(w / 2.0 + 45.0, 10.0, 1.0, [1.0; 4], ">");
        if self.filter != Filter::None {
            let name = if self.filter == self.own { "kaleidoscope" } else { self.filter.name() };
            ui.center(22.0, 1.0, [0.6, 0.9, 1.0, 1.0], name);
        }
        if let (true, Some([fps, slowest, work])) = (self.show_rate, self.rate.shown) {
            // Below the name where there is no room beside it.
            let y = if w > 300.0 { 10.0 } else { 26.0 };
            // In browsers this is WebGPU or WebGL, a comma, and what the browser says about the card.
            let web = cfg!(target_arch = "wasm32");
            let (gpu, card) = gfx.gpu_name.split_once(',').filter(|_| web).unwrap_or((&gfx.gpu_name, ""));
            let card = if card.is_empty() { page_card() } else { card.trim().to_string() };
            let software = ["swiftshader", "llvmpipe", "softpipe", "software", "basic render"];
            let slow = software.iter().any(|s| format!("{gpu} {card}").to_lowercase().contains(s));
            // Chrome puts the name second: "ANGLE (maker, name, driver)".
            let card = card.strip_prefix("ANGLE (").and_then(|c| c.split(", ").nth(1)).unwrap_or(&card);
            let room = if w > 300.0 { w / 2.0 - 70.0 } else { w - 20.0 };
            let short = |s: &str| s.chars().take((room / 6.0) as usize).collect::<String>();
            // In a window, this would include the wait for the card and the screen.
            let own = if web { format!("own work {work:.1} ms") } else { String::new() };
            let mut lines = vec![format!("{fps:.0} fps"), format!("slowest {slowest:.1} ms"), own, short(gpu), short(card)];
            if slow {
                lines.push("no graphics card".into());
            }
            lines.retain(|l| !l.is_empty());
            let wide = lines.iter().map(|l| Ui::text_width(l, 1.0)).fold(0.0, f32::max);
            ui.rect(4.0, y - 4.0, wide + 8.0, lines.len() as f32 * 11.0 + 4.0, [0.0, 0.0, 0.0, 0.6]);
            for (i, line) in lines.iter().enumerate() {
                let color = match i {
                    0 => [0.5, 1.0, 0.6, 1.0],
                    _ if slow && i + 1 == lines.len() => [1.0, 0.5, 0.4, 1.0],
                    _ => [0.8, 0.8, 0.8, 1.0],
                };
                ui.label(8.0, y + i as f32 * 11.0, 1.0, color, line);
            }
        }
        if self.idle && w > 350.0 && (guide.is_none() || self.flight.elapsed().as_secs_f32() < 6.0) {
            let low = if fight { h - 48.0 } else { h };
            ui.center(low - 30.0, 1.0, [0.8, 0.8, 0.8, 1.0], "wasd to move, drag to look, click to throw a ball");
            ui.center(low - 18.0, 1.0, [0.8, 0.8, 0.8, 1.0], "space to jump, g to fly, v for filters, 0-9 for the scene");
        }
        s.frame.globals.set_filter(self.filter, 1.0);
        gfx.draw(&mut s.frame, false)?;
        self.rate.work += now.elapsed().as_secs_f32();
        Ok(())
    }

    fn begin(&mut self, ready: Ready) -> Result<(), String> {
        let mut gfx = ready?;
        gfx.set_textures(&scenes::textures())?;
        self.own = gfx.add_filter(KALEIDOSCOPE)?;
        println!("{}", gfx.gpu_name);
        #[cfg(target_arch = "wasm32")]
        gfx.set_stretched(true);
        self.gfx = Some(gfx);
        (self.start, self.flight, self.last) = (Instant::now(), Instant::now(), Instant::now());
        tell("");
        Ok(())
    }

    fn fail(&mut self, el: &ActiveEventLoop, result: Result<(), String>) {
        if let Err(e) = result {
            tell(&e);
            self.gfx = None;
            self.error = Some(e);
            el.exit();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let look = Window::default_attributes().with_title("hotn").with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        let window = Arc::new(el.create_window(look).map_err(|e| e.to_string())?);
        let size = window.inner_size();
        let validate = std::env::args().any(|a| a == "--validate");
        let gfx = Gfx::new(Some(&*window), (size.width, size.height), true, validate);
        self.window = Some(window);
        let _ = self.proxy.send_event(gfx);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        use winit::platform::web::{WindowAttributesExtWebSys, WindowExtWebSys};
        let window = el.create_window(Window::default_attributes().with_append(true)).map_err(|e| e.to_string())?;
        let canvas = window.canvas().ok_or("no canvas")?;
        window.focus_window();
        self.window = Some(Arc::new(window));
        let proxy = self.proxy.clone();
        wasm_bindgen_futures::spawn_local(async move {
            // The first `Resized` brings the real size.
            let gfx = Gfx::for_canvas(canvas, (1, 1)).await;
            let _ = proxy.send_event(gfx);
        });
        Ok(())
    }
}

impl ApplicationHandler<Ready> for Fly {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let result = self.open(el);
            self.fail(el, result);
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ready: Ready) {
        let result = self.begin(ready);
        self.fail(el, result);
        if let (Some(g), Some(w)) = (&mut self.gfx, &self.window) {
            let size = w.inner_size();
            g.resize(size.width, size.height);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(g) = &mut self.gfx {
                    g.resize(s.width, s.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else { return };
                if event.state == ElementState::Released {
                    self.keys.remove(&key);
                    return;
                }
                if !self.keys.insert(key) {
                    return;
                }
                const DIGITS: [KeyCode; 10] = [
                    KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7,
                    KeyCode::Digit8, KeyCode::Digit9, KeyCode::Digit0,
                ];
                match key {
                    KeyCode::Escape if cfg!(not(target_arch = "wasm32")) => el.exit(),
                    KeyCode::Tab => self.go_to(self.scene + 1),
                    KeyCode::KeyC if self.guide(0.0).is_some() => self.go_to(self.scene),
                    KeyCode::KeyG => {
                        self.take_over();
                        let eye = self.eye;
                        if let Some(game) = &mut self.game {
                            game.enter(eye, !game.flying);
                        }
                    }
                    KeyCode::KeyV => self.next_filter(),
                    KeyCode::KeyF => self.show_rate = !self.show_rate,
                    _ => if let Some(i) = DIGITS.iter().position(|d| *d == key) {
                        self.go_to(i);
                    }
                }
            }
            // A key let go in another window would stay down for ever.
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.dragging = false;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if state == ElementState::Pressed {
                    (self.dragging, self.dragged) = (!self.press(self.mouse), 0.0);
                } else if std::mem::take(&mut self.dragging) && self.dragged < self.extent().y * 0.01 {
                    self.throw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let now = Vec2::new(position.x as f32, position.y as f32);
                if self.dragging {
                    self.dragged += now.distance(self.mouse);
                    self.look(now - self.mouse);
                }
                self.mouse = now;
            }
            WindowEvent::Touch(t) => {
                let now = Vec2::new(t.location.x as f32, t.location.y as f32);
                match t.phase {
                    TouchPhase::Started => if !self.press(now) {
                        let moves = now.x < self.extent().x / 2.0;
                        self.fingers.insert(t.id, Finger { start: now, now, since: Instant::now(), moves });
                    },
                    TouchPhase::Moved => if let Some(f) = self.fingers.get_mut(&t.id) {
                        let by = now - f.now;
                        f.now = now;
                        if !f.moves {
                            self.look(by);
                        }
                    },
                    TouchPhase::Ended => if let Some(f) = self.fingers.remove(&t.id) {
                        if f.since.elapsed().as_secs_f32() < 0.3 && f.start.distance(now) < self.extent().y * 0.02 {
                            self.throw();
                        }
                    },
                    TouchPhase::Cancelled => { self.fingers.remove(&t.id); }
                }
            }
            WindowEvent::RedrawRequested => {
                let result = self.draw();
                self.fail(el, result);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let (Some(w), Some(_)) = (&self.window, &self.gfx) {
            w.request_redraw();
        }
    }
}

/// What the page found out about the card. Only WebGPU needs it, because wgpu does not tell.
#[cfg(target_arch = "wasm32")]
fn page_card() -> String {
    let page = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element());
    page.and_then(|e| e.get_attribute("data-card")).unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn page_card() -> String {
    String::new()
}

/// Shows a message on the page, or takes it away.
#[cfg(target_arch = "wasm32")]
fn tell(message: &str) {
    let page = web_sys::window().and_then(|w| w.document());
    if let Some(e) = page.and_then(|d| d.get_element_by_id("message")) {
        e.set_text_content(Some(message));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tell(_: &str) {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), String> {
    // A name on the command line picks the first scene.
    let first = SCENES.iter().position(|s| std::env::args().any(|a| a == s.0)).unwrap_or(0);
    let el = EventLoop::with_user_event().build().map_err(|e| e.to_string())?;
    el.set_control_flow(ControlFlow::Poll);
    let mut fly = Fly::new(el.create_proxy(), first);
    el.run_app(&mut fly).map_err(|e| e.to_string())?;
    fly.error.map_or(Ok(()), Err)
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use winit::platform::web::EventLoopExtWebSys;
    std::panic::set_hook(Box::new(|p| tell(&format!("Something went wrong: {p}"))));
    // `page.html#snow` starts with that scene.
    let hash = web_sys::window().and_then(|w| w.location().hash().ok()).unwrap_or_default();
    let first = SCENES.iter().position(|s| hash.strip_prefix('#') == Some(s.0)).unwrap_or(0);
    match EventLoop::with_user_event().build() {
        Ok(el) => {
            // Each frame asks for the next one. `Poll` would ask thousands of times in between, and Firefox
            // then hardly gets to show any.
            el.set_control_flow(ControlFlow::Wait);
            let fly = Fly::new(el.create_proxy(), first);
            el.spawn_app(fly);
        }
        Err(e) => tell(&e.to_string()),
    }
}
