//! Draws real frames without a window. Needs a Vulkan driver; a software one such as lavapipe
//! (`mesa-vulkan-drivers` on Debian and Ubuntu) is enough.
use glam::{Mat4, Vec3};
use hotn::font;
use hotn::gfx::{Frame, Gfx, LevelVertex, Vertex, EMISSIVE, MIRROR};
use hotn::mesh::{Builder, Light, Ui};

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

const EYE: Vec3 = Vec3::new(0.0, 3.0, 6.0);

/// Looks at a grey floor at height zero from a slant.
fn floor(flags: u32) -> Frame {
    let mut f = Frame::default();
    let flip = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
    f.globals.view_proj = flip * Mat4::perspective_rh(1.0, 480.0 / 270.0, 0.06, 100.0) * Mat4::look_at_rh(EYE, Vec3::ZERO, Vec3::Y);
    f.globals.cam = [EYE.x, EYE.y, EYE.z, 0.0];
    f.solid.extend(square(Vec3::ZERO, Vec3::X * 5.0, Vec3::NEG_Z * 5.0, flags, [0.2, 0.2, 0.2, 1.0]));
    f
}

/// Two triangles, counter-clockwise from the side that `right` x `up` points to.
fn square(at: Vec3, right: Vec3, up: Vec3, flags: u32, color: [f32; 4]) -> Vec<Vertex> {
    let q = [at - right - up, at + right - up, at + right + up, at - right + up];
    [0, 1, 2, 0, 2, 3].map(|k| Vertex { pos: q[k].into(), uv: [0.1; 2], tex: font::WHITE | flags, color }).to_vec()
}

/// The colour where a point of the world is in the picture.
fn seen(px: &[u8], f: &Frame, p: Vec3) -> [u8; 3] {
    let c = f.globals.view_proj.project_point3(p);
    at(px, ((c.x * 0.5 + 0.5) * SIZE.0 as f32) as u32, ((c.y * 0.5 + 0.5) * SIZE.1 as f32) as u32)
}

