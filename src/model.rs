//! Models from STL files, made ready for the engine.
//!
//! An STL file is a pile of loose triangles, often hundreds of thousands, with Z up and no word about size or order.
//! [`Model`] joins them, turns Y up, and merges triangles as long as the shape stays the same to a fraction
//! of a pixel in the small picture. Relief finer than that is lost. What is
//! left is sorted, so that a [`Level`](crate::mesh::Level) can skip what is out of view.
//!
//! ```no_run
//! use hotn::prelude::*;
//! # fn main() -> Result<(), String> {
//! // 2 metres long, wide or high, whichever is most.
//! let statue = Model::open("statue.stl")?.fit(2.0);
//! // For things that move, or many of them, take fewer triangles.
//! let small = statue.clone().simplify(800);
//!
//! // Standing still:
//! let level = Level::build(Light::day(), |b| b.model(&Mat4::IDENTITY, &statue, WHITE, Vec3::ONE));
//! // Moving, in every frame:
//! let mut frame = Frame::default();
//! frame.shapes(Light::day()).model(&Mat4::from_rotation_y(0.5), &small, WHITE, Vec3::ONE);
//! # Ok(())
//! # }
//! ```
use crate::simplify::{Mesh, QuickMap};
use glam::{Mat4, Quat, Vec2, Vec3};

/// How far simplifying may move the surface when loading, on average and as a part of the longest side. The small
/// picture is about 270 pixels high, so this is a fraction of one of them.
const FINE: f64 = 0.0005;
/// Edges sharper than this stay sharp, unless [`Model::smooth`] says otherwise.
const CREASE: f32 = 0.7;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub pos: Vec3,
    pub normal: Vec3,
    /// In metres.
    pub uv: Vec2,
}

/// A shape from a file. Draw it with [`Builder::model`](crate::mesh::Builder::model).
///
/// It stands on the ground, with its middle above the origin.
#[derive(Clone, Debug)]
pub struct Model {
    mesh: Mesh,
    crease: f32,
    loaded: usize,
    pub(crate) corners: Vec<Corner>,
    pub(crate) indices: Vec<u32>,
}

impl Model {
    /// Reads an STL file, with text or binary.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Model, String> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Model::from_stl(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Takes what is in an STL file, with text or binary. These files have Z up, which becomes Y.
    ///
    /// One unit in the file is one metre here. Most files are in millimetres, so call [`Model::fit`] next.
    pub fn from_stl(bytes: &[u8]) -> Result<Model, String> {
        let mut triangles = read_stl(bytes)?;
        triangles.iter_mut().flatten().for_each(|p| *p = Vec3::new(p.x, p.z, -p.y));
        Model::from_triangles(&triangles)
    }

    /// Takes any triangles, with Y up and counter-clockwise from the front. This is for other kinds of files.
    pub fn from_triangles(triangles: &[[Vec3; 3]]) -> Result<Model, String> {
        let whole: Vec<[Vec3; 3]> = triangles.iter().copied().filter(|t| t.iter().all(|p| p.is_finite())).collect();
        let (min, max) = bounds(whole.iter().flatten());
        let long = (max - min).max_element();
        if whole.is_empty() || long <= 0.0 || !long.is_finite() {
            return Err("there are no triangles in this model".into());
        }
        // One metre long and around the origin for now, so that numbers are neither huge nor tiny.
        let middle = min + (max - min) / 2.0;
        let whole: Vec<[Vec3; 3]> = whole.iter().map(|t| t.map(|p| (p - middle) / long)).collect();
        let mut mesh = Mesh::weld(&whole, 1e-6);
        mesh.orient();
        mesh.simplify(0, FINE);
        if mesh.faces.is_empty() {
            return Err("there are no triangles in this model".into());
        }
        mesh.points.iter_mut().for_each(|p| *p *= long);
        let mut m = Model { mesh, crease: CREASE, loaded: triangles.len(), corners: vec![], indices: vec![] };
        m.prepare();
        Ok(m)
    }

    /// Makes its longest side this many metres long.
    pub fn fit(mut self, longest: f32) -> Model {
        let by = longest / self.size().max_element();
        self.mesh.points.iter_mut().for_each(|p| *p *= by);
        for c in &mut self.corners {
            c.pos *= by;
            c.uv *= by;
        }
        self
    }

