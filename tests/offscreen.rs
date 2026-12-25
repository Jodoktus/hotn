//! Draws real frames without a window. Needs a Vulkan driver; a software one such as lavapipe
//! (`mesa-vulkan-drivers` on Debian and Ubuntu) is enough.
use hotn::font;
use hotn::gfx::{Frame, Gfx, LevelVertex, Vertex, EMISSIVE};
use hotn::mesh::Ui;

const SIZE: (u32, u32) = (960, 540);

fn gfx() -> Gfx {
    let mut g = Gfx::new(None::<&winit::window::Window>, SIZE, true, true).expect("a Vulkan driver");
    g.set_textures(&font::textures()).unwrap();
    g
}

fn at(px: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

/// A counter-clockwise triangle over the middle of the picture. With no camera set, positions are
/// clip space, whose Y points down.
const TRIANGLE: [[f32; 3]; 3] = [[-0.8, 0.8, 0.5], [0.8, 0.8, 0.5], [0.0, -0.8, 0.5]];

#[test]
fn interface_lands_on_the_right_pixels() {
    let mut g = gfx();
    assert_eq!(g.small_size(), (480.0, 270.0));
    let mut f = Frame::default();
    Ui { out: &mut f.ui, w: 480.0, h: 270.0 }.rect(200.0, 100.0, 40.0, 20.0, [0.0, 1.0, 0.0, 1.0]);
    let px = g.draw(&mut f, true).unwrap().unwrap();
    assert_eq!(px.len(), (SIZE.0 * SIZE.1 * 4) as usize);
    // The small picture is scaled by two.
    let [r, green, b] = at(&px, 440, 220);
    assert!(green > 200 && r < 20 && b < 20, "{r} {green} {b}");
    for (x, y) in [(390, 220), (490, 220), (440, 190), (440, 250)] {
        assert!(at(&px, x, y).iter().all(|c| *c < 20), "{x} {y}");
    }
}

#[test]
fn draws_dynamic_and_level_meshes() {
    let mut g = gfx();
    let red = [1.0, 0.0, 0.0];
    let level: Vec<LevelVertex> = TRIANGLE.iter()
        .map(|p| LevelVertex::new(*p, [0.1; 2], font::WHITE | EMISSIVE, red, red, 9.0, [0.0, 0.5], 0.0)).collect();
    g.set_static(&level, &[0, 1, 2]).unwrap();
    let mut f = Frame::default();
    f.level.push((0, 3));
    let shown = g.draw(&mut f, true).unwrap().unwrap();
    assert!(at(&shown, 480, 300)[0] > 150, "{:?}", at(&shown, 480, 300));

    // Past the end of its life the level triangle is gone.
    f.globals.virus[0] = 0.6;
    let gone = g.draw(&mut f, true).unwrap().unwrap();
    assert!(at(&gone, 480, 300)[0] < 20, "{:?}", at(&gone, 480, 300));

    f.clear();
    f.solid.extend(TRIANGLE.map(|pos| Vertex { pos, uv: [0.1; 2], tex: font::WHITE | EMISSIVE, color: [0.0, 0.0, 1.0, 1.0] }));
    let solid = g.draw(&mut f, true).unwrap().unwrap();
    assert!(at(&solid, 480, 300)[2] > 150, "{:?}", at(&solid, 480, 300));
}

#[test]
fn resizes() {
    let mut g = gfx();
    g.resize(640, 400);
    let px = g.draw(&mut Frame::default(), true).unwrap().unwrap();
    assert_eq!(px.len(), 640 * 400 * 4);
}
