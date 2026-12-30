//! What a frame is made of, and [`Gfx`], which draws it. The scene is drawn into a small picture, which a
//! second pass scales up. `Gfx` uses Vulkan, and WebGPU or WebGL 2 in browsers.
//!
//! Fill a [`Frame`] and draw it, over and over. This saves one picture without a window:
//!
//! ```no_run
//! use hotn::prelude::*;
//! # fn main() -> Result<(), String> {
//! let mut gfx = Gfx::offscreen((1280, 720))?;
//! let mut frame = Frame::default();
//! frame.look(&Camera::new(vec3(2.0, 1.5, 4.0), Vec3::ZERO), gfx.small_size());
//! frame.shapes(Light::day()).block(Vec3::ZERO, Vec3::ONE, WHITE, vec3(1.0, 0.4, 0.3));
//! let rgba: Vec<u8> = gfx.picture(&mut frame)?;
//! # Ok(())
//! # }
//! ```

use crate::camera::Camera;
use crate::font::{HALO, WHITE};
use crate::mesh::{beam, cone, sprite, Builder, Level, Light, Ui};
use glam::{Mat4, Vec3, Vec4};

#[cfg(not(target_arch = "wasm32"))]
pub use crate::vulkan::Gfx;
#[cfg(target_arch = "wasm32")]
pub use crate::web::Gfx;

/// Width and height of a texture layer in texels.
pub const TEX_SIZE: usize = 128;
/// How many lights a frame has room for, spotlights included.
pub const MAX_LIGHTS: usize = 24;
pub(crate) const MAX_DYNAMIC: usize = 400_000;
/// Width and height of the shadow map.
pub(crate) const SHADOW_SIZE: u32 = 2048;

// Flags for `Vertex::tex`. Combine them with a texture layer: `TILES | MIRROR`.

/// Uses `Globals::gun_proj` instead of `view_proj`, for things held close to the camera.
pub const GUN: u32 = 1024;
/// The position is in pixels of the small picture. [`Ui`] sets it for you.
pub const UI: u32 = 2048;
/// The texture's alpha says how much it glows, not how transparent it is.
pub const GLOW: u32 = 4096;
/// Shines by itself: ignores lights and shadows, and shows further through fog.
pub const EMISSIVE: u32 = 8192;
/// The infection can overwrite it. See the guide.
pub const WORLD: u32 = 16384;
/// Alpha is blended instead of cut off at a half. For [`Frame::add`] and [`Frame::blend`].
pub const SOFT: u32 = 32768;
/// Far away: no fog, casts no shadow, and is not solid.
pub const SKY: u32 = 65536;
/// Reflects where it lies on the plane given to [`Globals::set_mirror`].
pub const MIRROR: u32 = 131072;
/// The skin of a [`Liquid`](crate::liquid::Liquid), which has its own shine. `uv` says which way it faces.
pub const LIQUID: u32 = 262144;
/// Eight bits of `tex` from this one on say how much a [`LIQUID`] reflects.
pub(crate) const REFLECTS: u32 = 20;

/// A corner of a triangle. Three in a row make one, counter-clockwise as seen from its front.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    /// Metres, with Y up. Pixels with the flag [`UI`].
    pub pos: [f32; 3],
    /// Place in the texture. 0 to 1 is all of it, and beyond that it repeats.
    pub uv: [f32; 2],
    /// Texture layer, plus flags such as [`EMISSIVE`].
    pub tex: u32,
    /// Multiplies the texture. Linear, and may go above 1. The last value is alpha.
    pub color: [f32; 4],
}

/// A corner of the level mesh, which holds the clean and the ruined city at once.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LevelVertex {
    pub(crate) pos: [f32; 3],
    uv: [f32; 2],
    pub(crate) tex: u32,
    /// Light, and when it changes. Half precision, like the two below.
    color: [u16; 4],
    /// Light after the change, then 1 if snow can settle here, plus 2 if it falls when it goes.
    color2: [u16; 4],
    /// Drawn from the first level of ruin up to the second.
    life: [u16; 2],
}

impl From<Vertex> for LevelVertex {
    /// A plain corner that never changes. Snow can settle on it.
    fn from(v: Vertex) -> LevelVertex {
        let color = [v.color[0], v.color[1], v.color[2]];
        LevelVertex::new(v.pos, v.uv, v.tex, color, color, 9.0, [0.0, 9.0], 1.0)
    }
}