    /// Turns it, and puts it back on the ground. For files that lie on their side.
    pub fn turned(mut self, by: Quat) -> Model {
        self.mesh.points.iter_mut().for_each(|p| *p = by * *p);
        self.prepare();
        self
    }

    /// Makes do with about this many triangles, or fewer. It keeps the outline as well as it can.
    ///
    /// Loading has already left out what is too small for the picture. A few hundred give a model the look of an old console.
    pub fn simplify(mut self, triangles: usize) -> Model {
        let long = self.size().max_element();
        self.mesh.points.iter_mut().for_each(|p| *p /= long);
        self.mesh.simplify(triangles.max(4), f64::INFINITY);
        self.mesh.points.iter_mut().for_each(|p| *p *= long);
        self.prepare();
        self
    }

    /// Edges that bend by more than `angle`, in radians, look sharp, and all others round. 0 makes every triangle
    /// flat. It is 0.7 unless you change it, about 40 degrees.
    pub fn smooth(mut self, angle: f32) -> Model {
        self.crease = angle;
        self.prepare();
        self
    }

    /// Width, height and depth in metres.
    pub fn size(&self) -> Vec3 {
        let (min, max) = bounds(&self.mesh.points);
        max - min
    }

    /// How many triangles it has now.
    pub fn triangles(&self) -> usize {
        self.mesh.faces.len()
    }

    /// How many the file had.
    pub fn loaded(&self) -> usize {
        self.loaded
    }

    /// The model as it is now, as a binary STL file with Z up. It loads much faster than a large original.
    pub fn to_stl(&self) -> Vec<u8> {
        let mut out = vec![0; 80];
        out.extend((self.mesh.faces.len() as u32).to_le_bytes());
        for f in &self.mesh.faces {
            let [a, b, c] = f.map(|i| self.mesh.points[i as usize]);
            for p in [(b - a).cross(c - a).normalize_or_zero(), a, b, c] {
                [p.x, -p.z, p.y].iter().for_each(|v| out.extend(v.to_le_bytes()));
            }
            out.extend([0; 2]);
        }
        out
    }

    /// Puts it on the ground, sorts its triangles, and works out corners with their normals.
    fn prepare(&mut self) {
        let Mesh { points, faces } = &mut self.mesh;
        let (min, max) = bounds(&*points);
        let foot = Vec3::new((min.x + max.x) / 2.0, min.y, (min.z + max.z) / 2.0);
        points.iter_mut().for_each(|p| *p -= foot);
        // Neighbours in space become neighbours in the list, along a curve that goes through all of it.
        let scale = 1023.0 / (max - min).max_element().max(f32::MIN_POSITIVE);
        faces.sort_by_cached_key(|f| {
            let p = (f.iter().map(|i| points[*i as usize]).sum::<Vec3>() / 3.0 - (min - foot)) * scale;
            spread(p.x) | spread(p.y) << 1 | spread(p.z) << 2
        });

        let normals: Vec<Vec3> = faces.iter().map(|f| {
            let [a, b, c] = f.map(|i| points[i as usize]);
            (b - a).cross(c - a)
        }).collect();
        // Which corners of which faces are at each point, all in one list.
        let mut starts = vec![0u32; points.len() + 1];
        faces.iter().flatten().for_each(|i| starts[*i as usize + 1] += 1);
        (0..points.len()).for_each(|i| starts[i + 1] += starts[i]);
        let mut fill = starts.clone();
        let mut at = vec![0u32; faces.len() * 3];
        for (k, i) in faces.iter().flatten().enumerate() {
            at[fill[*i as usize] as usize] = k as u32;
            fill[*i as usize] += 1;
        }

        let sharp = if self.crease <= 0.0 { f32::INFINITY } else { self.crease.min(std::f32::consts::PI).cos() };
        self.corners.clear();
        self.indices.clear();
        self.indices.resize(faces.len() * 3, 0);
        // The other end of a side, and the corner here that it belongs to.
        let mut ends: Vec<(u32, usize)> = vec![];
        let mut group: Vec<usize> = vec![];
        let mut sums: Vec<Vec3> = vec![];
        // The corners made at this point: group, direction of the texture, and name.
        let mut made: QuickMap<(u32, u32), u32> = QuickMap::default();
        for (i, p) in points.iter().enumerate() {
            let here = &at[starts[i] as usize..starts[i + 1] as usize];
            ends.clear();
            for (n, k) in here.iter().enumerate() {
                let f = &faces[*k as usize / 3];
                ends.extend([(f[(k % 3 + 1) as usize % 3], n), (f[(k % 3 + 2) as usize % 3], n)]);
            }
            ends.sort_unstable();
            group.clear();
            group.extend(0..here.len());
            let normal = |n: usize| normals[here[n] as usize / 3];
            // Faces that share a side without a crease share their normal.
            for (i, (end, a)) in ends.iter().enumerate() {
                // There is one other, or a few where surfaces touch.
                for (_, b) in ends[i + 1..].iter().take(4).take_while(|e| e.0 == *end) {
                    if normal(*a).normalize_or_zero().dot(normal(*b).normalize_or_zero()) >= sharp {
                        let (a, b) = (root(&mut group, *a), root(&mut group, *b));
                        group[a] = b;
                    }
                }
            }
            sums.clear();
            sums.resize(here.len(), Vec3::ZERO);
            for n in 0..here.len() {
                sums[root(&mut group, n)] += normal(n);
            }
            made.clear();
            for (n, k) in here.iter().enumerate() {
                let (g, side) = (root(&mut group, n), side_of(normal(n)));
                self.indices[*k as usize] = *made.entry((g as u32, side)).or_insert_with(|| {
                    self.corners.push(Corner { pos: *p, normal: sums[g].normalize_or(Vec3::Y), uv: flat(*p, side) });
                    self.corners.len() as u32 - 1
                });
            }
        }
    }

