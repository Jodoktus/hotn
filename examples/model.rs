//! Shows an STL file. Drop another one onto the window to load it.
//!
//!     cargo run --release --example model -- thing.stl
//!     cargo run --release --example model -- thing.stl picture.png     # no window, only a picture
//!
//! Drag to turn, use the wheel to zoom, up and down for more or fewer triangles, S to save what you see as
//! `model.stl`, Escape to close.
use hotn::prelude::*;
use std::path::PathBuf;

/// Everything the program remembers from one frame to the next.
struct Show {
    /// As it was loaded, and as it is drawn.
    whole: Model,
    model: Model,
    message: String,
    turn: Vec2,
    far: f32,
    clay: u32,
}

/// A stand-in until there is a file.
fn vase() -> Result<Model, String> {
    let mut out = vec![];
    let profile: Vec<(f32, f32)> = (0..=60).map(|i| i as f32 / 60.0).map(|t| (t * 2.0, (0.45 + 0.25 * (t * 5.5).sin()) * (t * 40.0).min(1.0))).collect();
    // Turned shapes lie along Z.
    Builder::new(&mut out, Light::day()).turned(&Mat4::from_rotation_x(-1.5708), Vec2::ZERO, &profile, 96, WHITE, Vec3::ONE);
    let triangles: Vec<[Vec3; 3]> = out.chunks_exact(3).map(|t| [t[0].pos.into(), t[1].pos.into(), t[2].pos.into()]).collect();
    Model::from_triangles(&triangles)
}

fn load(path: Option<PathBuf>) -> Result<Model, String> {
    Ok(path.map_or_else(vase, Model::open)?.fit(2.0))
}

fn start(gfx: &mut Gfx, whole: Model) -> Result<Show, String> {
    let clay = gfx.load_textures(&[texture::plain([205, 120, 80]), texture::checker([150, 160, 175], [95, 105, 125], 4)])?;
    gfx.set_level(&Level::build(Light::day(), |b| b.block(vec3(0.0, -0.1, 0.0), vec3(12.0, 0.2, 12.0), clay + 1, Vec3::ONE)))?;
    Ok(Show { model: whole.clone(), whole, message: String::new(), turn: vec2(0.6, 0.35), far: 4.0, clay })
}

fn picture(show: &Show, frame: &mut Frame, size: (f32, f32)) {
    let middle = Vec3::Y * (show.model.size().y / 2.0);
    let (up, out) = show.turn.y.sin_cos();
    frame.look(&Camera::new(middle + vec3(show.turn.x.sin() * out, up, show.turn.x.cos() * out) * show.far, middle), size);
    frame.globals.set_fog(vec3(0.45, 0.62, 0.80), 8.0, 20.0);
    frame.globals.set_sun(Light::day().dir, Vec3::ZERO, 4.0, 0.6);
    frame.draw_level();
    frame.shapes(Light::day()).model(&Mat4::IDENTITY, &show.model, show.clay, Vec3::ONE);
    let text = format!("{} of {} triangles", show.model.triangles(), show.model.loaded());
    let mut ui = frame.overlay(size);
    ui.label(8.0, 8.0, 1.0, [1.0; 4], &text);
    ui.label(8.0, 20.0, 1.0, [1.0, 0.7, 0.3, 1.0], &show.message);
}

fn draw(show: &mut Show, cx: &mut Context) {
    if cx.input.pressed(Key::Escape) {
        cx.quit();
    }
    if let Some(path) = cx.input.dropped().first() {
        match load(Some(path.clone())) {
            Ok(whole) => (show.model, show.whole, show.message) = (whole.clone(), whole, String::new()),
            Err(e) => show.message = e,
        }
    }
    let count = show.model.triangles();
    if cx.input.pressed(Key::ArrowDown) {
        show.model = show.whole.clone().simplify(count * 2 / 3);
    }
    if cx.input.pressed(Key::ArrowUp) {
        show.model = show.whole.clone().simplify(count * 3 / 2 + 2);
    }
    if cx.input.pressed(Key::KeyS) {
        let saved = std::fs::write("model.stl", show.model.to_stl());
        show.message = saved.map_or_else(|e| e.to_string(), |_| "saved as model.stl".into());
    }
    if cx.input.mouse_down() {
        let by = cx.input.mouse_moved() * 0.01;
        show.turn = vec2(show.turn.x - by.x, (show.turn.y + by.y).clamp(0.0, 1.5));
    }
    show.far = (show.far * 0.9f32.powf(cx.input.wheel())).clamp(1.0, 12.0);
    let size = cx.size();
    picture(show, cx.frame, size);
    cx.ui().center(size.1 - 14.0, 1.0, [1.0; 4], "drop an stl file here. drag to turn, up and down for detail, s to save");
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let whole = load(args.next())?;
    let Some(path) = args.next() else {
        return hotn::app::run("Model", |gfx| start(gfx, whole), draw);
    };
    let (mut gfx, mut frame) = (Gfx::offscreen((1280, 720))?, Frame::default());
    let show = start(&mut gfx, whole)?;
    let size = gfx.small_size();
    picture(&show, &mut frame, size);
    let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut png = png::Encoder::new(file, 1280, 720);
    png.set_color(png::ColorType::Rgba);
    let pixels = gfx.picture(&mut frame)?;
    png.write_header().and_then(|mut w| w.write_image_data(&pixels)).map_err(|e| e.to_string())
}