impl LevelVertex {
    /// A corner that can change as the level falls to ruin. For one that does not, `LevelVertex::from(vertex)`
    /// is easier.
    ///
    /// The colour goes from `color` to `color2` at the level of ruin `turn`. It is drawn from the level
    /// `life[0]` up to `life[1]`. `extra` is 1 if snow can settle here, plus 2 if it falls when it goes.
    #[allow(clippy::too_many_arguments)]
    pub fn new(pos: [f32; 3], uv: [f32; 2], tex: u32, color: [f32; 3], color2: [f32; 3], turn: f32, life: [f32; 2], extra: f32) -> LevelVertex {
        let ([r, g, b], [r2, g2, b2]) = (color, color2);
        LevelVertex { pos, uv, tex, color: [r, g, b, turn].map(half), color2: [r2, g2, b2, extra].map(half), life: life.map(half) }
    }

    /// Its life, exactly as the shader sees it.
    pub(crate) fn life(&self) -> (f32, f32) {
        (unhalf(self.life[0]), unhalf(self.life[1]))
    }

    pub(crate) fn falls(&self) -> bool {
        unhalf(self.color2[3]) > 1.5
    }
}

/// A number in 16 bits, rounded to the nearest. Tiny values become zero.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let rounded = (bits & 0x7FFF_FFFF) + 0x1000;
    let exp = (rounded >> 23) as i32 - 112;
    match exp {
        ..=0 => sign,
        31.. => sign | 0x7BFF,
        _ => sign | (exp as u16) << 10 | (rounded >> 13 & 0x3FF) as u16,
    }
}

/// Undoes `half`.
fn unhalf(h: u16) -> f32 {
    let (sign, rest) = ((h as u32 & 0x8000) << 16, h as u32 & 0x7FFF);
    f32::from_bits(sign | if rest == 0 { 0 } else { (rest << 13) + (112 << 23) })
}

/// What holds for a whole frame: camera, fog, lights and screen effects.
///
/// The methods fill in the fields, which are laid out as the shaders want them. You only need the fields for what
/// has no method. Everything starts over with each [`Frame::clear`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Globals {
    /// Camera. [`Frame::look`] fills it in.
    pub view_proj: Mat4,
    /// Camera for vertices with the flag [`GUN`].
    pub gun_proj: Mat4,
    /// Where the camera is, then the time in seconds.
    pub cam: [f32; 4],
    /// Colour of fog and background.
    pub fog: [f32; 4],
    /// Where the fog starts and where it hides everything. `Gfx::draw` fills in the rest.
    pub params: [f32; 4],
    /// How broken the level is, wobble, texture warp, light count.
    pub virus: [f32; 4],
    /// Circle count and soft edge of the infected areas, and how much snow lies.
    pub spread: [f32; 4],
    /// Infected areas: x, z and radius.
    pub circles: [[f32; 4]; 8],
    /// An area the infection stays out of: x, z, radius, strength.
    pub refuge: [f32; 4],
    /// Place and radius of each light.
    pub light_pos: [[f32; 4]; MAX_LIGHTS],
    /// Colour of each light.
    pub light_col: [[f32; 4]; MAX_LIGHTS],
    /// Screen effects. The methods from [`Globals::set_scanlines`] on fill them in.
    pub post: [[f32; 4]; 4],
    /// World to shadow map. `set_sun` fills in this and `sun`.
    pub sun_proj: Mat4,
    /// Direction towards the sun, and how dark its shadows are.
    pub sun: [f32; 4],
    /// `Gfx::draw` fills this in.
    pub mirror_proj: Mat4,
    /// The mirror plane, as normal and offset. `set_mirror` fills it in.
    pub mirror: [f32; 4],
    /// How much the mirror shows, the size of a shadow map texel in metres, puddles and ripple.
    pub shine: [f32; 4],
    /// Where each spotlight points and the cosine of its half angle. Zero for lights that shine all round.
    pub light_dir: [[f32; 4]; MAX_LIGHTS],
    /// Set by `set_shading`.
    pub gloss: [f32; 4],
    /// Set by `set_bloom`.
    pub bloom: [f32; 4],
    /// Which filter, its strength and its size, then four values for one of your own. `set_filter` and the methods
    /// next to it fill them in.
    pub look: [[f32; 4]; 2],
    /// `Gfx::draw` fills this in.
    pub pool_proj: Mat4,
    /// The height that liquids reflect at, and how much of the picture is about them. `Liquid::draw` fills it in.
    pub pool: [f32; 4],
}

