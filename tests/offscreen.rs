//! Draws real frames without a window. Needs a Vulkan driver; a software one such as lavapipe
//! (`mesa-vulkan-drivers` on Debian and Ubuntu) is enough.
use glam::{Mat4, Vec3};
use hotn::filter::Filter;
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
fn puddles_leave_dry_ground_between_them() {
    let mut g = gfx();
    let mut look = |coverage: f32| {
        let mut f = floor(MIRROR);
        f.solid.extend(square(Vec3::new(0.0, 1.0, -2.0), Vec3::X * 3.0, Vec3::Y * 0.8, EMISSIVE, [1.0, 0.0, 0.0, 1.0]));
        f.globals.set_mirror(Vec3::ZERO, Vec3::Y, 1.0);
        f.globals.set_puddles(coverage, 0.0);
        let px = g.draw(&mut f, true).unwrap().unwrap();
        // Spots along the reflection, some wet and some not.
        (0..24).map(|i| seen(&px, &f, Vec3::new(-2.3 + i as f32 * 0.2, -0.8, -2.0))).map(|c| c[0] as i32 - c[1] as i32).collect::<Vec<_>>()
    };
    let (evenly, patchy) = (look(0.0), look(0.65));
    let strong = |v: &[i32]| v.iter().filter(|d| **d > 100).count();
    assert!(strong(&patchy) > 0 && strong(&patchy) < strong(&evenly), "{evenly:?} {patchy:?}");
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

#[test]
fn spotlights_only_light_their_cone() {
    let mut g = gfx();
    let mut f = floor(0);
    // Straight down from three metres, so the edge is at about one and a half metres.
    assert!(f.globals.add_spot(Vec3::Y * 3.0, Vec3::NEG_Y, 8.0, 0.46, Vec3::new(2.0, 0.0, 0.0)));
    let px = g.draw(&mut f, true).unwrap().unwrap();
    let red = |p| { let [r, green, _] = seen(&px, &f, p); r as i32 - green as i32 };
    assert!(red(Vec3::ZERO) > 60, "{}", red(Vec3::ZERO));
    assert!(red(Vec3::X * 2.2) < 15, "{}", red(Vec3::X * 2.2));
    // The other kind reaches both.
    let mut f = floor(0);
    f.globals.add_light(Vec3::Y * 3.0, 8.0, Vec3::new(2.0, 0.0, 0.0));
    let px = g.draw(&mut f, true).unwrap().unwrap();
    let [r, green, _] = seen(&px, &f, Vec3::X * 2.2);
    assert!(r > green + 40, "{r} {green}");
}

#[test]
fn there_is_room_for_so_many_lights() {
    let mut f = Frame::default();
    let added = (0..30).filter(|_| f.globals.add_light(Vec3::ZERO, 1.0, Vec3::ONE)).count();
    assert_eq!((added, f.globals.virus[3]), (24, 24.0));
}

#[test]
fn shading_follows_the_shape() {
    let mut g = gfx();
    let mut look = |light: Vec3, facing: f32, highlight: f32, p: Vec3| {
        let mut f = floor(0);
        f.globals.add_light(light, 12.0, Vec3::splat(0.6));
        f.globals.set_shading(facing, highlight, 60.0);
        let px = g.draw(&mut f, true).unwrap().unwrap();
        seen(&px, &f, p)[1] as i32
    };
    // A light under the floor does not reach its upper side.
    let below = Vec3::NEG_Y * 2.0;
    assert!(look(below, 0.0, 0.0, Vec3::ZERO) > look(below, 1.0, 0.0, Vec3::ZERO) + 30);
    // The camera is at (0, 3, 6), so a light at (0, 3, -6) is thrown back at it from the middle.
    let ahead = Vec3::new(0.0, 3.0, -6.0);
    let gain = |look: &mut dyn FnMut(Vec3, f32, f32, Vec3) -> i32, p| look(ahead, 1.0, 1.0, p) - look(ahead, 1.0, 0.0, p);
    let (middle, side) = (gain(&mut look, Vec3::ZERO), gain(&mut look, Vec3::new(3.5, 0.0, 0.0)));
    // By the formula it adds about 27 steps.
    assert!(middle > 18 && side < 8, "{middle} {side}");
}

#[test]
fn bright_things_glow_but_the_interface_does_not() {
    let mut g = gfx();
    let mut look = |ui: bool, bright: f32, bloom: f32| {
        let mut f = Frame::default();
        if ui {
            Ui { out: &mut f.ui, w: 480.0, h: 270.0 }.rect(200.0, 100.0, 40.0, 40.0, [bright, bright, bright, 1.0]);
        } else {
            let (x, y) = (40.0 / 480.0, 40.0 / 270.0);
            f.solid.extend(square(Vec3::new(-x, -y, 0.5), Vec3::X * x, Vec3::NEG_Y * y, EMISSIVE, [bright, bright, bright, 1.0]));
        }
        f.globals.set_bloom(bloom, 0.6);
        let px = g.draw(&mut f, true).unwrap().unwrap();
        // Inside, a little outside, and far away.
        (at(&px, 440, 230)[0], at(&px, 390, 230)[0], at(&px, 100, 60)[0])
    };
    let (inside, near, far) = look(false, 1.0, 1.0);
    assert!(inside > 200 && near > 40 && far < 12, "{inside} {near} {far}");
    for (ui, bright, bloom) in [(false, 1.0, 0.0), (false, 0.4, 1.0), (true, 1.0, 1.0)] {
        let (inside, near, _) = look(ui, bright, bloom);
        assert!(inside > 100 && near < 12, "{ui} {bright} {bloom}: {inside} {near}");
    }
}

#[test]
fn easy_calls_put_things_where_they_belong() {
    use hotn::prelude::*;
    let mut g = Gfx::offscreen(SIZE).unwrap();
    let red = g.load_textures(&[texture::checker([255, 0, 0], [255, 0, 0], 2)]).unwrap();
    assert_eq!(red as usize, font::COUNT);
    g.set_level(&Level::build(Light::day(), |b| b.block(vec3(-1.5, 0.0, 0.0), Vec3::ONE, red | EMISSIVE, Vec3::ONE))).unwrap();
    let mut f = Frame::default();
    let camera = Camera::new(vec3(0.0, 0.0, 5.0), Vec3::ZERO);
    f.look(&camera, g.small_size());
    f.draw_level();
    f.shapes(Light::day()).sphere(&Mat4::from_translation(vec3(1.5, 0.0, 0.0)), 0.6, WHITE | EMISSIVE, Vec3::Y);
    f.glow(vec3(0.0, 1.8, 0.0), 0.6, Vec3::Z * 3.0);
    let px = g.picture(&mut f).unwrap();
    // 540 rows show 2 * 5 * tan(0.5) metres.
    let spot = |x: f32, y: f32| at(&px, (480.0 + x * 98.8) as u32, (270.0 - y * 98.8) as u32);
    let [r, _, b] = spot(-1.5, 0.0);
    assert!(r > 200 && b < 30, "the block: {:?}", spot(-1.5, 0.0));
    assert!(spot(1.5, 0.0)[1] > 200 && spot(1.5, 0.0)[0] < 30, "the ball: {:?}", spot(1.5, 0.0));
    assert!(spot(0.0, 1.8)[2] > 150, "the glow: {:?}", spot(0.0, 1.8));
    assert!(spot(0.0, -1.8).iter().all(|c| *c < 30), "nothing: {:?}", spot(0.0, -1.8));
}

/// Every side of a ball has to face outwards, or shadows and light would be wrong.
#[test]
fn balls_face_outwards() {
    let mut out = vec![];
    Builder::new(&mut out, Light::day()).sphere(&Mat4::IDENTITY, 2.0, 0, Vec3::ONE);
    for t in out.chunks_exact(3) {
        let [a, b, c] = [t[0].pos, t[1].pos, t[2].pos].map(Vec3::from);
        assert!((b - a).cross(c - a).dot(a + b + c) > 1e-3, "{a} {b} {c}");
    }
}

#[test]
fn glows_face_a_camera_that_leans() {
    use hotn::prelude::*;
    let mut camera = Camera::new(vec3(3.0, 4.0, 5.0), Vec3::ZERO);
    camera.roll = 0.7;
    let mut f = Frame::default();
    f.look(&camera, (480.0, 270.0));
    f.glow(Vec3::ZERO, 1.0, Vec3::ONE);
    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(f.add[i].pos));
    assert!((b - a).normalize().distance(camera.right()) < 1e-4);
    assert!((c - b).normalize().distance(camera.up()) < 1e-4);
}

