//! hotn for JavaScript in browsers. Names and order are those of the Rust engine, so its guide holds here, too.
//!
//! The engine hands out things that borrow from a frame, which JavaScript cannot do. So objects here are handles:
//! `Shapes` and `Ui` share the frame they draw into, and `World` shares its bodies.
#![cfg(target_arch = "wasm32")]
use engine::app::{key_named, App};
use engine::filter::{self, Filter};
use engine::gfx::TEX_SIZE;
use engine::glam::{Mat4 as M4, Quat, Vec2, Vec3, Vec4};
use engine::{app, camera, collide, font, gfx, liquid, mesh, texture};
use js_sys::{Array, Float32Array, Function, Promise};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

type Res<T> = Result<T, JsError>;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = r#"
/** Two numbers, such as `[1, 2]`. */
export type Vec2 = ArrayLike<number>;
/** A point, direction or size in metres with Y up, or red, green and blue from 0 to 1. Any three numbers: `[1, 2, 3]`. */
export type Vec3 = ArrayLike<number>;
/** Red, green, blue and maybe alpha, from 0 to 1. */
export type Color = ArrayLike<number>;
/** 16 numbers, column by column. `Mat4` makes them, and so do gl-matrix and three.js. */
export type Matrix = ArrayLike<number>;

export interface RunOptions {
    /** Draws here. It needs a size from CSS. Without one, a new canvas fills the page. */
    canvas?: HTMLCanvasElement;
}

/**
 * Starts to draw, and goes on until `cx.quit()`. Call `init()` before.
 *
 * `start(gfx)` runs once, to load textures and a level. What it returns comes back in every call of
 * `draw(state, cx)`, which fills `cx.frame`. That frame is empty each time.
 *
 * The promise is done after `cx.quit()`, and fails if something throws or this browser cannot draw.
 */
export function run<S>(start: ((gfx: Gfx) => S) | null, draw: (state: S, cx: Context) => void, options?: RunOptions): Promise<void>;
"#;

fn mistake(text: &str) -> JsError {
    JsError::new(text)
}

fn nums<const N: usize>(v: &[f32]) -> Res<[f32; N]> {
    v.try_into().map_err(|_| mistake(&format!("expected {N} numbers, not {}", v.len())))
}

fn v3(v: &[f32]) -> Res<Vec3> {
    nums::<3>(v).map(Vec3::from)
}

fn color(v: &[f32]) -> Res<[f32; 4]> {
    match *v {
        [r, g, b] => Ok([r, g, b, 1.0]),
        [r, g, b, a] => Ok([r, g, b, a]),
        _ => Err(mistake(&format!("a colour has 3 or 4 numbers, not {}", v.len()))),
    }
}

fn tint(t: Option<Vec<f32>>) -> Res<Vec3> {
    t.map_or(Ok(Vec3::ONE), |t| v3(&t))
}

fn mat(v: &[f32]) -> Res<M4> {
    nums::<16>(v).map(|v| M4::from_cols_array(&v))
}

/// An array of small arrays.
fn list<const N: usize>(all: &Array) -> Res<Vec<[f32; N]>> {
    all.iter().map(|v| nums(&Float32Array::new(&v).to_vec())).collect()
}

/// Makes matrices, which move and turn things.
#[wasm_bindgen]
pub struct Mat4;

#[wasm_bindgen]
impl Mat4 {
    /// Changes nothing.
    pub fn identity() -> Vec<f32> {
        M4::IDENTITY.to_cols_array().to_vec()
    }

    pub fn translation(#[wasm_bindgen(unchecked_param_type = "Vec3")] by: &[f32]) -> Res<Vec<f32>> {
        Ok(M4::from_translation(v3(by)?).to_cols_array().to_vec())
    }

    #[wasm_bindgen(js_name = rotationX)]
    pub fn rotation_x(angle: f32) -> Vec<f32> {
        M4::from_rotation_x(angle).to_cols_array().to_vec()
    }

    #[wasm_bindgen(js_name = rotationY)]
    pub fn rotation_y(angle: f32) -> Vec<f32> {
        M4::from_rotation_y(angle).to_cols_array().to_vec()
    }

    #[wasm_bindgen(js_name = rotationZ)]
    pub fn rotation_z(angle: f32) -> Vec<f32> {
        M4::from_rotation_z(angle).to_cols_array().to_vec()
    }

    pub fn rotation(#[wasm_bindgen(unchecked_param_type = "Vec3")] axis: &[f32], angle: f32) -> Res<Vec<f32>> {
        Ok(M4::from_axis_angle(v3(axis)?.normalize_or(Vec3::Y), angle).to_cols_array().to_vec())
    }

    pub fn scale(#[wasm_bindgen(unchecked_param_type = "Vec3")] by: &[f32]) -> Res<Vec<f32>> {
        Ok(M4::from_scale(v3(by)?).to_cols_array().to_vec())
    }

    /// Does `b` first and then `a`.
    pub fn mul(
        #[wasm_bindgen(unchecked_param_type = "Matrix")] a: &[f32], #[wasm_bindgen(unchecked_param_type = "Matrix")] b: &[f32],
    ) -> Res<Vec<f32>> {
        Ok((mat(a)? * mat(b)?).to_cols_array().to_vec())
    }

    /// Where `m` moves the point.
    pub fn point(
        #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] p: &[f32],
    ) -> Res<Vec<f32>> {
        Ok(mat(m)?.transform_point3(v3(p)?).to_array().to_vec())
    }
}

/// Makes textures for `gfx.loadTextures`, and knows what can be added to their numbers.
#[wasm_bindgen]
pub struct Texture;

#[wasm_bindgen]
impl Texture {
    /// The number of a plain white texture.
    #[wasm_bindgen(getter, js_name = WHITE)]
    pub fn white() -> u32 {
        font::WHITE
    }

    /// The number of a texture with a round, soft glow.
    #[wasm_bindgen(getter, js_name = HALO)]
    pub fn halo() -> u32 {
        font::HALO
    }

    /// Add it to a texture with `|`: shines by itself, and ignores lights and shadows.
    #[wasm_bindgen(getter, js_name = EMISSIVE)]
    pub fn emissive() -> u32 {
        gfx::EMISSIVE
    }

    /// Add it to a texture with `|`: reflects where it lies on the plane of `frame.setMirror`.
    #[wasm_bindgen(getter, js_name = MIRROR)]
    pub fn mirror() -> u32 {
        gfx::MIRROR
    }

    /// Add it to a texture with `|`: far away, without fog and shadow, and not solid.
    #[wasm_bindgen(getter, js_name = SKY)]
    pub fn sky() -> u32 {
        gfx::SKY
    }

