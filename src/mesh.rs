//! Builds small meshes on the CPU: boxes, turned shapes, sprites, text.
use crate::model::Model;
use crate::simplify::QuickMap;
use crate::{font, gfx::*};
use glam::{Mat4, Vec2, Vec3, Vec4};

/// Light at one place, used to shade things that are not part of the map.
///
/// This light is worked out once, when a shape is built, and goes into its vertex colours. Lamps come on top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// What reaches every side.
    pub ambient: Vec3,
    /// Direction towards the sun or moon, of length 1. Give the same to
    /// [`Globals::set_sun`](crate::gfx::Globals::set_sun) for shadows that fit.
    pub dir: Vec3,
    /// What comes from there.
    pub color: Vec3,
}

impl Light {
    /// Sun and a blue sky.
    pub fn day() -> Light {
        Light { ambient: Vec3::new(0.42, 0.47, 0.58), dir: Vec3::new(0.5, 0.75, 0.43).normalize(), color: Vec3::new(0.75, 0.68, 0.52) }
    }

    /// Hardly anything, so that lamps stand out.
    pub fn night() -> Light {
        Light { ambient: Vec3::new(0.045, 0.055, 0.1), dir: Vec3::new(-0.4, 0.8, 0.3).normalize(), color: Vec3::new(0.03, 0.04, 0.08) }
    }

    /// What reaches a surface that faces the direction `n`.
    pub fn at(&self, n: Vec3) -> Vec3 {
        self.ambient * (0.8 + 0.2 * n.y) + self.color * (0.15 + 0.85 * n.dot(self.dir).max(0.0))
    }
}

/// Everything that stands still. It goes to the graphics card once, and only what is in view gets drawn.
///
/// ```
/// use hotn::prelude::*;
/// let level = Level::build(Light::day(), |b| {
///     b.block(vec3(0.0, -0.5, 0.0), vec3(20.0, 1.0, 20.0), WHITE, Vec3::ONE);
///     b.block(vec3(0.0, 1.0, -5.0), vec3(6.0, 2.0, 0.3), WHITE, vec3(0.8, 0.4, 0.3));
/// });
/// // The same level is solid, too.
/// let world = World::from_level(&level);
/// ```
///
/// Load it with [`Gfx::set_level`], and draw it in each frame with [`Frame::draw_level`].
#[derive(Clone, Debug, Default)]
pub struct Level {
    /// The corners.
    pub vertices: Vec<LevelVertex>,
    /// Three for each triangle. Keep neighbours close together in this list, because it is drawn in parts.
    pub indices: Vec<u32>,
}

impl Level {
    /// Collects everything that `shapes` builds.
    pub fn build(light: Light, shapes: impl FnOnce(&mut Builder)) -> Level {
        let mut out = vec![];
        shapes(&mut Builder::new(&mut out, light));
        Level::from_triangles(&out)
    }

    /// Makes a level of any triangles. Corners that are the same are kept only once.
    pub fn from_triangles(corners: &[Vertex]) -> Level {
        let mut level = Level { vertices: vec![], indices: Vec::with_capacity(corners.len()) };
        let mut known: QuickMap<[u32; 11], u32> = QuickMap::default();
        for v in corners {
            let v = LevelVertex::from(*v);
            level.indices.push(*known.entry(v.bits()).or_insert_with(|| {
                level.vertices.push(v);
                level.vertices.len() as u32 - 1
            }));
        }
        level
    }
}

/// Builds shapes. Get one from [`Frame::shapes`] for things that move, or from [`Level::build`].
///
/// `tex` is a texture layer such as [`WHITE`](crate::font::WHITE), and can carry flags: `TILES | MIRROR`. `tint`
/// multiplies its colour, but not under lamps: for things that lamps shine on, put the colour in the texture, with
/// [`texture::plain`](crate::texture::plain).
pub struct Builder<'a> {
    /// Where the triangles go.
    pub out: &'a mut Vec<Vertex>,
    /// Flags for everything that follows, such as [`EMISSIVE`].
    pub flags: u32,
    /// The light that falls on it.
    pub light: Light,
    /// Texture repeats per metre.
    pub density: f32,
}