impl Globals {
    /// Seconds since the start. Water, fire and noise move with it.
    pub fn set_time(&mut self, seconds: f32) {
        self.cam[3] = seconds;
    }

    /// Fog, which is also the background. It starts `from` metres away, and hides everything at `to`.
    pub fn set_fog(&mut self, color: Vec3, from: f32, to: f32) {
        self.fog = color.extend(0.0).into();
        (self.params[0], self.params[1]) = (from, to);
    }

    /// How much snow lies on the level, from 0 to 1.
    pub fn set_snow(&mut self, amount: f32) {
        self.spread[2] = amount.clamp(0.0, 1.0);
    }

    /// Dark lines as on an old screen, from 0 to 1. 0.3 is a good start.
    pub fn set_scanlines(&mut self, strength: f32) {
        self.post[0][1] = strength;
    }

    /// Pulls red and blue apart, from 0 to 1.
    pub fn set_color_split(&mut self, strength: f32) {
        self.post[0][0] = strength;
    }

    /// Shifts strips of the picture sideways, from 0 to 1.
    pub fn set_tearing(&mut self, strength: f32) {
        self.post[0][2] = strength;
    }

    /// Makes the pixels this many times larger. 1 is normal.
    pub fn set_blocks(&mut self, size: f32) {
        self.post[0][3] = size;
    }

    /// Grain that moves, from 0 to 1.
    pub fn set_noise(&mut self, strength: f32) {
        self.post[1][0] = strength;
    }

    /// Lets the picture run through upwards, as a badly tuned television does. 1 is one full height.
    pub fn set_roll(&mut self, heights: f32) {
        self.post[1][1] = heights;
    }

    /// Red edges, for when someone gets hurt. From 0 to 1.
    pub fn set_red_edges(&mut self, strength: f32) {
        self.post[1][2] = strength;
    }

    /// Fades to black. 0 is the full picture, 1 is black.
    pub fn set_fade(&mut self, amount: f32) {
        self.post[1][3] = amount;
    }

    /// Dips the picture in one colour, from 0 for not at all to 1.
    pub fn set_tint(&mut self, color: Vec3, amount: f32) {
        self.post[2] = color.extend(amount).into();
    }

    /// 1 is normal, 2 is twice as bright.
    pub fn set_brightness(&mut self, brightness: f32) {
        self.post[3][1] = brightness;
    }

    /// Adds a light that shines all round. False if there are `MAX_LIGHTS` already.
    pub fn add_light(&mut self, pos: Vec3, radius: f32, color: Vec3) -> bool {
        self.push_light(pos, radius, color, [0.0; 4])
    }

    /// Adds a spotlight. `angle` is from the middle of its cone to the edge, in radians and less than
    /// half a turn. False if there are `MAX_LIGHTS` already.
    pub fn add_spot(&mut self, pos: Vec3, dir: Vec3, radius: f32, angle: f32, color: Vec3) -> bool {
        let d = dir.normalize();
        self.push_light(pos, radius, color, [d.x, d.y, d.z, angle.cos()])
    }

    fn push_light(&mut self, pos: Vec3, radius: f32, color: Vec3, dir: [f32; 4]) -> bool {
        let i = self.virus[3] as usize;
        if i >= MAX_LIGHTS {
            return false;
        }
        self.light_pos[i] = pos.extend(radius).into();
        self.light_col[i] = color.extend(0.0).into();
        self.light_dir[i] = dir;
        self.virus[3] = (i + 1) as f32;
        true
    }

    /// Makes lights care about the shape of things. With `facing` at 1, surfaces turned away from a light
    /// get nothing from it, and at 0 all sides get the same. `highlight` is the strength of the bright spot
    /// where a surface throws a light back at the camera, and a higher `sharpness` (8 to 100) makes it smaller.
    pub fn set_shading(&mut self, facing: f32, highlight: f32, sharpness: f32) {
        self.gloss = [facing, highlight, sharpness, 0.0];
    }

