//! What a frame is made of, and `Gfx`, which draws it. The scene is drawn into a small picture, which a
//! second pass scales up. `Gfx` uses Vulkan, and WebGPU or WebGL 2 in browsers.

use glam::{Mat4, Vec3};

#[cfg(not(target_arch = "wasm32"))]
pub use crate::vulkan::Gfx;
#[cfg(target_arch = "wasm32")]
pub use crate::web::Gfx;

pub const TEX_SIZE: usize = 128;
pub const MAX_LIGHTS: usize = 24;
pub(crate) const MAX_DYNAMIC: usize = 400_000;
/// Width and height of the shadow map.
pub(crate) const SHADOW_SIZE: u32 = 2048;

pub const GUN: u32 = 1024;
pub const UI: u32 = 2048;
pub const GLOW: u32 = 4096;
pub const EMISSIVE: u32 = 8192;
pub const WORLD: u32 = 16384;
pub const SOFT: u32 = 32768;
pub const SKY: u32 = 65536;
/// Reflects where it lies on the plane given to [`Globals::set_mirror`].
pub const MIRROR: u32 = 131072;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub tex: u32,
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

impl LevelVertex {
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Globals {
    pub view_proj: Mat4,
    pub gun_proj: Mat4,
    pub cam: [f32; 4],
    pub fog: [f32; 4],
    pub params: [f32; 4],
    /// How broken the level is, wobble, texture warp, light count.
    pub virus: [f32; 4],
    /// Circle count and soft edge of the infected areas, and how much snow lies.
    pub spread: [f32; 4],
    pub circles: [[f32; 4]; 8],
    pub refuge: [f32; 4],
    pub light_pos: [[f32; 4]; MAX_LIGHTS],
    pub light_col: [[f32; 4]; MAX_LIGHTS],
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
}

impl Globals {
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

    /// Flips the world over at the mirror plane. None if there is no mirror or the camera is behind it.
    fn mirrored(&self) -> Option<Mat4> {
        let [x, y, z, w] = self.mirror;
        let n = Vec3::new(x, y, z);
        if self.shine[0] <= 0.0 || n.dot(Vec3::new(self.cam[0], self.cam[1], self.cam[2])) + w <= 0.0 {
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
        }
    }
}

/// Everything that changes per frame, as triangle lists.
#[derive(Default)]
pub struct Frame {
    pub globals: Globals,
    /// Parts of the level mesh to draw, as (first index, count).
    pub level: Vec<(u32, u32)>,
    /// More parts of it that the camera does not see, but that cast shadows or show in the mirror.
    pub level_unseen: Vec<(u32, u32)>,
    pub solid: Vec<Vertex>,
    /// Added to the picture: glows, beams, sparks.
    pub add: Vec<Vertex>,
    /// Alpha blended: smoke.
    pub blend: Vec<Vertex>,
    pub gun: Vec<Vertex>,
    pub gun_add: Vec<Vertex>,
    pub ui: Vec<Vertex>,
}

impl Frame {
    pub fn clear(&mut self) {
        for list in [&mut self.solid, &mut self.add, &mut self.blend, &mut self.gun, &mut self.gun_add, &mut self.ui] {
            list.clear();
        }
        self.level.clear();
        self.level_unseen.clear();
        self.globals = Globals::default();
    }

    /// Fills in what depends on the output. True if the mirror is on.
    pub(crate) fn prepare(&mut self, small: (u32, u32), scale: u32, linear: bool) -> bool {
        let g = &mut self.globals;
        g.params[2] = small.0 as f32;
        g.params[3] = small.1 as f32;
        g.post[3][0] = linear as u32 as f32;
        g.post[3][2] = scale as f32;
        let mirror = g.mirrored();
        match mirror {
            Some(m) => g.mirror_proj = g.view_proj * m,
            None => g.shine[0] = 0.0,
        }
        mirror.is_some()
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
