//! Builds small meshes on the CPU: boxes, turned shapes, sprites, text.
use crate::{font, gfx::*};
use glam::{Mat4, Vec2, Vec3, Vec4};

/// Light at one place, used to shade things that are not part of the map.
#[derive(Clone, Copy)]
pub struct Light {
    pub ambient: Vec3,
    pub dir: Vec3,
    pub color: Vec3,
}

impl Light {
    pub fn at(&self, n: Vec3) -> Vec3 {
        self.ambient * (0.8 + 0.2 * n.y) + self.color * (0.15 + 0.85 * n.dot(self.dir).max(0.0))
    }
}

pub struct Builder<'a> {
    pub out: &'a mut Vec<Vertex>,
    pub flags: u32,
    pub light: Light,
    /// Texture repeats per metre.
    pub density: f32,
}

impl Builder<'_> {
    /// Points counter-clockwise from the front.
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
pub struct Ui<'a> {
    pub out: &'a mut Vec<Vertex>,
    pub w: f32,
    pub h: f32,
}

pub type Rgba = [f32; 4];

impl Ui<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, tex: u32, uv: [f32; 4], color: Rgba) {
        let q = [([x, y], [uv[0], uv[1]]), ([x, y + h], [uv[0], uv[3]]), ([x + w, y + h], [uv[2], uv[3]]), ([x + w, y], [uv[2], uv[1]])];
        for k in [0, 1, 2, 0, 2, 3] {
            let (p, uv) = q[k];
            self.out.push(Vertex { pos: [p[0], p[1], 0.0], uv, tex: tex | UI, color });
        }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        self.quad(x.round(), y.round(), w.round(), h.round(), font::WHITE, [0.1, 0.1, 0.2, 0.2], color);
    }

    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        self.rect(x, y, w, 1.0, color);
        self.rect(x, y + h - 1.0, w, 1.0, color);
        self.rect(x, y, 1.0, h, color);
        self.rect(x + w - 1.0, y, 1.0, h, color);
    }

    pub fn text_width(s: &str, scale: f32) -> f32 {
        (s.chars().count() as f32 * font::GLYPH_W as f32 - 1.0).max(0.0) * scale
    }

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