#[test]
fn wrong_textures_are_explained() {
    let mut g = gfx();
    let e = g.load_textures(&[vec![0; 12]]).unwrap_err();
    assert!(e.contains("layer 3") && e.contains("65536"), "{e}");
}

#[test]
fn liquids_let_something_through_and_lava_glows() {
    use hotn::prelude::*;
    let mut g = gfx();
    // From above, on a red floor that shines by itself.
    let mut draw = |liquid: Option<Liquid>| {
        let mut f = Frame::default();
        f.look(&Camera::new(Vec3::new(0.0, 4.0, 0.5), Vec3::ZERO), g.small_size());
        f.shapes(Light::day()).block(Vec3::new(0.0, -0.6, 0.0), Vec3::new(9.0, 0.2, 9.0), WHITE | EMISSIVE, Vec3::new(0.8, 0.0, 0.0));
        if let Some(mut l) = liquid {
            l.fill(Vec3::new(-1.0, -0.4, -1.0), Vec3::new(1.0, 0.1, 1.0));
            l.draw(&mut f, Light { ambient: Vec3::ONE, dir: Vec3::Y, color: Vec3::ZERO });
        }
        at(&g.draw(&mut f, true).unwrap().unwrap(), 480, 270)
    };
    let (world, a, b) = (World::default(), Vec3::splat(-3.0), Vec3::splat(3.0));
    let floor = draw(None);
    let water = draw(Some(Liquid::water(&world, a, b, 0.1)));
    let lava = draw(Some(Liquid::lava(&world, a, b, 0.1)));
    assert!(floor[0] > 150 && floor[2] < 20, "{floor:?}");
    assert!(water[2] > 60 && water[0] > 30 && water[0] < floor[0] - 40, "{water:?} on {floor:?}");
    assert!(lava[0] > 200 && lava[1] > 60 && lava[2] < 120, "{lava:?}");
}

