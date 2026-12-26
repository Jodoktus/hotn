//! A turning cube over a polished floor, with a shadow, a lamp, two spotlights, bloom and some text.
//!
//!     cargo run --release --example cube                 # in a window, Escape closes it
//!     cargo run --release --example cube -- picture.png  # one picture, without a window
//!
//! It runs its own window. `hello.rs` leaves that to `hotn::app`, which is much shorter.
//!
//! `--validate` turns on Vulkan's validation layer.
use hotn::font;
use hotn::prelude::*;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// The first texture after those of hotn itself.
const TILES: u32 = font::COUNT as u32;
const FLOOR: f32 = -1.2;

fn textures() -> Vec<Vec<u8>> {
    vec![texture::checker([210; 3], [90; 3], 8)]
}

fn scene(f: &mut Frame, size: (f32, f32), gpu: &str, time: f32) {
    f.clear();
    f.look(&Camera::new(vec3(0.0, 1.6, 4.5), Vec3::ZERO), size);
    let sun = Light { ambient: Vec3::splat(0.12), dir: vec3(0.5, 0.8, 0.35).normalize(), color: vec3(0.4, 0.5, 0.7) };
    let g = &mut f.globals;
    g.set_time(time);
    g.set_fog(vec3(0.01, 0.015, 0.035), 10.0, 60.0);
    g.set_shading(0.9, 0.8, 40.0);
    g.set_bloom(0.9, 0.55);
    g.set_sun(sun.dir, Vec3::ZERO, 8.0, 0.75);
    g.set_mirror(vec3(0.0, FLOOR, 0.0), Vec3::Y, 0.7);

    let mut shapes = f.shapes(sun);
    shapes.block(vec3(0.0, FLOOR - 0.1, 0.0), vec3(9.0, 0.2, 9.0), TILES | MIRROR, Vec3::ONE);
    let turn = Mat4::from_rotation_y(time * 0.7) * Mat4::from_rotation_x(time * 0.4);
    shapes.cube(&turn, Vec3::ZERO, Vec3::splat(1.3), TILES, vec3(1.0, 0.45, 0.4));

    f.lamp(vec3((time * 1.3).cos() * 1.8, 0.9, (time * 1.3).sin() * 1.8), 4.0, vec3(2.0, 0.7, 0.2));
    // Two spotlights that sweep over the floor from behind.
    for (x, color) in [(-3.2, vec3(0.1, 0.5, 1.3)), (3.2, vec3(1.1, 0.2, 1.0))] {
        f.spotlight(vec3(x, 2.4, -2.6), vec3(-x * 0.35 + (time * 0.8 + x).sin(), FLOOR, 0.4), 0.3, color);
    }

    let mut ui = f.overlay(size);
    ui.center(12.0, 2.0, [1.0, 0.8, 0.4, 1.0], "hotn");
    ui.label(8.0, size.1 - 18.0, 1.0, [0.8, 0.8, 0.8, 1.0], gpu);
}

fn picture(path: &str, validate: bool) -> Result<(), String> {
    const SIZE: (u32, u32) = (1280, 720);
    let mut gfx = Gfx::new(None::<&Window>, SIZE, true, validate)?;
    gfx.load_textures(&textures())?;
    let mut frame = Frame::default();
    scene(&mut frame, gfx.small_size(), &gfx.gpu_name, 0.9);
    let rgba = gfx.draw(&mut frame, true)?.ok_or("no picture")?;
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut png = png::Encoder::new(file, SIZE.0, SIZE.1);
    png.set_color(png::ColorType::Rgba);
    png.write_header().and_then(|mut w| w.write_image_data(&rgba)).map_err(|e| e.to_string())
}

struct Shell {
    // Holds the Vulkan surface, so it has to be dropped before the window.
    gfx: Option<Gfx>,
    window: Option<Arc<Window>>,
    frame: Frame,
    start: Instant,
    validate: bool,
    error: Option<String>,
}

impl Shell {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let window = Arc::new(el.create_window(Window::default_attributes().with_title("hotn")).map_err(|e| e.to_string())?);
        let size = window.inner_size();
        let mut gfx = Gfx::new(Some(&*window), (size.width, size.height), true, self.validate)?;
        gfx.load_textures(&textures())?;
        (self.gfx, self.window) = (Some(gfx), Some(window));
        Ok(())
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(e) = self.open(el) {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(gfx) = &mut self.gfx else { return };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.physical_key == PhysicalKey::Code(KeyCode::Escape) => el.exit(),
            WindowEvent::Resized(s) => gfx.resize(s.width, s.height),
            WindowEvent::RedrawRequested => {
                let size = gfx.small_size();
                if size.1 > 0.0 {
                    scene(&mut self.frame, size, &gfx.gpu_name, self.start.elapsed().as_secs_f32());
                }
                if let Err(e) = gfx.draw(&mut self.frame, false) {
                    self.error = Some(e);
                    el.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let validate = args.iter().any(|a| a == "--validate");
    if let Some(path) = args.iter().find(|a| !a.starts_with("--")) {
        return picture(path, validate);
    }
    let el = EventLoop::new().map_err(|e| e.to_string())?;
    el.set_control_flow(ControlFlow::Poll);
    let mut shell = Shell { gfx: None, window: None, frame: Frame::default(), start: Instant::now(), validate, error: None };
    el.run_app(&mut shell).map_err(|e| e.to_string())?;
    shell.error.map_or(Ok(()), Err)
}