    /// Lets bright parts of the picture glow. `from` is how bright a pixel has to be, from 0 to 1.
    pub fn set_bloom(&mut self, strength: f32, from: f32) {
        self.bloom = [strength, from.clamp(0.0, 0.99), 0.0, 0.0];
    }

    /// Lets a sun cast shadows within `radius` metres of `center`. `dir` points towards the sun, and
    /// should match the light that the vertex colours were made with. `dark` is 0 for no shadows
    /// and 1 for black ones. A smaller radius gives finer shadows.
    pub fn set_sun(&mut self, dir: Vec3, center: Vec3, radius: f32, dark: f32) {
        let dir = dir.normalize();
        let up = if dir.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        let view = Mat4::look_to_rh(Vec3::ZERO, -dir, up);
        // Moving in whole texels keeps the edges from crawling when the centre follows a camera.
        let texel = 2.0 * radius / SHADOW_SIZE as f32;
        let c = view.transform_point3(center);
        let (x, y) = ((c.x / texel).round() * texel, (c.y / texel).round() * texel);
        let deep = radius * 3.0;
        self.sun_proj = Mat4::orthographic_rh(x - radius, x + radius, y - radius, y + radius, -c.z - deep, -c.z + deep) * view;
        self.sun = [dir.x, dir.y, dir.z, dark];
        self.shine[1] = texel;
    }

    /// Makes surfaces with the `MIRROR` flag reflect where they lie on the plane through `point`.
    /// `normal` is the side it reflects on. `strength` goes from 0 to 1, and slanted views show more.
    pub fn set_mirror(&mut self, point: Vec3, normal: Vec3, strength: f32) {
        let n = normal.normalize();
        self.mirror = [n.x, n.y, n.z, -n.dot(point)];
        self.shine[0] = strength;
    }

    /// Breaks the mirror into puddles on level ground, for wet streets. `coverage` is about how much of the
    /// ground is under water, from 0 (the default: all of it mirrors evenly) to 1. `ripple` is how far the
    /// reflection trembles, in pixels of the small picture.
    pub fn set_puddles(&mut self, coverage: f32, ripple: f32) {
        self.shine[2] = coverage.clamp(0.0, 1.0);
        self.shine[3] = ripple.max(0.0);
    }

    /// The top of the liquid that reflects, as a mirror plane.
    pub(crate) fn pool_plane(&self) -> [f32; 4] {
        [0.0, 1.0, 0.0, -self.pool[0]]
    }

    /// The same, but with the top of the liquid in place of the mirror, to draw what that reflects.
    pub(crate) fn at_pool(&self) -> Globals {
        Globals { mirror: self.pool_plane(), mirror_proj: self.pool_proj, ..*self }
    }

    /// Flips the world over at a plane. None if the camera is behind it.
    fn mirrored(&self, [x, y, z, w]: [f32; 4]) -> Option<Mat4> {
        let n = Vec3::new(x, y, z);
        if n.dot(Vec3::new(self.cam[0], self.cam[1], self.cam[2])) + w <= 0.0 {
            return None;
        }
        let axis = |v: Vec3| (v - 2.0 * n.dot(v) * n).extend(0.0);
        Some(Mat4::from_cols(axis(Vec3::X), axis(Vec3::Y), axis(Vec3::Z), (-2.0 * w * n).extend(1.0)))
    }
}

impl Default for Globals {
    fn default() -> Self {
        Globals {
            view_proj: Mat4::IDENTITY,
            gun_proj: Mat4::IDENTITY,
            cam: [0.0; 4],
            fog: [0.0; 4],
            params: [10.0, 60.0, 0.0, 0.0],
            virus: [0.0; 4],
            spread: [0.0, 1.0, 0.0, 0.0],
            circles: [[0.0; 4]; 8],
            refuge: [0.0; 4],
            light_pos: [[0.0; 4]; MAX_LIGHTS],
            light_col: [[0.0; 4]; MAX_LIGHTS],
            post: [[0.0; 4], [0.0; 4], [0.0; 4], [0.0, 1.0, 1.0, 0.0]],
            sun_proj: Mat4::IDENTITY,
            sun: [0.0; 4],
            mirror_proj: Mat4::IDENTITY,
            mirror: [0.0, 1.0, 0.0, 0.0],
            shine: [0.0; 4],
            light_dir: [[0.0; 4]; MAX_LIGHTS],
            gloss: [0.0; 4],
            bloom: [0.0; 4],
            look: [[0.0; 4]; 2],
            pool_proj: Mat4::IDENTITY,
            pool: [0.0; 4],
        }
    }
}