#[test]
fn liquids_reflect_if_they_should() {
    use hotn::prelude::*;
    let mut g = gfx();
    let (world, a, b) = (World::default(), Vec3::splat(-3.0), Vec3::splat(3.0));
    // How much redder the water is where the red square over it should show, and next to that.
    let mut look = |make: fn(&World, Vec3, Vec3, f32) -> Liquid, reflective: Option<f32>, mirror: bool, eye: f32| {
        let mut l = make(&world, a, b, 0.1);
        l.fill(Vec3::new(-1.5, -0.4, -1.5), Vec3::new(1.5, 0.0, 1.5));
        l.reflective = reflective.unwrap_or(l.reflective);
        let mut f = Frame::default();
        f.look(&Camera::new(Vec3::new(0.0, eye, 4.0), Vec3::ZERO), g.small_size());
        f.solid.extend(square(Vec3::new(0.0, 1.0, -1.7), Vec3::X * 0.5, Vec3::Y * 0.6, EMISSIVE, [1.0, 0.0, 0.0, 1.0]));
        if mirror {
            // A floor far below that has the mirror for itself.
            f.solid.extend(square(Vec3::Y * -2.0, Vec3::X * 9.0, Vec3::NEG_Z * 9.0, MIRROR, [0.2, 0.2, 0.2, 1.0]));
            f.globals.set_mirror(Vec3::Y * -2.0, Vec3::Y, 1.0);
        }
        l.draw(&mut f, Light::day());
        let px = g.draw(&mut f, true).unwrap().unwrap();
        let red = |x: f32| seen(&px, &f, Vec3::new(x, -0.8, -1.7)).map(|c| c as i32);
        let (image, beside) = (red(0.0), red(1.1));
        (image[0] - image[2]) - (beside[0] - beside[2])
    };
    for mirror in [false, true] {
        assert!(look(Liquid::water, None, mirror, 1.5) > 60, "{}", look(Liquid::water, None, mirror, 1.5));
        assert!(look(Liquid::water, Some(0.0), mirror, 1.5).abs() < 12);
        assert!(look(Liquid::slime, None, mirror, 1.5).abs() < 12);
        assert!(look(Liquid::slime, Some(1.0), mirror, 1.5) > 60);
    }
    // From below, there is nothing to see, and nothing goes wrong.
    look(Liquid::water, None, false, -1.5);
}