    /// Add it to a texture with `|`: alpha is blended.
    #[wasm_bindgen(getter, js_name = SOFT)]
    pub fn soft() -> u32 {
        gfx::SOFT
    }

    /// Width and height of a texture.
    #[wasm_bindgen(getter, js_name = SIZE)]
    pub fn size() -> u32 {
        TEX_SIZE as u32
    }

    /// One colour all over, from 0 to 255.
    pub fn plain(#[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] color: &[u8]) -> Res<Vec<u8>> {
        Ok(texture::plain(rgb(color)?))
    }

    /// A chessboard. `squares` is how many there are next to each other, best 2, 4, 8 or 16.
    pub fn checker(
        #[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] a: &[u8], #[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] b: &[u8],
        squares: usize,
    ) -> Res<Vec<u8>> {
        Ok(texture::checker(rgb(a)?, rgb(b)?, squares))
    }

    /// Asks `color(x, y)` for red, green, blue and maybe alpha of each pixel, from 0 to 255.
    pub fn paint(#[wasm_bindgen(unchecked_param_type = "(x: number, y: number) => ArrayLike<number>")] color: &Function) -> Result<Vec<u8>, JsValue> {
        let mut out = Vec::with_capacity(TEX_SIZE * TEX_SIZE * 4);
        for i in 0..TEX_SIZE * TEX_SIZE {
            let c = color.call2(&JsValue::NULL, &(i % TEX_SIZE).into(), &(i / TEX_SIZE).into())?;
            match js_sys::Uint8Array::new(&c).to_vec()[..] {
                [r, g, b] => out.extend([r, g, b, 255]),
                [r, g, b, a] => out.extend([r, g, b, a]),
                _ => return Err(mistake("a colour has 3 or 4 numbers").into()),
            }
        }
        Ok(out)
    }

    /// A picture of any size, for example from `getImageData(..).data` of a 2D canvas.
    #[wasm_bindgen(js_name = fromRgba)]
    pub fn from_rgba(width: usize, height: usize, #[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] pixels: &[u8]) -> Res<Vec<u8>> {
        if width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(pixels.len()) || pixels.is_empty() {
            return Err(mistake(&format!("{width} x {height} RGBA pixels do not have {} bytes", pixels.len())));
        }
        Ok(texture::from_rgba(width, height, pixels))
    }
}

fn rgb(c: &[u8]) -> Res<[u8; 3]> {
    c.try_into().map_err(|_| mistake(&format!("expected 3 numbers, not {}", c.len())))
}

/// Where the picture is taken from.
#[wasm_bindgen]
pub struct Camera(camera::Camera);