/// Everything in one picture, as lists of triangles.
///
/// Call [`Frame::clear`] first, then [`Frame::look`], and then add what you like, in any order. The methods here
/// fill the lists for you, and you can push your own triangles too.
///
/// ```
/// use hotn::prelude::*;
/// let mut frame = Frame::default();
/// frame.look(&Camera::new(vec3(0.0, 2.0, 5.0), Vec3::ZERO), (480.0, 270.0));
/// frame.lamp(vec3(1.0, 2.0, 0.0), 6.0, vec3(2.0, 1.2, 0.5));
/// frame.shapes(Light::night()).block(Vec3::ZERO, Vec3::ONE, WHITE, Vec3::ONE);
/// frame.overlay((480.0, 270.0)).label(8.0, 8.0, 1.0, [1.0; 4], "hello");
/// assert_eq!(frame.solid.len(), 36);
/// ```
#[derive(Default)]
pub struct Frame {
    /// Camera, fog, lights and screen effects.
    pub globals: Globals,
    /// Parts of the level mesh to draw, as (first index, count).
    pub level: Vec<(u32, u32)>,
    /// More parts of it that the camera does not see, but that cast shadows or show in the mirror.
    pub level_unseen: Vec<(u32, u32)>,
    /// Opaque. Texels with less than half the alpha are cut out.
    pub solid: Vec<Vertex>,
    /// Added to the picture: glows, beams, sparks.
    pub add: Vec<Vertex>,
    /// Alpha blended: smoke.
    pub blend: Vec<Vertex>,
    /// Opaque things held close to the camera, which never poke into walls. They need the flag [`GUN`].
    pub gun: Vec<Vertex>,
    /// The same, added to the picture.
    pub gun_add: Vec<Vertex>,
    /// In front of everything. [`Frame::overlay`] fills it.
    pub ui: Vec<Vertex>,
}

impl Frame {
    /// Takes the picture from `camera`. `size` is [`Gfx::small_size`]. Call it before the methods below, because
    /// glows turn to face the camera.
    pub fn look(&mut self, camera: &Camera, size: (f32, f32)) {
        let g = &mut self.globals;
        g.view_proj = camera.matrix(size);
        g.cam = camera.eye.extend(g.cam[3]).into();
    }

