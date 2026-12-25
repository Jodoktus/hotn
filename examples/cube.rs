//! A turning cube over a polished floor, with a shadow, a lamp, two spotlights, bloom and some text.
//!
//!     cargo run --release --example cube                 # in a window, Escape closes it
//!     cargo run --release --example cube -- picture.png  # one picture, without a window
//!
//! `--validate` turns on Vulkan's validation layer.
use glam::{Mat4, Vec3, Vec4};
use hotn::font::{self, WHITE};
use hotn::gfx::{Frame, Gfx, EMISSIVE, MIRROR, SOFT, TEX_SIZE};
use hotn::mesh::{cone, sprite, Builder, Light, Ui};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const TILES: u32 = font::COUNT as u32;
const HALO: u32 = TILES + 1;
const FLOOR: f32 = -1.2;

fn textures() -> Vec<Vec<u8>> {
    let paint = |f: &dyn Fn(usize, usize) -> [u8; 4]| -> Vec<u8> {
        (0..TEX_SIZE * TEX_SIZE).flat_map(|i| f(i % TEX_SIZE, i / TEX_SIZE)).collect()
    };
    let mut all = font::textures();
    all.push(paint(&|x, y| {
        let v = if (x / 16 + y / 16) % 2 == 0 { 210 } else { 90 };
        [v, v, v, 255]
    }));
    all.push(paint(&|x, y| {
        let mid = TEX_SIZE as f32 / 2.0;
        let v = (1.0 - ((x as f32 - mid).powi(2) + (y as f32 - mid).powi(2)).sqrt() / mid).max(0.0);
        [255, 255, 255, (v * v * 255.0) as u8]
    }));
    all
}

fn scene(f: &mut Frame, size: (f32, f32), gpu: &str, time: f32) {
    f.clear();
    let eye = Vec3::new(0.0, 1.6, 4.5);
    // Vulkan's Y points down, so the projection has to be flipped.
    let flip = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
    let g = &mut f.globals;
    g.view_proj = flip * Mat4::perspective_rh(1.0, size.0 / size.1, 0.06, 500.0) * Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
    g.cam = [eye.x, eye.y, eye.z, time];
    g.fog = [0.01, 0.015, 0.035, 0.0];
    let lamp = Vec3::new((time * 1.3).cos() * 1.8, 0.9, (time * 1.3).sin() * 1.8);
    g.add_light(lamp, 4.0, Vec3::new(2.0, 0.7, 0.2));
    // Two spotlights that sweep over the floor from behind.
    let spots = [(-3.2, Vec3::new(0.2, 0.9, 2.2)), (3.2, Vec3::new(1.8, 0.3, 1.6))].map(|(x, color)| {
        let from = Vec3::new(x, 2.4, -2.6);
        (from, Vec3::new(-x * 0.35 + (time * 0.8 + x).sin(), FLOOR, 0.4) - from, color)
    });
    for (from, dir, color) in spots {
        g.add_spot(from, dir, 9.0, 0.3, color * 1.5);
    }
    g.set_shading(0.9, 0.8, 40.0);
    g.set_bloom(0.9, 0.55);

    let sun = Vec3::new(0.5, 0.8, 0.35);
    g.set_sun(sun, Vec3::ZERO, 8.0, 0.75);
    g.set_mirror(Vec3::new(0.0, FLOOR, 0.0), Vec3::Y, 0.7);

    let light = Light { ambient: Vec3::splat(0.12), dir: sun.normalize(), color: Vec3::new(0.4, 0.5, 0.7) };
    let mut b = Builder { out: &mut f.solid, flags: MIRROR, light, density: 0.5 };
    b.cube(&Mat4::IDENTITY, Vec3::new(0.0, FLOOR - 0.1, 0.0), Vec3::new(9.0, 0.2, 9.0), TILES, Vec3::ONE);
    b.flags = 0;
    let turn = Mat4::from_rotation_y(time * 0.7) * Mat4::from_rotation_x(time * 0.4);
    b.cube(&turn, Vec3::ZERO, Vec3::splat(1.3), TILES, Vec3::new(1.0, 0.45, 0.4));

    let forward = -eye.normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward);
    for (from, dir, color) in spots {
        cone(&mut f.add, eye, from, dir, 5.5, 0.3, WHITE | SOFT | EMISSIVE, (color * 0.35).extend(1.0));
        sprite(&mut f.add, right, up, from, 0.4, 0.0, HALO | SOFT | EMISSIVE, color.extend(1.0));
    }
    sprite(&mut f.add, right, up, lamp, 0.5, 0.0, HALO | SOFT | EMISSIVE, Vec4::new(2.0, 0.8, 0.3, 1.0));
    sprite(&mut f.add, right, up, lamp, 0.05, 0.0, WHITE | SOFT | EMISSIVE, Vec4::ONE);

    let mut ui = Ui { out: &mut f.ui, w: size.0, h: size.1 };
    ui.center(12.0, 2.0, [1.0, 0.8, 0.4, 1.0], "hotn");
    ui.label(8.0, size.1 - 18.0, 1.0, [0.8, 0.8, 0.8, 1.0], gpu);
}

fn picture(path: &str, validate: bool) -> Result<(), String> {
    const SIZE: (u32, u32) = (1280, 720);
    let mut gfx = Gfx::new(None::<&Window>, SIZE, true, validate)?;
    gfx.set_textures(&textures())?;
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
        gfx.set_textures(&textures())?;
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