impl<'a> Builder<'a> {
    /// Adds shapes to `out`, with textures that repeat every two metres.
    pub fn new(out: &'a mut Vec<Vertex>, light: Light) -> Builder<'a> {
        Builder { out, flags: 0, light, density: 0.5 }
    }

    /// A box that stands straight. For a turned one, use [`Builder::cube`].
    pub fn block(&mut self, center: Vec3, size: Vec3, tex: u32, tint: Vec3) {
        self.cube(&Mat4::IDENTITY, center, size, tex, tint);
    }

    /// A ball. The texture goes around it twice, so stripes and checks show how it rolls.
    pub fn sphere(&mut self, m: &Mat4, radius: f32, tex: u32, tint: Vec3) {
        const RINGS: usize = 7;
        const SIDES: usize = 12;
        use std::f32::consts::{PI, TAU};
        let at = |ring: usize, side: usize| {
            let (up, around) = ((ring as f32 / RINGS as f32 - 0.5) * PI, side as f32 / SIDES as f32 * TAU);
            Vec3::new(up.cos() * around.sin(), up.sin(), up.cos() * around.cos()) * radius
        };
        let uv = |ring: usize, side: usize| Vec2::new(side as f32 / SIDES as f32 * 2.0, 1.0 - ring as f32 / RINGS as f32);
        for ring in 0..RINGS {
            for side in 0..SIDES {
                let all = [(ring, side), (ring, side + 1), (ring + 1, side + 1), (ring + 1, side)];
                // At the poles, one side has no length.
                let used: &[usize] = match ring {
                    0 => &[0, 2, 3],
                    _ if ring == RINGS - 1 => &[0, 1, 2],
                    _ => &[0, 1, 2, 3],
                };
                let points: Vec<Vec3> = used.iter().map(|i| at(all[*i].0, all[*i].1)).collect();
                let uvs: Vec<Vec2> = used.iter().map(|i| uv(all[*i].0, all[*i].1)).collect();
                self.face(m, &points, &uvs, tex, tint);
            }
        }
    }

    /// The ball that `body` is, turned as it rolled.
    pub fn ball(&mut self, body: &crate::collide::Body, tex: u32, tint: Vec3) {
        self.sphere(&Mat4::from_rotation_translation(body.turn, body.pos), body.radius, tex, tint);
    }

    /// A flat shape. The points go counter-clockwise as seen from the front, each with its place in the texture.
    /// `m` moves and turns them.
    pub fn face(&mut self, m: &Mat4, pts: &[Vec3], uvs: &[Vec2], tex: u32, tint: Vec3) {
        let w: Vec<Vec3> = pts.iter().map(|p| m.transform_point3(*p)).collect();
        let n = (w[1] - w[0]).cross(w[2] - w[0]).normalize_or_zero();
        let c = self.light.at(n) * tint;
        for i in 1..w.len() - 1 {
            for k in [0, i, i + 1] {
                self.out.push(Vertex { pos: w[k].into(), uv: uvs[k].into(), tex: tex | self.flags, color: [c.x, c.y, c.z, 1.0] });
            }
        }
    }

    /// A box, moved and turned by `m`.
    pub fn cube(&mut self, m: &Mat4, center: Vec3, size: Vec3, tex: u32, tint: Vec3) {
        self.taper(m, center, size, Vec2::ONE, tex, tint);
    }

    /// A box whose far (-Z) end is scaled by `end`.
    pub fn taper(&mut self, m: &Mat4, c: Vec3, size: Vec3, end: Vec2, tex: u32, tint: Vec3) {
        let h = size * 0.5;
        let p = |x: f32, y: f32, z: f32| {
            let e = if z < 0.0 { end } else { Vec2::ONE };
            c + Vec3::new(x * h.x * e.x, y * h.y * e.y, z * h.z)
        };
        let faces: [([Vec3; 4], f32, f32); 6] = [
            ([p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.)], size.x, size.y),
            ([p(1., -1., -1.), p(-1., -1., -1.), p(-1., 1., -1.), p(1., 1., -1.)], size.x, size.y),
            ([p(1., -1., 1.), p(1., -1., -1.), p(1., 1., -1.), p(1., 1., 1.)], size.z, size.y),
            ([p(-1., -1., -1.), p(-1., -1., 1.), p(-1., 1., 1.), p(-1., 1., -1.)], size.z, size.y),
            ([p(-1., 1., 1.), p(1., 1., 1.), p(1., 1., -1.), p(-1., 1., -1.)], size.x, size.z),
            ([p(-1., -1., -1.), p(1., -1., -1.), p(1., -1., 1.), p(-1., -1., 1.)], size.x, size.z),
        ];
        let d = self.density;
        for (f, u, v) in faces {
            let (u, v) = (u * d, v * d);
            self.face(m, &f, &[Vec2::new(0., v), Vec2::new(u, v), Vec2::new(u, 0.), Vec2::ZERO], tex, tint);
        }
    }