    /// Calls `out` for the corners of all triangles, three at a time, moved by `m`: place, normal, and texture.
    pub(crate) fn each<T: Copy>(&self, m: &Mat4, out: &mut Vec<T>, make: impl Fn(Vec3, Vec3, Vec2) -> T) {
        // Normals stay upright on the surface, also where `m` stretches it.
        let turn = glam::Mat3::from_mat4(*m);
        let mirrored = turn.determinant() < 0.0;
        let bend = glam::Mat3::from_cols(turn.y_axis.cross(turn.z_axis), turn.z_axis.cross(turn.x_axis), turn.x_axis.cross(turn.y_axis));
        let sign = if mirrored { -1.0 } else { 1.0 };
        let ready: Vec<T> = self.corners.iter()
            .map(|c| make(m.transform_point3(c.pos), (bend * c.normal * sign).normalize_or_zero(), c.uv)).collect();
        out.reserve(self.indices.len());
        if mirrored {
            out.extend(self.indices.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).map(|i| ready[i as usize]));
        } else {
            out.extend(self.indices.iter().map(|i| ready[*i as usize]));
        }
    }
}

fn root(group: &mut [usize], mut i: usize) -> usize {
    while group[i] != i {
        group[i] = group[group[i]];
        i = group[i];
    }
    i
}

fn bounds<'a>(points: impl IntoIterator<Item = &'a Vec3>) -> (Vec3, Vec3) {
    points.into_iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), p| (low.min(*p), high.max(*p)))
}

/// Ten bits with two empty ones after each.
fn spread(v: f32) -> u32 {
    let mut v = (v as u32).min(1023);
    for (by, mask) in [(16, 0x0300_00FF), (8, 0x0300_F00F), (4, 0x030C_30C3), (2, 0x0924_9249)] {
        v = (v | v << by) & mask;
    }
    v
}

/// Which side of a box a surface is most like: twice the axis, plus one if it faces back.
fn side_of(n: Vec3) -> u32 {
    let a = n.abs();
    let axis = if a.y >= a.x && a.y >= a.z { 1 } else if a.x >= a.z { 0 } else { 2 };
    axis * 2 + (n[axis as usize] < 0.0) as u32
}

/// STL files have no texture places, so the texture goes on from six sides, as on a box.
fn flat(p: Vec3, side: u32) -> Vec2 {
    match side {
        0 => Vec2::new(-p.z, -p.y),
        1 => Vec2::new(p.z, -p.y),
        2 => Vec2::new(p.x, p.z),
        3 => Vec2::new(p.x, -p.z),
        4 => Vec2::new(p.x, -p.y),
        _ => Vec2::new(-p.x, -p.y),
    }
}