    /// For boxes and other shapes that move or change. What stands still is faster in a [`Level`].
    pub fn shapes(&mut self, light: Light) -> Builder<'_> {
        Builder::new(&mut self.solid, light)
    }

    /// Draws the whole level that [`Gfx::set_level`] got. What is out of view costs next to nothing.
    pub fn draw_level(&mut self) {
        self.level.push((0, u32::MAX));
    }

    /// For text and boxes in front of everything. `size` is [`Gfx::small_size`].
    pub fn overlay(&mut self, size: (f32, f32)) -> Ui<'_> {
        Ui { out: &mut self.ui, w: size.0, h: size.1 }
    }

    /// A round, soft glow, `size` metres from its middle to its edge.
    pub fn glow(&mut self, at: Vec3, size: f32, color: Vec3) {
        let (right, up) = self.facing();
        sprite(&mut self.add, right, up, at, size, 0.0, HALO | SOFT | EMISSIVE, color.extend(1.0));
    }

    /// What is to the right and up in the picture.
    fn facing(&self) -> (Vec3, Vec3) {
        let m = &self.globals.view_proj;
        (m.row(0).truncate().normalize_or(Vec3::X), -m.row(1).truncate().normalize_or(Vec3::NEG_Y))
    }

    /// A square that faces the camera, `size` metres from its middle to its edges and turned by `spin`. It hides what
    /// is behind it as far as its alpha says, so with the texture [`HALO`] it is a puff of smoke. Draw what is
    /// further away first.
    pub fn sprite(&mut self, at: Vec3, size: f32, spin: f32, tex: u32, color: Vec4) {
        let (right, up) = self.facing();
        sprite(&mut self.blend, right, up, at, size, spin, tex | SOFT, color);
    }

    /// A glowing line, for lasers and sparks. `width` is in metres.
    pub fn beam(&mut self, from: Vec3, to: Vec3, width: f32, color: Vec3) {
        let [x, y, z, _] = self.globals.cam;
        beam(&mut self.add, Vec3::new(x, y, z), from, to, width / 2.0, WHITE | SOFT | EMISSIVE, color.extend(1.0));
    }

    /// A light that you can see: it shines `radius` metres far, and has a glow. For one without, use
    /// [`Globals::add_light`]. False if there are [`MAX_LIGHTS`] already; then only the glow is there.
    pub fn lamp(&mut self, at: Vec3, radius: f32, color: Vec3) -> bool {
        self.glow(at, radius * 0.16, color * 0.6);
        self.globals.add_light(at, radius, color)
    }

    /// A spotlight with a visible beam, that hangs at `at` and points to `to`. `angle` is from the middle of the
    /// beam to its edge, in radians. False if there are [`MAX_LIGHTS`] already; then only the beam is there.
    pub fn spotlight(&mut self, at: Vec3, to: Vec3, angle: f32, color: Vec3) -> bool {
        let (dir, [x, y, z, _]) = (to - at, self.globals.cam);
        let far = dir.length();
        cone(&mut self.add, Vec3::new(x, y, z), at, dir, far, angle, WHITE | SOFT | EMISSIVE, (color * 0.22).extend(1.0));
        self.glow(at, 0.4, color);
        self.globals.add_spot(at, dir, far * 1.8, angle, color * 2.5)
    }

    /// Empties everything, to start the next frame.
    pub fn clear(&mut self) {
        for list in [&mut self.solid, &mut self.add, &mut self.blend, &mut self.gun, &mut self.gun_add, &mut self.ui] {
            list.clear();
        }
        self.level.clear();
        self.level_unseen.clear();
        self.globals = Globals::default();
    }

    /// Fills in what depends on the output. Says whether the mirror is on, and whether a
    /// liquid reflects.
    pub(crate) fn prepare(&mut self, small: (u32, u32), scale: u32, linear: bool) -> (bool, bool) {
        let g = &mut self.globals;
        g.params[2] = small.0 as f32;
        g.params[3] = small.1 as f32;
        g.post[3][0] = linear as u32 as f32;
        g.post[3][2] = scale as f32;
        let mirror = if g.shine[0] > 0.0 { g.mirrored(g.mirror) } else { None };
        match mirror {
            Some(m) => g.mirror_proj = g.view_proj * m,
            None => g.shine[0] = 0.0,
        }
        let pool = if g.pool[1] > 0.0 { g.mirrored(g.pool_plane()) } else { None };
        match pool {
            Some(m) => g.pool_proj = g.view_proj * m,
            None => g.pool[1] = 0.0,
        }
        (mirror.is_some(), pool.is_some())
    }

    /// Hands the vertex lists to `copy` with the vertex that each starts at, and returns where they are.
    pub(crate) fn pack(&self, mut copy: impl FnMut(usize, &[Vertex])) -> Packed {
        let mut used = 0;
        let mut put = |list: &[Vertex]| {
            let n = list.len().min(MAX_DYNAMIC - used) / 3 * 3;
            copy(used, &list[..n]);
            used += n;
            ((used - n) as u32, n as u32)
        };
        // The interface goes in first so that it is never the part that runs out of room.
        Packed {
            ui: put(&self.ui), gun: put(&self.gun), gun_add: put(&self.gun_add),
            solid: put(&self.solid), add: put(&self.add), blend: put(&self.blend),
        }
    }
}

/// Where each list is in the vertex buffer, as (first vertex, count).
pub(crate) struct Packed {
    pub ui: (u32, u32),
    pub gun: (u32, u32),
    pub gun_add: (u32, u32),
    pub solid: (u32, u32),
    pub add: (u32, u32),
    pub blend: (u32, u32),
}