    /// A [`Model`] from a file, moved and turned by `m`. The texture goes on from six sides, as on a box.
    pub fn model(&mut self, m: &Mat4, model: &Model, tex: u32, tint: Vec3) {
        let (light, tex, density) = (self.light, tex | self.flags, self.density);
        model.each(m, self.out, |pos, normal, uv| {
            let c = light.at(normal) * tint;
            Vertex { pos: pos.into(), uv: (uv * density).into(), tex, color: [c.x, c.y, c.z, 1.0] }
        });
    }

    /// A shape turned around the Z axis. `profile` lists (z, radius) from front (-Z) to back.
    pub fn turned(&mut self, m: &Mat4, center: Vec2, profile: &[(f32, f32)], sides: usize, tex: u32, tint: Vec3) {
        let ring = |i: usize, z: f32, r: f32| {
            let a = (i as f32 + 0.5) / sides as f32 * std::f32::consts::TAU;
            Vec3::new(center.x + a.cos() * r, center.y + a.sin() * r, z)
        };
        let d = self.density;
        for w in profile.windows(2) {
            let ((z0, r0), (z1, r1)) = (w[0], w[1]);
            for i in 0..sides {
                let (a, b) = (ring(i, z0, r0), ring(i + 1, z0, r0));
                let (c, e) = (ring(i + 1, z1, r1), ring(i, z1, r1));
                let (u0, u1) = (i as f32 * 0.02 * d, (i + 1) as f32 * 0.02 * d);
                let (v0, v1) = (z0 * d, z1 * d);
                let quad = [a, b, c, e];
                let uv = [Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1), Vec2::new(u0, v1)];
                if r0 < 1e-5 {
                    self.face(m, &[a, c, e], &[uv[0], uv[2], uv[3]], tex, tint);
                } else if r1 < 1e-5 {
                    self.face(m, &[a, b, e], &[uv[0], uv[1], uv[3]], tex, tint);
                } else {
                    self.face(m, &quad, &uv, tex, tint);
                }
            }
        }
    }
}

/// A square that faces the camera. `spin` turns it in the picture plane.
pub fn sprite(out: &mut Vec<Vertex>, right: Vec3, up: Vec3, pos: Vec3, half: f32, spin: f32, tex: u32, color: Vec4) {
    let (s, c) = spin.sin_cos();
    let (r, u) = ((right * c + up * s) * half, (up * c - right * s) * half);
    let q = [(pos - r - u, [0., 1.]), (pos + r - u, [1., 1.]), (pos + r + u, [1., 0.]), (pos - r + u, [0., 0.])];
    for k in [0, 1, 2, 0, 2, 3] {
        out.push(Vertex { pos: q[k].0.into(), uv: q[k].1, tex, color: color.into() });
    }
}

/// A flat strip between two points that turns to face the camera.
pub fn beam(out: &mut Vec<Vertex>, eye: Vec3, a: Vec3, b: Vec3, half: f32, tex: u32, color: Vec4) {
    let side = (b - a).cross(eye - a).normalize_or_zero() * half;
    let q = [(a - side, [0.5, 0.]), (b - side, [0.5, 0.]), (b + side, [0.5, 1.]), (a + side, [0.5, 1.])];
    for k in [0, 1, 2, 0, 2, 3] {
        out.push(Vertex { pos: q[k].0.into(), uv: q[k].1, tex, color: color.into() });
    }
}

/// The visible beam of a spotlight in dusty air, for `Frame::add`. `angle` is from the middle to the edge, in
/// radians. It fades along its length and towards its sides. `tex` needs the flags `SOFT` and `EMISSIVE`.
#[allow(clippy::too_many_arguments)]
pub fn cone(out: &mut Vec<Vertex>, eye: Vec3, tip: Vec3, dir: Vec3, length: f32, angle: f32, tex: u32, color: Vec4) {
    const SIDES: usize = 32;
    const RINGS: usize = 6;
    let dir = dir.normalize();
    let (right, up) = dir.any_orthonormal_pair();
    let (sin, cos) = angle.sin_cos();
    let corner = |ring: usize, side: usize| {
        let along = ring as f32 / RINGS as f32;
        let (s, c) = (side as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        let out = right * c + up * s;
        let p = tip + (dir * cos + out * sin) * (along * length / cos);
        // Edge on, the beam has no depth to look through.
        let deep = (out * cos - dir * sin).dot((eye - p).normalize_or_zero()).abs();
        let c = color * Vec4::new(1.0, 1.0, 1.0, deep * deep * (1.0 - along) * (1.0 - along));
        Vertex { pos: p.into(), uv: [0.1; 2], tex, color: c.into() }
    };
    for ring in 0..RINGS {
        for side in 0..SIDES {
            let q = [corner(ring, side), corner(ring + 1, side), corner(ring + 1, side + 1), corner(ring, side + 1)];
            out.extend([q[0], q[1], q[2]]);
            if ring > 0 {
                out.extend([q[0], q[2], q[3]]);
            }
        }
    }
}

/// Interface drawing, in pixels of the small picture.
///
/// X goes right and Y goes down from the top left corner. The picture is about 270 pixels high, whatever the size of
/// the window. Get one from [`Frame::overlay`].
pub struct Ui<'a> {
    /// Where the triangles go.
    pub out: &'a mut Vec<Vertex>,
    /// Width of the small picture.
    pub w: f32,
    /// Height of the small picture.
    pub h: f32,
}