/// The triangles as they are in the file.
fn read_stl(bytes: &[u8]) -> Result<Vec<[Vec3; 3]>, String> {
    const HEAD: usize = 84;
    const EACH: usize = 50;
    let count = bytes.get(80..HEAD).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let need = count.map(|n| n.saturating_mul(EACH).saturating_add(HEAD));
    let starts = bytes.trim_ascii_start().get(..5).is_some_and(|w| w.eq_ignore_ascii_case(b"solid"));
    // Some binary files start with "solid", too, so the length decides first.
    if need != Some(bytes.len()) && starts {
        let found = read_text(bytes)?;
        if !found.is_empty() {
            return Ok(found);
        }
    }
    let (Some(count), Some(need)) = (count, need) else {
        return Err("this is no STL file".into());
    };
    let rest = bytes.len() - HEAD;
    let count = if need <= bytes.len() && count > 0 {
        count
    } else if (count == 0 || count == u32::MAX as usize) && rest % EACH == 0 {
        // Some programs do not come back to fill in the number.
        rest / EACH
    } else {
        return Err(if count == 0 || starts && bytes[80..HEAD].is_ascii() {
            "this is no STL file, or it is empty".into()
        } else {
            format!("this is no STL file, or a part is missing: {count} triangles need {need} bytes, but it has {}", bytes.len())
        });
    };
    Ok(bytes[HEAD..].chunks_exact(EACH).take(count).map(|t| {
        let number = |i: usize| f32::from_le_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]);
        // The normal comes first. Many files have it wrong, and the corners say the same.
        [12, 24, 36].map(|i| Vec3::new(number(i), number(i + 4), number(i + 8)))
    }).collect())
}

