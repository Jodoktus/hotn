//! Times a town of boxes without a window, with shadows, the mirror and lights on and off.
//!
//!     cargo run --release --example bench               # milliseconds per frame
//!     cargo run --release --example bench -- pictures   # also saves what it drew in that folder
use glam::{Mat4, Vec3, Vec4};
use hotn::font::{self, WHITE};
use hotn::gfx::{Frame, Gfx, LevelVertex, EMISSIVE, MIRROR, SOFT};
use hotn::mesh::{sprite, Builder, Light, Ui};
use std::time::Instant;

const SIZE: (u32, u32) = (1920, 1080);
const FRAMES: u32 = 40;
const SUN: Vec3 = Vec3::new(0.5, 0.8, 0.35);

fn light() -> Light {
    Light { ambient: Vec3::splat(0.15), dir: SUN.normalize(), color: Vec3::new(0.5, 0.5, 0.45) }
}

/// Streets of 40 by 40 houses on a wet floor, as one level mesh.
fn town() -> (Vec<LevelVertex>, Vec<u32>) {
    let mut out = vec![];
    let mut b = Builder { out: &mut out, flags: MIRROR, light: light(), density: 0.5 };
    for x in -20..20 {
        for z in -20..20 {
            let at = Vec3::new(x as f32 * 6.0 + 3.0, 0.0, z as f32 * 6.0 + 3.0);
            b.flags = MIRROR;
            b.cube(&Mat4::IDENTITY, at - Vec3::Y * 0.1, Vec3::new(6.0, 0.2, 6.0), font::COUNT as u32, Vec3::ONE);
            b.flags = 0;
            let high = 2.0 + ((x * 7 + z * 13) as f32).sin().abs() * 6.0;
            for floor in 0..high as i32 {
                let size = Vec3::new(3.0 - floor as f32 * 0.1, 1.0, 3.0);
                b.cube(&Mat4::IDENTITY, at + Vec3::Y * (floor as f32 + 0.5), size, font::COUNT as u32, Vec3::new(0.9, 0.7, 0.6));
            }
        }
    }
    let level = out.iter().map(|v| {
        let c = [v.color[0], v.color[1], v.color[2]];
        LevelVertex::new(v.pos, v.uv, v.tex, c, c, 9.0, [0.0, 9.0], 0.0)
    }).collect::<Vec<_>>();
    let indices = (0..level.len() as u32).collect();
    (level, indices)
}

fn scene(f: &mut Frame, size: (f32, f32), indices: u32, t: f32, sun: bool, mirror: bool, lights: usize, fancy: bool) {
    f.clear();
    let eye = Vec3::new(t * 2.0, 2.2, 0.3);
    let dir = Vec3::new((t * 0.5).cos(), -0.12, (t * 0.5).sin()).normalize();
    let g = &mut f.globals;
    g.view_proj = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
        * Mat4::perspective_rh(1.1, size.0 / size.1, 0.06, 500.0) * Mat4::look_to_rh(eye, dir, Vec3::Y);
    g.cam = [eye.x, eye.y, eye.z, t];
    g.fog = [0.05, 0.06, 0.1, 0.0];
    if sun {
        g.set_sun(SUN, eye, 30.0, 0.7);
    }
    if mirror {
        g.set_mirror(Vec3::ZERO, Vec3::Y, 0.6);
    }
    g.virus[3] = lights as f32;
    for i in 0..lights {
        let a = i as f32 * 2.4;
        g.light_pos[i] = [eye.x + a.cos() * i as f32, 1.5, a.sin() * i as f32, 5.0];
        g.light_col[i] = [1.5, 0.7, 0.3, 0.0];
    }
    if fancy {
        g.set_shading(1.0, 0.5, 40.0);
        g.set_bloom(0.8, 0.6);
        for i in 0..lights {
            g.light_dir[i] = [0.0, -1.0, 0.0, 0.7];
        }
    }
    f.level.push((0, indices));
    let mut b = Builder { out: &mut f.solid, flags: 0, light: light(), density: 0.5 };
    let (right, up) = (dir.cross(Vec3::Y).normalize(), Vec3::Y);
    for i in 0..300 {
        let at = eye + dir * (3.0 + i as f32 * 0.15) + right * ((i * 37 % 40) as f32 * 0.2 - 4.0) - Vec3::Y;
        b.cube(&(Mat4::from_translation(at) * Mat4::from_rotation_y(t + i as f32)), Vec3::ZERO, Vec3::splat(0.4), font::COUNT as u32, Vec3::ONE);
    }
    for i in 0..40 {
        let at = eye + dir * (4.0 + i as f32 * 0.5) + up * ((i % 5) as f32 * 0.3 - 1.0);
        sprite(&mut f.add, right, up, at, 0.3, 0.0, WHITE | SOFT | EMISSIVE, Vec4::new(0.2, 0.1, 0.05, 1.0));
    }
    Ui { out: &mut f.ui, w: size.0, h: size.1 }.label(8.0, 8.0, 1.0, [1.0; 4], "bench");
}

fn main() -> Result<(), String> {
    let folder = std::env::args().nth(1);
    let mut gfx = Gfx::new(None::<&winit::window::Window>, SIZE, false, false)?;
    let mut layers = font::textures();
    layers.push((0..128 * 128).flat_map(|i| { let v = if (i % 128 / 16 + i / 2048) % 2 == 0 { 210 } else { 90 }; [v, v, v, 255] }).collect());
    gfx.set_textures(&layers)?;
    let (vertices, indices) = town();
    gfx.set_static(&vertices, &indices)?;
    println!("{}, {} level triangles", gfx.gpu_name, indices.len() / 3);
    let mut f = Frame::default();
    for (name, sun, mirror, lights, fancy) in
        [("plain", false, false, 0, false), ("lights", false, false, 24, false), ("spots", false, false, 24, true),
            ("sun", true, false, 0, false), ("mirror", false, true, 0, false), ("all", true, true, 24, true)]
    {
        let mut best = f32::MAX;
        for _ in 0..3 {
            let start = Instant::now();
            for i in 0..FRAMES {
                scene(&mut f, gfx.small_size(), indices.len() as u32, i as f32 / 10.0, sun, mirror, lights, fancy);
                gfx.draw(&mut f, false)?;
            }
            best = best.min(start.elapsed().as_secs_f32() * 1000.0 / FRAMES as f32);
        }
        println!("{name:8} {best:7.2} ms");
        if let Some(dir) = &folder {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            for i in 0..4 {
                scene(&mut f, gfx.small_size(), indices.len() as u32, i as f32 * 1.3, sun, mirror, lights, fancy);
                let px = gfx.draw(&mut f, true)?.ok_or("no picture")?;
                let file = std::fs::File::create(format!("{dir}/{name}{i}.png")).map_err(|e| e.to_string())?;
                let mut png = png::Encoder::new(file, SIZE.0, SIZE.1);
                png.set_color(png::ColorType::Rgba);
                png.write_header().and_then(|mut w| w.write_image_data(&px)).map_err(|e| e.to_string())?;
            }
        }
    }
    let start = Instant::now();
    for _ in 0..8 {
        gfx.draw(&mut f, true)?;
    }
    println!("capture  {:7.2} ms", start.elapsed().as_secs_f32() * 1000.0 / 8.0);
    Ok(())
}