impl Gfx {
    /// Loads your textures after the ones that come with hotn, and returns the layer of your first. Make them with
    /// [`crate::texture`]. This replaces what was loaded before.
    ///
    /// ```no_run
    /// # use hotn::prelude::*;
    /// # fn load(gfx: &mut Gfx) -> Result<(), String> {
    /// let tiles = gfx.load_textures(&[
    ///     texture::checker([230; 3], [90; 3], 4),
    ///     texture::checker([200, 60, 50], [150, 40, 40], 8),
    /// ])?;
    /// let rug = tiles + 1;
    /// # Ok(())
    /// # }
    /// ```
    pub fn load_textures(&mut self, own: &[Vec<u8>]) -> R<u32> {
        let mut all = crate::font::textures();
        let first = all.len() as u32;
        all.extend_from_slice(own);
        self.set_textures(&all)?;
        Ok(first)
    }

    /// Replaces the level: everything that stands still. Draw it with [`Frame::draw_level`].
    pub fn set_level(&mut self, level: &Level) -> R<()> {
        self.set_static(&level.vertices, &level.indices)
    }
}

/// Finds mistakes that would be hard to understand later.
pub(crate) fn check_layers(layers: &[Vec<u8>]) -> R<()> {
    if layers.is_empty() || layers.len() > 1024 {
        return Err(format!("{} texture layers, but there have to be 1 to 1024", layers.len()));
    }
    match layers.iter().position(|l| l.len() != TEX_SIZE * TEX_SIZE * 4) {
        Some(i) => Err(format!("texture layer {i} has {} bytes, but {TEX_SIZE} x {TEX_SIZE} RGBA8 texels need {}", layers[i].len(), TEX_SIZE * TEX_SIZE * 4)),
        None => Ok(()),
    }
}

pub(crate) type R<T> = Result<T, String>;

pub(crate) fn err<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Size of the small picture, and how many times larger the output is. Whole numbers keep every pixel
/// square and the same size.
pub(crate) fn small_picture(w: u32, h: u32) -> ((u32, u32), u32) {
    let scale = ((h as f32 / 270.0).round() as u32).max(1);
    ((w.div_ceil(scale), h.div_ceil(scale)), scale)
}

/// For each texture layer, whether it has no holes. The shader cuts away what has less than half the
/// alpha. Smaller mips are averages, so they follow.
pub(crate) fn without_holes(layers: &[Vec<u8>]) -> Vec<bool> {
    layers.iter().map(|l| l.chunks_exact(4).all(|p| p[3] >= 128)).collect()
}

/// All sizes of a texture, from `TEX_SIZE` down to one texel.
pub(crate) fn mips(base: &[u8], layer: usize) -> Vec<Vec<u8>> {
    assert_eq!(base.len(), TEX_SIZE * TEX_SIZE * 4, "texture layer {layer} has the wrong size");
    let mut out = vec![base.to_vec()];
    let mut size = TEX_SIZE;
    while size > 1 {
        out.push(half_size(out.last().unwrap(), size));
        size /= 2;
    }
    out
}


/// Averages 2x2 texels. Colour is weighted by alpha, so cut-out edges do not pick up dark fringes.
fn half_size(src: &[u8], size: usize) -> Vec<u8> {
    let half = size / 2;
    let mut out = Vec::with_capacity(half * half * 4);
    for y in 0..half {
        for x in 0..half {
            let at = |dx: usize, dy: usize| {
                let i = ((y * 2 + dy) * size + x * 2 + dx) * 4;
                [src[i] as u32, src[i + 1] as u32, src[i + 2] as u32, src[i + 3] as u32]
            };
            let px = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            let alpha: u32 = px.iter().map(|p| p[3]).sum();
            for c in 0..3 {
                let v = if alpha == 0 {
                    px.iter().map(|p| p[c]).sum::<u32>() / 4
                } else {
                    px.iter().map(|p| p[c] * p[3]).sum::<u32>() / alpha
                };
                out.push(v as u8);
            }
            out.push((alpha / 4) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{half, unhalf};

    #[test]
    fn half_numbers() {
        for (v, h) in [(0.0, 0), (1.0, 0x3C00), (-2.0, 0xC000), (0.5, 0x3800), (9.0, 0x4880), (3.6, 0x4333), (1e9, 0x7BFF)] {
            assert_eq!(half(v), h, "{v}");
            assert_eq!(half(unhalf(h)), h, "{v}");
        }
    }
}