#[wasm_bindgen]
impl Camera {
    /// Looks from `eye` at `target`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Vec3")] eye: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] target: &[f32],
    ) -> Res<Camera> {
        Ok(Camera(camera::Camera::new(v3(eye)?, v3(target)?)))
    }

    /// For a camera that a mouse turns. With `yaw` at 0 it looks along -Z, and more turns it to the right.
    pub fn turned(#[wasm_bindgen(unchecked_param_type = "Vec3")] eye: &[f32], yaw: f32, pitch: f32) -> Res<Camera> {
        Ok(Camera(camera::Camera::turned(v3(eye)?, yaw, pitch)))
    }

    #[wasm_bindgen(getter)]
    pub fn eye(&self) -> Vec<f32> {
        self.0.eye.to_array().to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn ahead(&self) -> Vec<f32> {
        self.0.ahead.to_array().to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn right(&self) -> Vec<f32> {
        self.0.right().to_array().to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn up(&self) -> Vec<f32> {
        self.0.up().to_array().to_vec()
    }

    /// Tilts the picture.
    #[wasm_bindgen(getter)]
    pub fn roll(&self) -> f32 {
        self.0.roll
    }

    #[wasm_bindgen(setter)]
    pub fn set_roll(&mut self, v: f32) {
        self.0.roll = v;
    }

    /// The angle it sees from top to bottom. 1.0 is usual.
    #[wasm_bindgen(getter)]
    pub fn lens(&self) -> f32 {
        self.0.lens
    }

    #[wasm_bindgen(setter)]
    pub fn set_lens(&mut self, v: f32) {
        self.0.lens = v;
    }
}

/// The light that goes into the colours of shapes. Lamps come on top.
#[wasm_bindgen]
pub struct Light(mesh::Light);

#[wasm_bindgen]
impl Light {
    /// `dir` points towards the sun.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "Vec3")] ambient: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] dir: &[f32],
        #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<Light> {
        Ok(Light(mesh::Light { ambient: v3(ambient)?, dir: v3(dir)?.normalize_or(Vec3::Y), color: v3(color)? }))
    }

    pub fn day() -> Light {
        Light(mesh::Light::day())
    }

    pub fn night() -> Light {
        Light(mesh::Light::night())
    }

    #[wasm_bindgen(getter)]
    pub fn dir(&self) -> Vec<f32> {
        self.0.dir.to_array().to_vec()
    }
}

/// Where shapes go: into a frame, or a list of their own that becomes a level.
enum Place {
    Frame(Rc<RefCell<gfx::Frame>>),
    Own(Vec<gfx::Vertex>),
}

/// Builds shapes. Get it from `frame.shapes(light)`, or make one to build a `Level`.
///
/// `tint` multiplies the texture, but not under lamps. Where lamps shine, use `Texture.plain`.
#[wasm_bindgen]
pub struct Shapes {
    place: Place,
    light: mesh::Light,
    /// Flags for everything that follows, such as `Texture.EMISSIVE`.
    pub flags: u32,
    /// Texture repeats per metre.
    pub density: f32,
}

impl Shapes {
    fn on(place: Place, light: &Light) -> Shapes {
        Shapes { place, light: light.0, flags: 0, density: 0.5 }
    }

    fn build(&mut self, work: impl FnOnce(&mut mesh::Builder)) {
        let mut frame;
        let out = match &mut self.place {
            Place::Own(list) => list,
            Place::Frame(f) => {
                frame = f.borrow_mut();
                &mut frame.solid
            }
        };
        work(&mut mesh::Builder { out, flags: self.flags, light: self.light, density: self.density });
    }
}

#[wasm_bindgen]
impl Shapes {
    #[wasm_bindgen(constructor)]
    pub fn new(light: &Light) -> Shapes {
        Shapes::on(Place::Own(vec![]), light)
    }

    /// A box that stands straight.
    pub fn block(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Vec3")] center: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] size: &[f32],
        #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>, #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (c, s, t) = (v3(center)?, v3(size)?, self::tint(tint)?);
        self.build(|b| b.block(c, s, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    /// A box, moved and turned by `m`.
    pub fn cube(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] center: &[f32],
        #[wasm_bindgen(unchecked_param_type = "Vec3")] size: &[f32], #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>,
        #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (m, c, s, t) = (mat(m)?, v3(center)?, v3(size)?, self::tint(tint)?);
        self.build(|b| b.cube(&m, c, s, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    /// A box whose far (-Z) end is scaled by `end`.
    #[allow(clippy::too_many_arguments)]
    pub fn taper(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] center: &[f32],
        #[wasm_bindgen(unchecked_param_type = "Vec3")] size: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec2")] end: &[f32], #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>,
        #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (m, c, s, e, t) = (mat(m)?, v3(center)?, v3(size)?, Vec2::from(nums::<2>(end)?), self::tint(tint)?);
        self.build(|b| b.taper(&m, c, s, e, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    pub fn sphere(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], radius: f32, #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>,
        #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (m, t) = (mat(m)?, self::tint(tint)?);
        self.build(|b| b.sphere(&m, radius, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    /// The ball that `body` is, turned as it rolled.
    pub fn ball(
        &mut self, body: &Body, #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>, #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let t = self::tint(tint)?;
        self.build(|b| b.ball(&body.0.borrow(), tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    /// A model from a file, moved and turned by `m`.
    pub fn model(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], model: &Model,
        #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>, #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (m, t) = (mat(m)?, self::tint(tint)?);
        self.build(|b| b.model(&m, &model.0, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    /// A shape turned around the Z axis. `profile` lists `[z, radius]` from front (-Z) to back.
    pub fn turned(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec2")] center: &[f32],
        #[wasm_bindgen(unchecked_param_type = "Vec2[]")] profile: &Array, sides: usize, #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>,
        #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (m, c, t) = (mat(m)?, Vec2::from(nums::<2>(center)?), self::tint(tint)?);
        let profile: Vec<(f32, f32)> = list::<2>(profile)?.into_iter().map(Into::into).collect();
        self.build(|b| b.turned(&m, c, &profile, sides, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }

    /// A flat shape. The points go counter-clockwise as seen from the front. Without `uvs` it has one colour.
    pub fn face(
        &mut self, #[wasm_bindgen(unchecked_param_type = "Matrix")] m: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3[]")] points: &Array,
        #[wasm_bindgen(unchecked_optional_param_type = "Vec2[] | null")] uvs: Option<Array>,
        #[wasm_bindgen(unchecked_optional_param_type = "number")] tex: Option<u32>,
        #[wasm_bindgen(unchecked_optional_param_type = "Vec3")] tint: Option<Vec<f32>>,
    ) -> Res<()> {
        let (m, t) = (mat(m)?, self::tint(tint)?);
        let points: Vec<Vec3> = list::<3>(points)?.into_iter().map(Vec3::from).collect();
        let uvs: Vec<Vec2> = match uvs {
            Some(u) => list::<2>(&u)?.into_iter().map(Vec2::from).collect(),
            None => vec![Vec2::splat(0.5); points.len()],
        };
        if points.len() < 3 || uvs.len() != points.len() {
            return Err(mistake(&format!("a face needs 3 points or more, and as many uvs, not {} and {}", points.len(), uvs.len())));
        }
        self.build(|b| b.face(&m, &points, &uvs, tex.unwrap_or(font::WHITE), t));
        Ok(())
    }
}

/// A shape from an STL file, made ready for the engine: with Y up, on the ground, and with as few triangles as the
/// shape needs. Draw it with `shapes.model`.
#[wasm_bindgen]
pub struct Model(engine::model::Model);

#[wasm_bindgen]
impl Model {
    /// Takes what is in an STL file. One unit there is one metre here, so call `fit` next.
    #[wasm_bindgen(constructor)]
    pub fn new(stl: &[u8]) -> Res<Model> {
        engine::model::Model::from_stl(stl).map(Model).map_err(|e| mistake(&e))
    }

    /// The same with its longest side this many metres long.
    pub fn fit(&self, longest: f32) -> Model {
        Model(self.0.clone().fit(longest))
    }

    /// The same turned around `axis`, and back on the ground.
    pub fn turned(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] axis: &[f32], angle: f32) -> Res<Model> {
        Ok(Model(self.0.clone().turned(Quat::from_axis_angle(v3(axis)?.normalize_or(Vec3::Y), angle))))
    }

    /// The same with about this many triangles, or fewer.
    pub fn simplify(&self, triangles: usize) -> Model {
        Model(self.0.clone().simplify(triangles))
    }

    /// Edges that bend by more than `angle`, in radians, look sharp. 0 makes every triangle flat.
    pub fn smooth(&self, angle: f32) -> Model {
        Model(self.0.clone().smooth(angle))
    }

    /// Width, height and depth in metres.
    #[wasm_bindgen(getter)]
    pub fn size(&self) -> Vec<f32> {
        self.0.size().to_array().to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn triangles(&self) -> usize {
        self.0.triangles()
    }

    /// How many triangles the file had.
    #[wasm_bindgen(getter)]
    pub fn loaded(&self) -> usize {
        self.0.loaded()
    }

    /// The model as it is now, as an STL file that loads fast.
    #[wasm_bindgen(js_name = toStl)]
    pub fn to_stl(&self) -> Vec<u8> {
        self.0.to_stl()
    }
}

/// Everything that stands still.
#[wasm_bindgen]
pub struct Level(Rc<mesh::Level>);

#[wasm_bindgen]
impl Level {
    /// Everything that is in `shapes` now, which have to be made with `new Shapes(light)`.
    #[wasm_bindgen(constructor)]
    pub fn new(shapes: &Shapes) -> Res<Level> {
        match &shapes.place {
            Place::Own(list) => Ok(Level(Rc::new(mesh::Level::from_triangles(list)))),
            Place::Frame(_) => Err(mistake("make the shapes for a level with new Shapes(light), not with frame.shapes(light)")),
        }
    }

    #[wasm_bindgen(getter)]
    pub fn triangles(&self) -> usize {
        self.0.indices.len() / 3
    }
}

/// Everything in one picture.
#[wasm_bindgen]
pub struct Frame(Rc<RefCell<gfx::Frame>>);

/// The effects that take one number.
macro_rules! effects {
    ($($(#[$doc:meta])* $name:ident $js:ident),* $(,)?) => {
        #[wasm_bindgen]
        impl Frame {
            $(
                $(#[$doc])*
                #[wasm_bindgen(js_name = $js)]
                pub fn $name(&self, amount: f32) {
                    self.0.borrow_mut().globals.$name(amount);
                }
            )*
        }
    };
}

effects! {
    /// Moves water and noise on. `run` does it for you.
    set_time setTime,
    /// How much snow lies on the level, from 0 to 1.
    set_snow setSnow,
    /// Dark lines, as on an old television.
    set_scanlines setScanlines,
    set_color_split setColorSplit,
    set_tearing setTearing,
    /// Makes the pixels this many times larger.
    set_blocks setBlocks,
    set_noise setNoise,
    /// Lets the picture run through upwards.
    set_roll setRoll,
    set_red_edges setRedEdges,
    /// Fades to black.
    set_fade setFade,
    /// 1 is normal.
    set_brightness setBrightness,
}

#[wasm_bindgen]
impl Frame {
    /// For collecting shapes without drawing them. `cx.frame` is there already.
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Frame {
        Frame(Rc::default())
    }

    /// `size` is `cx.size`. `cx.look` is shorter.
    pub fn look(&self, camera: &Camera, #[wasm_bindgen(unchecked_param_type = "Vec2")] size: &[f32]) -> Res<()> {
        self.0.borrow_mut().look(&camera.0, nums::<2>(size)?.into());
        Ok(())
    }

    /// For boxes and other shapes that move. What stands still is faster in a `Level`.
    pub fn shapes(&self, light: &Light) -> Shapes {
        Shapes::on(Place::Frame(self.0.clone()), light)
    }

    /// Draws the level that `gfx.setLevel` got.
    #[wasm_bindgen(js_name = drawLevel)]
    pub fn draw_level(&self) {
        self.0.borrow_mut().draw_level();
    }

    /// A round, soft glow.
    pub fn glow(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], size: f32, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<()> {
        self.0.borrow_mut().glow(v3(at)?, size, v3(color)?);
        Ok(())
    }

    /// A square that faces the camera. Without a texture it is a puff of smoke. The last number of `color` is alpha.
    pub fn sprite(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], size: f32, #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32],
        tex: Option<u32>, spin: Option<f32>,
    ) -> Res<()> {
        let c = Vec4::from(self::color(color)?);
        self.0.borrow_mut().sprite(v3(at)?, size, spin.unwrap_or(0.0), tex.unwrap_or(font::HALO), c);
        Ok(())
    }

    /// A glowing line.
    pub fn beam(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] from: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] to: &[f32], width: f32,
        #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<()> {
        self.0.borrow_mut().beam(v3(from)?, v3(to)?, width, v3(color)?);
        Ok(())
    }

    /// A light that you can see. False if there is no room for more.
    pub fn lamp(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], radius: f32, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<bool> {
        Ok(self.0.borrow_mut().lamp(v3(at)?, radius, v3(color)?))
    }

    /// A spotlight with a visible beam. `angle` is from its middle to its edge.
    pub fn spotlight(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] to: &[f32], angle: f32,
        #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<bool> {
        Ok(self.0.borrow_mut().spotlight(v3(at)?, v3(to)?, angle, v3(color)?))
    }

    /// A light without a glow.
    #[wasm_bindgen(js_name = addLight)]
    pub fn add_light(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], radius: f32, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<bool> {
        Ok(self.0.borrow_mut().globals.add_light(v3(at)?, radius, v3(color)?))
    }

    /// A spotlight without a visible beam.
    #[wasm_bindgen(js_name = addSpot)]
    pub fn add_spot(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] dir: &[f32], radius: f32,
        angle: f32, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32],
    ) -> Res<bool> {
        Ok(self.0.borrow_mut().globals.add_spot(v3(at)?, v3(dir)?, radius, angle, v3(color)?))
    }

    /// Fog, which is also the background. Starts and ends this many metres away.
    #[wasm_bindgen(js_name = setFog)]
    pub fn set_fog(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32], from: f32, to: f32) -> Res<()> {
        self.0.borrow_mut().globals.set_fog(v3(color)?, from, to);
        Ok(())
    }

    /// Shadows within `radius` metres of `center`. `dir` points towards the sun, `dark` goes from 0 to 1.
    #[wasm_bindgen(js_name = setSun)]
    pub fn set_sun(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] dir: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] center: &[f32],
        radius: f32, dark: f32,
    ) -> Res<()> {
        self.0.borrow_mut().globals.set_sun(v3(dir)?, v3(center)?, radius, dark);
        Ok(())
    }

    /// Lets surfaces with `Texture.MIRROR` reflect where they lie on this plane.
    #[wasm_bindgen(js_name = setMirror)]
    pub fn set_mirror(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] point: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] normal: &[f32],
        strength: f32,
    ) -> Res<()> {
        self.0.borrow_mut().globals.set_mirror(v3(point)?, v3(normal)?, strength);
        Ok(())
    }

    /// Breaks the mirror into puddles.
    #[wasm_bindgen(js_name = setPuddles)]
    pub fn set_puddles(&self, coverage: f32, ripple: f32) {
        self.0.borrow_mut().globals.set_puddles(coverage, ripple);
    }

    /// Makes lights care about the shape of things. Try 1, 0.8, 30.
    #[wasm_bindgen(js_name = setShading)]
    pub fn set_shading(&self, facing: f32, highlight: f32, sharpness: f32) {
        self.0.borrow_mut().globals.set_shading(facing, highlight, sharpness);
    }

    /// Lets bright parts glow. `from` is how bright they have to be, 0.7 if you leave it out.
    #[wasm_bindgen(js_name = setBloom)]
    pub fn set_bloom(&self, strength: f32, from: Option<f32>) {
        self.0.borrow_mut().globals.set_bloom(strength, from.unwrap_or(0.7));
    }

    #[wasm_bindgen(js_name = setTint)]
    pub fn set_tint(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32], amount: f32) -> Res<()> {
        self.0.borrow_mut().globals.set_tint(v3(color)?, amount);
        Ok(())
    }

    /// Turns the picture into something else: "ascii", "dots", "handheld", "tube", "blueprint", "pencil", "heat", or what
    /// `gfx.addFilter` returned. It has its full strength and normal size if you leave those out. `values` are four
    /// numbers for a filter of your own.
    #[wasm_bindgen(js_name = setFilter)]
    pub fn set_filter(
        &self, #[wasm_bindgen(unchecked_param_type = "string | number")] filter: &JsValue, strength: Option<f32>, size: Option<f32>,
        #[wasm_bindgen(unchecked_param_type = "number[]")] values: Option<Vec<f32>>,
    ) -> Res<()> {
        let filter = match (filter.as_string(), filter.as_f64()) {
            (Some(name), _) => Filter::named(&name).ok_or_else(|| {
                let names: Vec<_> = Filter::ALL.iter().map(|f| f.name()).collect();
                mistake(&format!("there is no filter {name:?}, only none, {}", names.join(", ")))
            })?,
            (_, Some(n)) => Filter::Own(n as u32),
            _ => return Err(mistake("a filter is a name, or what gfx.addFilter returned")),
        };
        let values = nums::<4>(&values.unwrap_or(vec![0.0; 4]))?;
        let g = &mut self.0.borrow_mut().globals;
        g.set_filter(filter, strength.unwrap_or(1.0));
        g.set_filter_size(size.unwrap_or(0.0));
        g.set_filter_values(values);
        Ok(())
    }

    /// Empties everything. `run` does it for you.
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// How many there are, without the level.
    #[wasm_bindgen(getter)]
    pub fn triangles(&self) -> usize {
        let f = self.0.borrow();
        [&f.solid, &f.add, &f.blend, &f.gun, &f.gun_add, &f.ui].iter().map(|l| l.len()).sum::<usize>() / 3
    }
}

/// Text and boxes, in pixels of the small picture. X goes right and Y goes down from the top left corner.
#[wasm_bindgen]
pub struct Ui {
    frame: Rc<RefCell<gfx::Frame>>,
    #[wasm_bindgen(readonly)]
    pub w: f32,
    #[wasm_bindgen(readonly)]
    pub h: f32,
}

impl Ui {
    fn with(&self, work: impl FnOnce(&mut mesh::Ui)) {
        work(&mut self.frame.borrow_mut().overlay((self.w, self.h)));
    }
}

#[wasm_bindgen]
impl Ui {
    /// A piece of a texture. `uv` is left, top, right and bottom of the piece, from 0 to 1.
    #[allow(clippy::too_many_arguments)]
    pub fn quad(
        &self, x: f32, y: f32, w: f32, h: f32, tex: u32, #[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] uv: &[f32],
        #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32],
    ) -> Res<()> {
        let (uv, c) = (nums(uv)?, self::color(color)?);
        self.with(|u| u.quad(x, y, w, h, tex, uv, c));
        Ok(())
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32]) -> Res<()> {
        let c = self::color(color)?;
        self.with(|u| u.rect(x, y, w, h, c));
        Ok(())
    }

    /// The outline of a box.
    pub fn frame(&self, x: f32, y: f32, w: f32, h: f32, #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32]) -> Res<()> {
        let c = self::color(color)?;
        self.with(|u| u.frame(x, y, w, h, c));
        Ok(())
    }

    pub fn text(&self, x: f32, y: f32, scale: f32, #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32], text: &str) -> Res<()> {
        let c = self::color(color)?;
        self.with(|u| u.text(x, y, scale, c, text));
        Ok(())
    }

    /// Text with a dark edge.
    pub fn label(&self, x: f32, y: f32, scale: f32, #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32], text: &str) -> Res<()> {
        let c = self::color(color)?;
        self.with(|u| u.label(x, y, scale, c, text));
        Ok(())
    }

    /// A label in the middle of the picture.
    pub fn center(&self, y: f32, scale: f32, #[wasm_bindgen(unchecked_param_type = "Color")] color: &[f32], text: &str) -> Res<()> {
        let c = self::color(color)?;
        self.with(|u| u.center(y, scale, c, text));
        Ok(())
    }

    pub fn neon(
        &self, x: f32, y: f32, scale: f32, #[wasm_bindgen(unchecked_param_type = "Vec3")] color: &[f32], level: f32, text: &str,
    ) -> Res<()> {
        let c = nums(color)?;
        self.with(|u| u.neon(x, y, scale, c, level, text));
        Ok(())
    }

    #[wasm_bindgen(js_name = textWidth)]
    pub fn text_width(text: &str, scale: f32) -> f32 {
        mesh::Ui::text_width(text, scale)
    }
}

/// What the engine should load once your function is done.
#[derive(Default)]
struct Waiting {
    textures: Option<Vec<Vec<u8>>>,
    filters: Vec<String>,
    level: Option<Rc<mesh::Level>>,
}

/// The renderer.
#[wasm_bindgen]
pub struct Gfx {
    waiting: Rc<RefCell<Waiting>>,
    gpu_name: String,
    /// How many filters were added.
    filters: Cell<u32>,
}

#[wasm_bindgen]
impl Gfx {
    #[wasm_bindgen(getter, js_name = gpuName)]
    pub fn gpu_name(&self) -> String {
        self.gpu_name.clone()
    }

    /// Loads textures from `Texture`, and returns the number of the first. Replaces those from before.
    #[wasm_bindgen(js_name = loadTextures)]
    pub fn load_textures(&self, #[wasm_bindgen(unchecked_param_type = "Uint8Array[]")] textures: &Array) -> Res<u32> {
        let all: Vec<Vec<u8>> = textures.iter().map(|t| js_sys::Uint8Array::new(&t).to_vec()).collect();
        // They are loaded later, so mistakes have to be found now.
        if let Some((i, t)) = all.iter().enumerate().find(|(_, t)| t.len() != TEX_SIZE * TEX_SIZE * 4) {
            return Err(mistake(&format!("texture {i} has {} bytes, not {}. Make it with Texture", t.len(), TEX_SIZE * TEX_SIZE * 4)));
        }
        self.waiting.borrow_mut().textures = Some(all);
        Ok(font::COUNT as u32)
    }

    /// Adds a filter of your own, and returns what to give to `frame.setFilter`. It is WGSL code with a function
    /// `fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32>`.
    #[wasm_bindgen(js_name = addFilter)]
    pub fn add_filter(&self, code: String) -> Res<u32> {
        // It is added later, so mistakes have to be found now.
        filter::check(&code).map_err(|e| mistake(&e))?;
        self.waiting.borrow_mut().filters.push(code);
        Ok(self.filters.replace(self.filters.get() + 1))
    }

    /// Replaces everything that stands still. Draw it with `frame.drawLevel()`.
    #[wasm_bindgen(js_name = setLevel)]
    pub fn set_level(&self, level: &Level) {
        self.waiting.borrow_mut().level = Some(level.0.clone());
    }
}

/// The plain numbers and switches of a class.
macro_rules! fields {
    ($class:ident: $($(#[$doc:meta])* $get:ident $set:ident: $type:ty),* $(,)?) => {
        #[wasm_bindgen]
        impl $class {
            $(
                $(#[$doc])*
                #[wasm_bindgen(getter)]
                pub fn $get(&self) -> $type {
                    self.0.borrow().$get
                }

                #[wasm_bindgen(setter)]
                pub fn $set(&self, v: $type) {
                    self.0.borrow_mut().$get = v;
                }
            )*
        }
    };
}

/// A ball, or a player. Set whole values: `body.speed = [0, 3, 0]`.
#[wasm_bindgen]
#[derive(Clone)]
pub struct Body(Rc<RefCell<collide::Body>>);

fields! {
    Body:
    radius set_radius: f32,
    height set_height: f32,
    weight set_weight: f32,
    bounce set_bounce: f32,
    grip set_grip: f32,
    gravity set_gravity: f32,
    climb set_climb: f32,
    fixed set_fixed: bool,
    /// Whether it stood on something in the last step.
    grounded set_grounded: bool,
}

#[wasm_bindgen]
impl Body {
    pub fn ball(#[wasm_bindgen(unchecked_param_type = "Vec3")] pos: &[f32], radius: f32) -> Res<Body> {
        Ok(Body(Rc::new(RefCell::new(collide::Body::ball(v3(pos)?, radius)))))
    }

    pub fn player(#[wasm_bindgen(unchecked_param_type = "Vec3")] foot: &[f32]) -> Res<Body> {
        Ok(Body(Rc::new(RefCell::new(collide::Body::player(v3(foot)?)))))
    }

    /// Goes this way until the next call. Call it in every frame.
    pub fn walk(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] speed: &[f32]) -> Res<()> {
        self.0.borrow_mut().walk(v3(speed)?);
        Ok(())
    }

    /// Only from the ground: false if there is none.
    pub fn jump(&self, height: f32) -> bool {
        self.0.borrow_mut().jump(height)
    }

    /// The middle.
    #[wasm_bindgen(getter)]
    pub fn pos(&self) -> Vec<f32> {
        self.0.borrow().pos.to_array().to_vec()
    }

    #[wasm_bindgen(setter)]
    pub fn set_pos(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] v: &[f32]) -> Res<()> {
        self.0.borrow_mut().pos = v3(v)?;
        Ok(())
    }

    /// Metres per second.
    #[wasm_bindgen(getter)]
    pub fn speed(&self) -> Vec<f32> {
        self.0.borrow().speed.to_array().to_vec()
    }

    #[wasm_bindgen(setter)]
    pub fn set_speed(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] v: &[f32]) -> Res<()> {
        self.0.borrow_mut().speed = v3(v)?;
        Ok(())
    }

    #[wasm_bindgen(getter)]
    pub fn eye(&self) -> Vec<f32> {
        self.0.borrow().eye().to_array().to_vec()
    }

    #[wasm_bindgen(getter)]
    pub fn foot(&self) -> Vec<f32> {
        self.0.borrow().foot().to_array().to_vec()
    }

    /// How it is turned, as a quaternion.
    #[wasm_bindgen(getter)]
    pub fn turn(&self) -> Vec<f32> {
        self.0.borrow().turn.to_array().to_vec()
    }

    #[wasm_bindgen(setter)]
    pub fn set_turn(&self, #[wasm_bindgen(unchecked_param_type = "ArrayLike<number>")] v: &[f32]) -> Res<()> {
        self.0.borrow_mut().turn = Quat::from_array(nums(v)?).normalize();
        Ok(())
    }

    /// Moves shapes to where the body is.
    #[wasm_bindgen(getter)]
    pub fn matrix(&self) -> Vec<f32> {
        let b = self.0.borrow();
        M4::from_rotation_translation(b.turn, b.pos).to_cols_array().to_vec()
    }
}

struct Things {
    core: collide::World,
    bodies: Vec<Body>,
}

impl Things {
    /// Lets the engine work on the bodies.
    fn with(&mut self, work: impl FnOnce(&mut collide::World)) {
        self.core.bodies.clear();
        self.core.bodies.extend(self.bodies.iter().map(|b| *b.0.borrow()));
        work(&mut self.core);
        for (theirs, ours) in self.bodies.iter().zip(&self.core.bodies) {
            *theirs.0.borrow_mut() = *ours;
        }
    }
}

/// Everything that can touch. The level never moves, and bodies move by themselves.
#[wasm_bindgen]
pub struct World(RefCell<Things>);

#[wasm_bindgen]
impl World {
    #[wasm_bindgen(constructor)]
    pub fn new(level: &Level) -> World {
        World(RefCell::new(Things { core: collide::World::from_level(&level.0), bodies: vec![] }))
    }

    /// A world without a level.
    pub fn empty() -> World {
        World(RefCell::new(Things { core: collide::World::new(&[], &[]), bodies: vec![] }))
    }

    /// Adds a body and returns it.
    pub fn add(&self, body: &Body) -> Res<Body> {
        let mut w = self.0.borrow_mut();
        if w.bodies.iter().any(|b| Rc::ptr_eq(&b.0, &body.0)) {
            return Err(mistake("this body is in the world already"));
        }
        w.bodies.push(body.clone());
        Ok(body.clone())
    }

    pub fn remove(&self, body: &Body) -> Res<()> {
        let mut w = self.0.borrow_mut();
        let i = w.bodies.iter().position(|b| Rc::ptr_eq(&b.0, &body.0)).ok_or_else(|| mistake("this body is not in the world"))?;
        w.bodies.remove(i);
        Ok(())
    }

    /// In the order they were added.
    #[wasm_bindgen(getter)]
    pub fn bodies(&self) -> Vec<Body> {
        self.0.borrow().bodies.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn gravity(&self) -> f32 {
        self.0.borrow().core.gravity
    }

    #[wasm_bindgen(setter)]
    pub fn set_gravity(&self, v: f32) {
        self.0.borrow_mut().core.gravity = v;
    }

    /// Lets the shapes that are in `frame` now push bodies aside.
    #[wasm_bindgen(js_name = setMoving)]
    pub fn set_moving(&self, frame: &Frame) {
        self.0.borrow_mut().with(|w| w.set_moving(&frame.0.borrow().solid));
    }

    /// Whether a body has room where it is.
    #[wasm_bindgen(js_name = isFree)]
    pub fn is_free(&self, body: &Body) -> bool {
        self.0.borrow().core.is_free(&body.0.borrow())
    }

    pub fn step(&self, seconds: f32) {
        self.0.borrow_mut().with(|w| w.step(seconds));
    }
}

/// Water, slime, lava or something of your own, between two corners of a `World`.
#[wasm_bindgen]
pub struct Liquid(RefCell<liquid::Liquid>);

fields! {
    Liquid:
    cloudy set_cloudy: f32,
    foam set_foam: f32,
    thick set_thick: f32,
    glows set_glows: bool,
    weight set_weight: f32,
    gravity set_gravity: f32,
    /// There are never more drops than this.
    limit set_limit: usize,
}

type Make = fn(&collide::World, Vec3, Vec3, f32) -> liquid::Liquid;

fn liquid(make: Make, world: &World, min: &[f32], max: &[f32], drop: f32) -> Res<Liquid> {
    let (min, max) = (v3(min)?, v3(max)?);
    // Anything else would need endless memory.
    if drop > 0.0 && drop.is_finite() && min.cmplt(max).all() {
        return Ok(Liquid(RefCell::new(make(&world.0.borrow().core, min, max, drop))));
    }
    Err(mistake("a liquid needs a drop above 0, and every number of min below that of max"))
}

#[wasm_bindgen]
impl Liquid {
    /// `drop` is the size of a drop in metres.
    pub fn water(
        world: &World, #[wasm_bindgen(unchecked_param_type = "Vec3")] min: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] max: &[f32],
        drop: f32,
    ) -> Res<Liquid> {
        liquid(liquid::Liquid::water, world, min, max, drop)
    }

    pub fn slime(
        world: &World, #[wasm_bindgen(unchecked_param_type = "Vec3")] min: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] max: &[f32],
        drop: f32,
    ) -> Res<Liquid> {
        liquid(liquid::Liquid::slime, world, min, max, drop)
    }

    pub fn lava(
        world: &World, #[wasm_bindgen(unchecked_param_type = "Vec3")] min: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] max: &[f32],
        drop: f32,
    ) -> Res<Liquid> {
        liquid(liquid::Liquid::lava, world, min, max, drop)
    }

    #[wasm_bindgen(getter)]
    pub fn color(&self) -> Vec<f32> {
        self.0.borrow().color.to_array().to_vec()
    }

    #[wasm_bindgen(setter)]
    pub fn set_color(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] v: &[f32]) -> Res<()> {
        self.0.borrow_mut().color = v3(v)?;
        Ok(())
    }

    pub fn fill(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] min: &[f32], #[wasm_bindgen(unchecked_param_type = "Vec3")] max: &[f32],
    ) -> Res<()> {
        self.0.borrow_mut().fill(v3(min)?, v3(max)?);
        Ok(())
    }

    /// Lets it run out of a round opening. Call it in every frame, with the seconds of the frame.
    pub fn pour(
        &self, #[wasm_bindgen(unchecked_param_type = "Vec3")] from: &[f32], radius: f32, #[wasm_bindgen(unchecked_param_type = "Vec3")] speed: &[f32],
        seconds: f32,
    ) -> Res<()> {
        self.0.borrow_mut().pour(v3(from)?, radius, v3(speed)?, seconds);
        Ok(())
    }

    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// How many drops there are.
    #[wasm_bindgen(getter)]
    pub fn count(&self) -> usize {
        self.0.borrow().drops().count()
    }

    /// Where the drops are: x, y and z of the first, then of the second, and so on.
    #[wasm_bindgen(getter)]
    pub fn drops(&self) -> Vec<f32> {
        self.0.borrow().drops().flat_map(|d| d.to_array()).collect()
    }

    /// How high it stands at this place, or `undefined`.
    pub fn height(&self, x: f32, z: f32) -> Option<f32> {
        self.0.borrow().height(x, z)
    }

    pub fn splash(&self, #[wasm_bindgen(unchecked_param_type = "Vec3")] at: &[f32], radius: f32, speed: f32) -> Res<()> {
        self.0.borrow_mut().splash(v3(at)?, radius, speed);
        Ok(())
    }

    /// Moves it on. The bodies of `world` push it aside, and it carries them.
    pub fn step(&self, seconds: f32, world: &World) {
        world.0.borrow_mut().with(|w| self.0.borrow_mut().step(seconds, &mut w.bodies));
    }

    /// Call `cx.look` before.
    pub fn draw(&self, frame: &Frame, light: &Light) {
        self.0.borrow().draw(&mut frame.0.borrow_mut(), light.0);
    }
}

fn key(name: &str) -> Res<app::Key> {
    key_named(name).ok_or_else(|| mistake(&format!("there is no key called {name:?}. Try \"w\", \"space\", \"up\", \"shift\", \"escape\" or \"f1\"")))
}

/// Keys and mouse. Keys have names such as "w", "7", "space", "up", "shift", or those of `KeyboardEvent.code`.
/// The first finger on a touch screen counts as the mouse.
#[wasm_bindgen]
pub struct Input(Rc<RefCell<app::Input>>);

#[wasm_bindgen]
impl Input {
    /// Whether the key is down.
    pub fn down(&self, key: &str) -> Res<bool> {
        Ok(self.0.borrow().down(self::key(key)?))
    }

    /// Whether the key went down since the last frame.
    pub fn pressed(&self, key: &str) -> Res<bool> {
        Ok(self.0.borrow().pressed(self::key(key)?))
    }

    /// Where WASD and the arrow keys want to go: to the right, and ahead. Never longer than 1.
    #[wasm_bindgen(getter)]
    pub fn wasd(&self) -> Vec<f32> {
        self.0.borrow().wasd().to_array().to_vec()
    }

    /// In pixels of the small picture.
    #[wasm_bindgen(getter)]
    pub fn mouse(&self) -> Vec<f32> {
        self.0.borrow().mouse().to_array().to_vec()
    }

    /// How far it went since the last frame.
    #[wasm_bindgen(getter, js_name = mouseMoved)]
    pub fn mouse_moved(&self) -> Vec<f32> {
        self.0.borrow().mouse_moved().to_array().to_vec()
    }

    /// How far it turned since the last frame, in lines. Away from you is above 0.
    #[wasm_bindgen(getter)]
    pub fn wheel(&self) -> f32 {
        self.0.borrow().wheel()
    }

    #[wasm_bindgen(getter, js_name = mouseDown)]
    pub fn mouse_down(&self) -> bool {
        self.0.borrow().mouse_down()
    }

    /// Whether the left button went down since the last frame.
    #[wasm_bindgen(getter)]
    pub fn clicked(&self) -> bool {
        self.0.borrow().clicked()
    }

    #[wasm_bindgen(getter, js_name = rightDown)]
    pub fn right_down(&self) -> bool {
        self.0.borrow().right_down()
    }

    #[wasm_bindgen(getter, js_name = rightClicked)]
    pub fn right_clicked(&self) -> bool {
        self.0.borrow().right_clicked()
    }
}

/// What changes from frame to frame.
#[derive(Default)]
struct Now {
    time: Cell<f32>,
    seconds: Cell<f32>,
    size: Cell<(f32, f32)>,
    quit: Cell<bool>,
}

/// What you get for every frame.
#[wasm_bindgen]
pub struct Context {
    now: Rc<Now>,
    core: Rc<RefCell<gfx::Frame>>,
    // Made once, so that frames leave little behind to clean up.
    gfx: JsValue,
    frame: JsValue,
    input: JsValue,
}

#[wasm_bindgen]
impl Context {
    /// The renderer, for loading more while the program runs.
    #[wasm_bindgen(getter, unchecked_return_type = "Gfx")]
    pub fn gfx(&self) -> JsValue {
        self.gfx.clone()
    }

    /// What to draw. It is empty at the start of each frame.
    #[wasm_bindgen(getter, unchecked_return_type = "Frame")]
    pub fn frame(&self) -> JsValue {
        self.frame.clone()
    }

    #[wasm_bindgen(getter, unchecked_return_type = "Input")]
    pub fn input(&self) -> JsValue {
        self.input.clone()
    }

    /// Seconds since the first frame.
    #[wasm_bindgen(getter)]
    pub fn time(&self) -> f32 {
        self.now.time.get()
    }

    /// Seconds since the last frame, at most 0.1. Multiply speeds by it.
    #[wasm_bindgen(getter)]
    pub fn seconds(&self) -> f32 {
        self.now.seconds.get()
    }

    /// Width and height of the small picture, in pixels.
    #[wasm_bindgen(getter)]
    pub fn size(&self) -> Vec<f32> {
        let (w, h) = self.now.size.get();
        vec![w, h]
    }

    /// Takes this frame from `camera`. Call it before glows, beams and liquids.
    pub fn look(&self, camera: &Camera) {
        self.core.borrow_mut().look(&camera.0, self.now.size.get());
    }

    /// For text and boxes in front of everything.
    pub fn ui(&self) -> Ui {
        let (w, h) = self.now.size.get();
        Ui { frame: self.core.clone(), w, h }
    }

    /// Stops after this frame.
    pub fn quit(&self) {
        self.now.quit.set(true);
    }
}

/// What stays between frames.
struct Shell {
    state: JsValue,
    context: JsValue,
    now: Rc<Now>,
    frame: Rc<RefCell<gfx::Frame>>,
    input: Rc<RefCell<app::Input>>,
    waiting: Rc<RefCell<Waiting>>,
}

/// Loads what was asked for since the last time.
fn load(waiting: &RefCell<Waiting>, gfx: &mut gfx::Gfx) -> Result<(), String> {
    let w = waiting.take();
    if let Some(t) = w.textures {
        gfx.load_textures(&t)?;
    }
    for f in &w.filters {
        gfx.add_filter(f)?;
    }
    w.level.map_or(Ok(()), |l| gfx.set_level(&l))
}

/// A canvas that fills the page.
fn new_canvas() -> Result<HtmlCanvasElement, JsValue> {
    let page = web_sys::window().and_then(|w| w.document()).ok_or_else(|| mistake("hotn needs a web page to draw on"))?;
    let canvas: HtmlCanvasElement = page.create_element("canvas")?.unchecked_into();
    canvas.style().set_css_text("position: fixed; inset: 0; width: 100%; height: 100%; outline: none; touch-action: none; image-rendering: pixelated");
    page.body().ok_or_else(|| mistake("the page has no body yet"))?.append_child(&canvas)?;
    Ok(canvas)
}

#[wasm_bindgen(skip_typescript)]
pub fn run(start: JsValue, draw: JsValue, options: JsValue) -> Result<Promise, JsValue> {
    let start = match start {
        s if s.is_null_or_undefined() => None,
        s => Some(s.dyn_into::<Function>().map_err(|_| mistake("start has to be a function or null"))?),
    };
    let draw: Function = draw.dyn_into().map_err(|_| mistake("draw has to be a function"))?;
    let given = if options.is_object() { js_sys::Reflect::get(&options, &"canvas".into())? } else { JsValue::UNDEFINED };
    let (canvas, ours) = if given.is_null_or_undefined() {
        (new_canvas()?, true)
    } else {
        (given.dyn_into::<HtmlCanvasElement>().map_err(|_| mistake("options.canvas is not a canvas"))?, false)
    };

    // What your functions threw, to hand it on as it is.
    let thrown: Rc<RefCell<Option<JsValue>>> = Rc::default();
    let (first, later) = (thrown.clone(), thrown.clone());
    let begin = move |g: &mut gfx::Gfx| -> Result<Shell, String> {
        let waiting: Rc<RefCell<Waiting>> = Rc::default();
        let gfx = JsValue::from(Gfx { waiting: waiting.clone(), gpu_name: g.gpu_name.clone(), filters: Cell::new(0) });
        let state = start.map_or(Ok(JsValue::UNDEFINED), |s| s.call1(&JsValue::NULL, &gfx)).map_err(|e| {
            *first.borrow_mut() = Some(e);
            String::new()
        })?;
        if state.is_instance_of::<Promise>() {
            return Err("start cannot be async. Load what you need before you call run".into());
        }
        load(&waiting, g)?;
        let (now, frame, input): (Rc<Now>, Rc<RefCell<gfx::Frame>>, Rc<RefCell<app::Input>>) = Default::default();
        let context = Context {
            now: now.clone(), core: frame.clone(), gfx, frame: Frame(frame.clone()).into(), input: Input(input.clone()).into(),
        };
        Ok(Shell { state, context: context.into(), now, frame, input, waiting })
    };
    let every = move |shell: &mut Shell, cx: &mut app::Context| {
        shell.now.time.set(cx.time);
        shell.now.seconds.set(cx.seconds);
        shell.now.size.set(cx.size());
        shell.input.borrow_mut().clone_from(cx.input);
        // JavaScript fills the engine's frame, and gets last frame's lists back to empty.
        std::mem::swap(&mut *shell.frame.borrow_mut(), cx.frame);
        let result = draw.call2(&JsValue::NULL, &shell.state, &shell.context);
        std::mem::swap(&mut *shell.frame.borrow_mut(), cx.frame);
        let result = result.and_then(|_| load(&shell.waiting, cx.gfx).map_err(|e| mistake(&e).into()));
        if let Err(e) = result {
            *later.borrow_mut() = Some(e);
            shell.now.quit.set(true);
        }
        if shell.now.quit.get() {
            cx.quit();
        }
    };

    let mut settle = None;
    let promise = Promise::new(&mut |done, fail| settle = Some((done, fail)));
    let (done, fail) = settle.ok_or_else(|| mistake("no promise"))?;
    let page = canvas.clone();
    let ended = move |result: Result<(), String>| {
        if ours {
            page.remove();
        }
        let _ = match (thrown.take(), result) {
            (Some(e), _) => fail.call1(&JsValue::NULL, &e),
            (None, Err(e)) => fail.call1(&JsValue::NULL, &mistake(&e).into()),
            (None, Ok(())) => done.call0(&JsValue::NULL),
        };
    };
    App::new("hotn").canvas(canvas).ended(ended).run(begin, every).map_err(|e| mistake(&e))?;
    Ok(promise)
}