/// A grey floor and a white label.
fn labelled() -> Frame {
    let mut f = floor(0);
    Ui { out: &mut f.ui, w: 480.0, h: 270.0 }.rect(20.0, 20.0, 40.0, 20.0, [1.0; 4]);
    f
}

#[test]
fn filters_change_the_picture_but_not_the_interface() {
    let mut g = gfx();
    let mut f = labelled();
    let plain = g.draw(&mut f, true).unwrap().unwrap();
    let mut before = vec![plain.clone()];
    for filter in Filter::ALL {
        f.globals.set_filter(filter, 1.0);
        let px = g.draw(&mut f, true).unwrap().unwrap();
        assert!(before.iter().all(|b| *b != px), "{filter:?} looks like another one");
        // The tube shows white as red, green and blue stripes, so not every value is high.
        let label = at(&px, 80, 60);
        assert!(*label.iter().max().unwrap() > 180, "{filter:?} hides the label: {label:?}");
        f.globals.set_filter(filter, 0.0);
        assert!(g.draw(&mut f, true).unwrap().unwrap() == plain, "{filter:?} is still there without strength");
        before.push(px);
    }
    f.globals.set_filter(Filter::Ascii, 1.0);
    f.globals.set_filter_size(16.0);
    let large = g.draw(&mut f, true).unwrap().unwrap();
    assert!(large != before[1]);
}

#[test]
fn filters_of_your_own() {
    let mut g = gfx();
    let swap = g.add_filter("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> { return vec3<f32>(0.0, values().y, 1.0 - interface_at(at)); }").unwrap();
    let mirror = g.add_filter("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> { return picture_at(vec2<f32>(picture_size().x - at.x, at.y)); }").unwrap();
    assert_ne!(swap, mirror);
    let mut f = labelled();
    f.globals.set_filter(swap, 1.0);
    f.globals.set_filter_values([0.0, 1.0, 0.0, 0.0]);
    let px = g.draw(&mut f, true).unwrap().unwrap();
    assert_eq!(at(&px, 480, 300), [0, 255, 255]);
    assert_eq!(at(&px, 80, 60), [0, 255, 0]);
    f.globals.set_filter(mirror, 1.0);
    let px = g.draw(&mut f, true).unwrap().unwrap();
    assert!(at(&px, SIZE.0 - 80, 60)[0] > 200 && at(&px, 80, 60)[0] < 100, "{:?} {:?}", at(&px, SIZE.0 - 80, 60), at(&px, 80, 60));

    let wrong = g.add_filter("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {\n  return nothing;\n}").unwrap_err();
    assert!(wrong.contains("nothing") && wrong.contains("filter:2:"), "{wrong}");
    // One from somewhere else is an error, and drawing goes on.
    f.globals.set_filter(Filter::Own(7), 1.0);
    assert!(g.draw(&mut f, true).unwrap_err().contains("filter 7"));
    f.globals.set_filter(Filter::None, 1.0);
    g.draw(&mut f, true).unwrap().unwrap();
}
