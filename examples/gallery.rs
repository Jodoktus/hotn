//! Eleven small scenes and a city that show what the renderer can do, saved as pictures. Needs no window.
//!
//!     cargo run --release --example gallery -- pictures  # the folder to save them in
mod scenes;
use hotn::gfx::Gfx;
use hotn::mesh::Ui;
use scenes::play::Game;
use scenes::{fight, liquid, Shot, SCENES};

const SIZE: (u32, u32) = (1920, 1080);

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = args.iter().find(|a| !a.starts_with("--")).ok_or("Name a folder to save the pictures in.")?;
    std::fs::create_dir_all(folder).map_err(|e| format!("{folder}: {e}"))?;
    let mut gfx = Gfx::new(None::<&winit::window::Window>, SIZE, false, args.iter().any(|a| a == "--validate"))?;
    gfx.set_textures(&scenes::textures())?;
    let size = gfx.small_size();
    for (name, eye, at, scene) in SCENES {
        let mut shot = Shot { size, time: 3.0, eye, ahead: (at - eye).normalize(), roll: 0.0, moving_only: false };
        if name == "fight" {
            // In the middle of a kick.
            shot.time = 37.05 * fight::BEAT;
            (shot.eye, shot.ahead, shot.roll) = fight::watch(shot.time);
        }
        if name == "liquid" {
            // When all of it runs over.
            for i in 0..240 {
                shot.time = 3.0 + i as f32 / 60.0;
                liquid::swim(shot.time, &mut []);
            }
        }
        let mut s = scene(&shot);
        let level = s.level();
        gfx.set_static(&level.0, &level.1)?;
        if name == "play" {
            let mut game = Game::new(name, eye, &level);
            game.run(&shot, 9.0);
            game.draw(&mut s);
        }
        s.frame.level.push((0, level.1.len() as u32));
        Ui { out: &mut s.frame.ui, w: size.0, h: size.1 }.label(8.0, size.1 - 16.0, 1.0, [0.9, 0.9, 0.9, 1.0], name);
        let rgba = gfx.draw(&mut s.frame, true)?.ok_or("no picture")?;
        let path = format!("{folder}/{name}.png");
        let file = std::fs::File::create(&path).map_err(|e| format!("{path}: {e}"))?;
        let mut png = png::Encoder::new(file, SIZE.0, SIZE.1);
        png.set_color(png::ColorType::Rgba);
        png.write_header().and_then(|mut w| w.write_image_data(&rgba)).map_err(|e| format!("{path}: {e}"))?;
        println!("{path}");
    }
    Ok(())
}