fn read_text(bytes: &[u8]) -> Result<Vec<[Vec3; 3]>, String> {
    let (mut out, mut corners) = (vec![], vec![]);
    for (i, line) in bytes.split(|b| *b == b'\n').enumerate() {
        // Old files can have only this between lines.
        for line in line.split(|b| *b == b'\r') {
            let mut words = line.split(u8::is_ascii_whitespace).filter(|w| !w.is_empty());
            let first = words.next().unwrap_or_default();
            if first.eq_ignore_ascii_case(b"vertex") {
                let mut p = [0.0; 3];
                for v in &mut p {
                    let word = words.next().and_then(|w| std::str::from_utf8(w).ok()).and_then(|w| w.parse().ok());
                    *v = word.ok_or_else(|| format!("line {} of this STL file needs three numbers", i + 1))?;
                }
                corners.push(Vec3::from(p));
            } else if first.eq_ignore_ascii_case(b"endloop") {
                if corners.len() < 3 {
                    return Err(format!("the triangle that ends in line {} of this STL file has {} corners", i + 1, corners.len()));
                }
                // Some programs write faces with more corners.
                out.extend((2..corners.len()).map(|k| [corners[0], corners[k - 1], corners[k]]));
                corners.clear();
            }
        }
    }
    if !corners.is_empty() {
        return Err("this STL file ends in the middle of a triangle".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    /// Quads in a grid over a surface.
    fn grid(across: usize, up: usize, at: impl Fn(f32, f32) -> Vec3) -> Vec<[Vec3; 3]> {
        let mut out = vec![];
        for i in 0..across {
            for j in 0..up {
                let p = |a: usize, b: usize| at((i + a) as f32 / across as f32, (j + b) as f32 / up as f32);
                out.extend([[p(0, 0), p(1, 0), p(1, 1)], [p(0, 0), p(1, 1), p(0, 1)]]);
            }
        }
        out
    }

    fn ball(rings: usize) -> Vec<[Vec3; 3]> {
        grid(rings * 2, rings, |u, v| {
            // Exactly the same place at the seam and the poles.
            let ((s, c), (up, out)) = ((u % 1.0 * TAU).sin_cos(), match v {
                0.0 => (-1.0, 0.0),
                1.0 => (1.0, 0.0),
                _ => ((v - 0.5) * PI).sin_cos(),
            });
            Vec3::new(s * out, up, c * out)
        })
    }

    /// A box with every side cut into `n` by `n` squares.
    fn cut_box(n: usize) -> Vec<[Vec3; 3]> {
        [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z].into_iter().flat_map(|z| {
            let x = if z.y == 0.0 { Vec3::Y } else { Vec3::Z };
            let y = z.cross(x);
            grid(n, n, move |u, v| z + x * (u * 2.0 - 1.0) + y * (v * 2.0 - 1.0))
        }).collect()
    }

    fn binary(triangles: &[[Vec3; 3]]) -> Vec<u8> {
        let mut out = b"solid but binary".to_vec();
        out.resize(80, 0);
        out.extend((triangles.len() as u32).to_le_bytes());
        for t in triangles {
            out.extend([0; 12]);
            t.iter().flat_map(|p| p.to_array()).for_each(|v| out.extend(v.to_le_bytes()));
            out.extend([0; 2]);
        }
        out
    }

    fn text(triangles: &[[Vec3; 3]]) -> String {
        let mut out = "solid a vertex in the name\n".to_string();
        for t in triangles {
            out += "facet normal 0 0 0\n  outer loop\n";
            t.iter().for_each(|p| out += &format!("    vertex {:e} {} {}\r\n", p.x, p.y, p.z));
            out += "  endloop\nendfacet\n";
        }
        out + "endsolid\n"
    }

    fn volume(m: &Model) -> f32 {
        m.mesh.faces.iter().map(|f| {
            let [a, b, c] = f.map(|i| m.mesh.points[i as usize]);
            a.dot(b.cross(c)) / 6.0
        }).sum()
    }

    /// Every side belongs to two faces, once in each direction.
    fn is_closed(m: &Model) -> bool {
        let mut sides: Vec<(u32, u32)> = m.mesh.faces.iter().flat_map(|f| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])]).collect();
        sides.sort_unstable();
        sides.windows(2).all(|w| w[0] != w[1]) && sides.iter().all(|(a, b)| sides.binary_search(&(*b, *a)).is_ok())
    }

    #[test]
    fn text_and_binary_are_the_same() {
        let shape = [[Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 2.5)]];
        for file in [binary(&shape), text(&shape).into_bytes(), text(&shape).to_uppercase().into_bytes()] {
            let m = Model::from_stl(&file).unwrap();
            // Z in the file is up here.
            assert_eq!((m.triangles(), m.size()), (1, Vec3::new(4.0, 2.5, 0.0)));
        }
    }

    #[test]
    fn sloppy_files_load() {
        let good = binary(&ball(6));
        let faces = Model::from_stl(&good).unwrap().triangles();
        let mut without_count = good.clone();
        without_count[80..84].fill(0);
        let mut longer = good.clone();
        longer.extend([7; 13]);
        for file in [without_count, longer] {
            assert_eq!(Model::from_stl(&file).unwrap().triangles(), faces);
        }
        let mut broken = ball(6);
        broken.push([Vec3::NAN, Vec3::X, Vec3::Y]);
        broken.push([Vec3::X; 3]);
        assert_eq!(Model::from_stl(&binary(&broken)).unwrap().triangles(), faces);
    }

    #[test]
    fn mistakes_are_explained() {
        let good = binary(&ball(6));
        for (file, says) in [
            (&b""[..], "no STL"), (b"solid nothing\nendsolid", "no STL"), (&good[..good.len() - 60], "missing"), (&[0; 84], "no triangles"),
            (b"solid a\nouter loop\nvertex 1 2\n", "line 3"), (b"solid a\nvertex 1 2 3\nendloop", "1 corners"), (b"solid a\nvertex 1 2 3\n", "middle"),
        ] {
            let e = Model::from_stl(file).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
    }

    #[test]
    fn flat_sides_cost_next_to_nothing() {
        let m = Model::from_triangles(&cut_box(20)).unwrap();
        assert_eq!((m.loaded(), m.triangles()), (4800, 12));
        assert!((volume(&m) - 8.0).abs() < 1e-4 && is_closed(&m), "{}", volume(&m));
        // Its edges are sharp, so each side has corners of its own.
        assert_eq!(m.corners.len(), 24);
        assert!(m.corners.iter().all(|c| c.normal.abs().max_element() > 0.9999));
        // It stands on the ground.
        assert!(bounds(&m.mesh.points).0.distance(Vec3::new(-1.0, 0.0, -1.0)) < 1e-5);
    }

    #[test]
    fn round_things_stay_round() {
        let m = Model::from_triangles(&ball(150)).unwrap();
        assert!(m.triangles() < m.loaded() / 12, "{} of {}", m.triangles(), m.loaded());
        let middle = Vec3::Y;
        for f in &m.mesh.faces {
            let p = f.iter().map(|i| m.mesh.points[*i as usize]).sum::<Vec3>() / 3.0;
            assert!((p.distance(middle) - 1.0).abs() < 0.008, "{}", p.distance(middle));
        }
        assert!(m.corners.iter().all(|c| c.normal.dot((c.pos - middle).normalize()) > 0.98));
        assert!(is_closed(&m));

        let small = m.simplify(100);
        assert!((60..=100).contains(&small.triangles()), "{}", small.triangles());
        assert!(is_closed(&small) && (volume(&small) / (PI * 4.0 / 3.0) - 1.0).abs() < 0.15, "{}", volume(&small));
        let flat = small.clone().smooth(0.0);
        assert_eq!(flat.corners.len(), flat.triangles() * 3);
    }

    /// Scans are full of tunnels that are thinner than anything one can see. They must not grow into holes.
    #[test]
    fn tiny_tunnels_close() {
        let (n, r) = (40, 0.0005);
        let ring = |at: f32| (at * TAU).sin_cos();
        // Both sides of a plate go from a round rim to a tiny hole, and the tunnel joins them.
        let side = |top: bool| grid(24, n, move |u, v| {
            let ((s, c), far, y) = (ring(u % 1.0), r + (1.0 - r) * v, if top { 0.1 } else { -0.1 });
            if top { Vec3::new(c * far, y, s * far) } else { Vec3::new(s * far, y, c * far) }
        });
        let wall = |far: f32, out: bool| grid(24, 1, move |u, v| {
            let ((s, c), y) = (ring(u % 1.0), if out { v * 0.2 - 0.1 } else { 0.1 - v * 0.2 });
            Vec3::new(s * far, y, c * far)
        });
        let all: Vec<_> = [side(true), side(false), wall(1.0, true), wall(r, false)].concat();
        let m = Model::from_triangles(&all).unwrap().simplify(60);
        // Straight down onto points around the middle.
        for (x, z) in [(0.03, 0.01), (-0.05, 0.04), (0.02, -0.08), (-0.2, -0.1)] {
            let covered = m.mesh.faces.iter().any(|f| {
                let [a, b, c] = f.map(|i| m.mesh.points[i as usize]).map(|p| Vec2::new(p.x - x, p.z - z));
                a.perp_dot(b) < 0.0 && b.perp_dot(c) < 0.0 && c.perp_dot(a) < 0.0
            });
            assert!(covered, "there is a hole at {x} {z}");
        }
    }

    #[test]
    fn open_shapes_keep_their_rim() {
        let m = Model::from_triangles(&grid(30, 30, |u, v| Vec3::new(u * 2.0, 0.0, v))).unwrap();
        assert_eq!((m.triangles(), m.size()), (2, Vec3::new(2.0, 0.0, 1.0)));
    }

    #[test]
    fn triangles_that_face_inwards_are_turned() {
        let mut all = ball(12);
        for (i, t) in all.iter_mut().enumerate() {
            if i % 3 == 0 {
                t.swap(0, 1);
            }
        }
        assert!(volume(&Model::from_triangles(&all).unwrap()) > 3.9);
        all.iter_mut().for_each(|t| t.swap(0, 1));
        assert!(volume(&Model::from_triangles(&all).unwrap()) > 3.9);
    }

    #[test]
    fn saving_and_loading_changes_nothing() {
        let m = Model::from_triangles(&ball(40)).unwrap().fit(3.0).simplify(300);
        let again = Model::from_stl(&m.to_stl()).unwrap();
        assert!((again.size() - m.size()).abs().max_element() < 1e-4);
        assert!((volume(&again) - volume(&m)).abs() < 0.02 && again.triangles() <= m.triangles());
    }

    #[test]
    fn it_can_be_moved_stretched_and_mirrored() {
        let m = Model::from_triangles(&ball(10)).unwrap();
        for by in [Mat4::from_scale(Vec3::new(3.0, 1.0, 1.0)), Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)), Mat4::from_rotation_x(2.0)] {
            let mut out = vec![];
            m.each(&by, &mut out, |p, n, _| (p, n));
            assert_eq!(out.len(), m.triangles() * 3);
            for t in out.chunks(3) {
                let n = (t[1].0 - t[0].0).cross(t[2].0 - t[0].0).normalize();
                assert!(t.iter().all(|c| c.1.dot(n) > 0.6), "{n} {t:?}");
            }
        }
    }
}