/// Red, green, blue and alpha, from 0 to 1.
pub type Rgba = [f32; 4];

impl Ui<'_> {
    /// A piece of a texture. `uv` is left, top, right and bottom of the piece, from 0 to 1.
    #[allow(clippy::too_many_arguments)]
    pub fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, tex: u32, uv: [f32; 4], color: Rgba) {
        let q = [([x, y], [uv[0], uv[1]]), ([x, y + h], [uv[0], uv[3]]), ([x + w, y + h], [uv[2], uv[3]]), ([x + w, y], [uv[2], uv[1]])];
        for k in [0, 1, 2, 0, 2, 3] {
            let (p, uv) = q[k];
            self.out.push(Vertex { pos: [p[0], p[1], 0.0], uv, tex: tex | UI, color });
        }
    }

    /// A filled box.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        self.quad(x.round(), y.round(), w.round(), h.round(), font::WHITE, [0.1, 0.1, 0.2, 0.2], color);
    }

    /// The outline of a box, one pixel wide.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        self.rect(x, y, w, 1.0, color);
        self.rect(x, y + h - 1.0, w, 1.0, color);
        self.rect(x, y, 1.0, h, color);
        self.rect(x + w - 1.0, y, 1.0, h, color);
    }

    /// How wide `s` gets. A `scale` of 1 gives letters 7 pixels high.
    pub fn text_width(s: &str, scale: f32) -> f32 {
        (s.chars().count() as f32 * font::GLYPH_W as f32 - 1.0).max(0.0) * scale
    }

    /// Plain text, with its top left corner at `x` and `y`. The font has capitals only.
    pub fn text(&mut self, x: f32, y: f32, scale: f32, color: Rgba, s: &str) {
        let (gw, gh, t) = (font::GLYPH_W as f32, font::GLYPH_H as f32, TEX_SIZE as f32);
        let (mut x, y) = (x.round(), y.round());
        for c in s.chars() {
            if let Some((u, v)) = font::glyph(c) {
                let (u, v) = (u as f32 / t, v as f32 / t);
                self.quad(x, y, gw * scale, gh * scale, font::FONT, [u, v, u + gw / t, v + gh / t], color);
            }
            x += gw * scale;
        }
    }

    /// Text with a dark edge, readable over the picture.
    pub fn label(&mut self, x: f32, y: f32, scale: f32, color: Rgba, s: &str) {
        self.text(x + scale, y + scale, scale, [0.0, 0.0, 0.0, 0.85 * color[3]], s);
        self.text(x, y, scale, color, s);
    }

    /// A label in the middle of the picture, `y` pixels from the top.
    pub fn center(&mut self, y: f32, scale: f32, color: Rgba, s: &str) {
        let x = (self.w - Self::text_width(s, scale)) / 2.0;
        self.label(x, y, scale, color, s);
    }

    /// Neon tubes: a coloured glow around pale letters.
    pub fn neon(&mut self, x: f32, y: f32, scale: f32, c: [f32; 3], level: f32, s: &str) {
        let glow = [c[0], c[1], c[2], 0.10 * level];
        for r in [3.0, 2.0, 1.0] {
            for (dx, dy) in [(-r, 0.0), (r, 0.0), (0.0, -r), (0.0, r), (-r, -r), (r, r), (-r, r), (r, -r)] {
                self.text(x + dx, y + dy, scale, glow, s);
            }
        }
        let l = level * 0.85 + 0.15;
        let core = |v: f32| (v * 0.8 + 0.25) * l;
        self.text(x, y, scale, [core(c[0]), core(c[1]), core(c[2]), 1.0], s);
    }
}