#[test]
fn the_sun_casts_shadows() {
    let mut g = gfx();
    // A plate two metres up, and the sun at 45 degrees: the shadow lies two metres to the left.
    let plate = |f: &mut Frame| f.solid.extend(square(Vec3::Y * 2.0, Vec3::X * 0.5, Vec3::NEG_Z * 0.5, 0, [0.2, 0.2, 0.2, 1.0]));
    let mut f = floor(0);
    plate(&mut f);
    let plain = g.draw(&mut f, true).unwrap().unwrap();
    f.globals.set_sun(Vec3::new(1.0, 1.0, 0.0), Vec3::ZERO, 8.0, 1.0);
    let px = g.draw(&mut f, true).unwrap().unwrap();
    let (shade, lit) = (Vec3::new(-2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
    assert!(seen(&plain, &f, shade)[0] > 80, "{:?}", seen(&plain, &f, shade));
    assert!(seen(&px, &f, shade)[0] < 15, "{:?}", seen(&px, &f, shade));
    // Nothing else changes: not the floor around it, and not the plate that casts it.
    assert_eq!(seen(&px, &f, lit), seen(&plain, &f, lit));
    assert_eq!(seen(&px, &f, Vec3::Y * 2.0), seen(&plain, &f, Vec3::Y * 2.0));
}

#[test]
fn level_parts_out_of_view_cast_shadows_while_they_exist() {
    let mut g = gfx();
    let grey = [0.2; 3];
    let level: Vec<LevelVertex> = square(Vec3::Y * 2.0, Vec3::X * 0.5, Vec3::NEG_Z * 0.5, 0, [0.0; 4]).iter()
        .map(|v| LevelVertex::new(v.pos, v.uv, v.tex, grey, grey, 9.0, [0.0, 0.5], 0.0)).collect();
    g.set_static(&level, &[0, 1, 2, 3, 4, 5]).unwrap();
    let mut f = floor(0);
    f.globals.set_sun(Vec3::new(1.0, 1.0, 0.0), Vec3::ZERO, 8.0, 1.0);
    f.level_unseen.push((0, 6));
    let shade = Vec3::new(-2.0, 0.0, 0.0);
    let px = g.draw(&mut f, true).unwrap().unwrap();
    assert!(seen(&px, &f, shade)[0] < 15, "{:?}", seen(&px, &f, shade));
    f.globals.virus[0] = 0.6;
    let px = g.draw(&mut f, true).unwrap().unwrap();
    assert!(seen(&px, &f, shade)[0] > 80, "{:?}", seen(&px, &f, shade));
}

#[test]
fn the_mirror_shows_what_stands_on_it() {
    let mut g = gfx();
    let red = [1.0, 0.0, 0.0, 1.0];
    let look = |g: &mut Gfx, flags: u32, height: f32| {
        let mut f = floor(flags);
        f.solid.extend(square(Vec3::new(0.0, 1.0, -2.0), Vec3::X * 0.8, Vec3::Y * 0.8, EMISSIVE, red));
        f.globals.set_mirror(Vec3::Y * height, Vec3::Y, 1.0);
        let px = g.draw(&mut f, true).unwrap().unwrap();
        // The reflection is where the square would be under the floor.
        (seen(&px, &f, Vec3::new(0.0, -1.0, -2.0)), seen(&px, &f, Vec3::new(2.5, -1.0, -2.0)))
    };
    let (image, beside) = look(&mut g, MIRROR, 0.0);
    assert!(image[0] > 150 && image[1] < 100, "{image:?}");
    assert!(beside[0].abs_diff(beside[1]) < 15, "{beside:?}");
    // Not without the flag, and not away from the plane.
    for (image, _) in [look(&mut g, 0, 0.0), look(&mut g, MIRROR, -1.0)] {
        assert!(image[0].abs_diff(image[1]) < 15, "{image:?}");
    }
}

#[test]
fn large_faces_that_leave_the_picture_keep_their_texture() {
    let mut g = gfx();
    g.resize(1280, 720);
    let small = g.small_size();
    let mut layers = font::textures();
    layers.push((0..128 * 128).flat_map(|i| { let v = if (i / 16) % 2 == 0 { 255 } else { 0 }; [v, v, v, 255] }).collect());
    g.set_textures(&layers).unwrap();
    let eye = Vec3::new(0.0, 1.6, 4.5);
    let mut f = Frame::default();
    let flip = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
    f.globals.view_proj = flip * Mat4::perspective_rh(1.0, small.0 / small.1, 0.06, 500.0) * Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
    f.globals.cam = [eye.x, eye.y, eye.z, 0.0];
    let light = Light { ambient: Vec3::ONE, dir: Vec3::Y, color: Vec3::ZERO };
    // Whether a driver trips over this depends on the exact shape, so try a few.
    let mut bad = vec![];
    for step in 0..40 {
        let y = -0.8 - step as f32 * 0.05;
        f.solid.clear();
        Builder { out: &mut f.solid, flags: EMISSIVE, light, density: 0.5 }
            .cube(&Mat4::IDENTITY, Vec3::new(0.0, y, 0.0), Vec3::new(9.0, 0.2, 9.0), font::COUNT as u32, Vec3::ONE);
        let px = g.draw(&mut f, true).unwrap().unwrap();
        // The stripes stay sharp on both triangles.
        for from in [320, 480, 640, 800] {
            let row = || (from..from + 160).map(|x| px[(600 * 1280 + x) * 4]);
            if row().min() > Some(20) || row().max() < Some(150) {
                bad.push((y, from, row().min(), row().max()));
            }
        }
    }
    assert!(bad.is_empty(), "{} blurred: {:?}", bad.len(), &bad[..bad.len().min(6)]);
}
