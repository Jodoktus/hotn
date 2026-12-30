//! Leaves out the parts of the level mesh that a picture cannot show.
use crate::gfx::{Frame, LevelVertex, Vertex, GLOW, MIRROR, REFLECTS, SHADOW_SIZE, SKY};
use glam::{Mat4, Vec2, Vec3, Vec4};

/// Indices per chunk. Has to be a multiple of three.
const CHUNK: usize = 192;
/// How far the shader lets loose bricks drop.
const FALL: f32 = 2.5;

/// Part of a picture, from -1 to 1 in both directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub const WHOLE: Rect = Rect { min: Vec2::NEG_ONE, max: Vec2::ONE };
    const NONE: Rect = Rect { min: Vec2::INFINITY, max: Vec2::NEG_INFINITY };

    fn add(&mut self, p: Vec2) {
        // Numbers that make no sense must not hide anything.
        let whole = if p.is_finite() { Rect { min: p, max: p } } else { Rect::WHOLE };
        (self.min, self.max) = (self.min.min(whole.min), self.max.max(whole.max));
    }

    /// Grown by `by` on every side and cut off at the edges of the picture. None if nothing is left.
    pub fn grown(self, by: Vec2) -> Option<Rect> {
        let r = Rect { min: (self.min - by).max(Vec2::NEG_ONE), max: (self.max + by).min(Vec2::ONE) };
        r.min.cmplt(r.max).all().then_some(r)
    }

    /// x, y, width and height in a picture of this size.
    fn pixels(self, size: (u32, u32)) -> [u32; 4] {
        let size = Vec2::new(size.0 as f32, size.1 as f32);
        let (from, to) = (((self.min * 0.5 + 0.5) * size).floor(), ((self.max * 0.5 + 0.5) * size).ceil().min(size));
        [from.x as u32, from.y as u32, (to.x - from.x) as u32, (to.y - from.y) as u32]
    }
}

/// What to draw in one of the pictures that only others look at.
pub struct Pass {
    /// The pixels that something will look at: x, y, width, height. Without width there is nothing to draw.
    pub area: [u32; 4],
    pub level: Vec<(u32, u32)>,
    /// Only for shadows: the parts without holes, which are then not in `level`.
    pub opaque: Vec<(u32, u32)>,
}

/// What to draw of the level in one frame, and which passes it takes.
pub struct Plan {
    pub shadow: Option<Pass>,
    pub mirror: Option<Pass>,
    /// What a liquid reflects.
    pub pool: Option<Pass>,
    pub level: Vec<(u32, u32)>,
}

impl Plan {
    /// `mirror` and `pool` say whether they are on, and `small` is the size of the picture in pixels.
    pub fn new(frame: &Frame, chunks: &Chunks, (mirror, pool): (bool, bool), small: (u32, u32)) -> Plan {
        let g = &frame.globals;
        let (ruin, wobbles) = (g.virus[0], g.virus[1] > 0.0);
        let whole: [&[_]; 2] = [&frame.level, &frame.level_unseen];
        let view = View::new(g.view_proj, ruin).wobbling(wobbles);
        // Corners snap to whole pixels, so allow for a few.
        let slack = Vec2::new(6.0 / small.0 as f32, 6.0 / small.1 as f32);
        let shiny = match mirror {
            false => None,
            true if wobbles => Some(Rect::WHOLE),
            true => chunks.shiny(&whole[..1], &[&frame.solid, &frame.blend, &frame.add], &view, g.view_proj, MIRROR).and_then(|r| r.grown(slack)),
        };
        let wet = match pool {
            false => None,
            true if wobbles => Some(Rect::WHOLE),
            // Waves look to the side of where they are.
            true => chunks.shiny(&[], &[&frame.blend], &view, g.view_proj, 255 << REFLECTS).and_then(|r| r.grown(slack))
                .and_then(|r| r.grown(Vec2::splat(0.4))),
        };
        let shadow = (g.sun[3] > 0.0).then(|| {
            let mut cameras = vec![g.view_proj];
            cameras.extend(shiny.map(|_| g.mirror_proj));
            cameras.extend(wet.map(|_| g.pool_proj));
            let seen = if wobbles { Some(Rect::WHOLE) } else { footprint(g.sun_proj, &cameras) };
            // Lookups reach a few texels to the side.
            match seen.and_then(|r| r.grown(Vec2::splat(32.0 / SHADOW_SIZE as f32))) {
                None => Pass { area: [0; 4], level: vec![], opaque: vec![] },
                Some(r) => {
                    let view = View::new(g.sun_proj, ruin).within(g.sun_proj, r);
                    Pass {
                        area: r.pixels((SHADOW_SIZE, SHADOW_SIZE)),
                        level: chunks.visible(&whole, &view, Some(false)),
                        opaque: chunks.visible(&whole, &view, Some(true)),
                    }
                }
            }
        });
        let flipped = |r: Rect, proj: Mat4, plane: [f32; 4]| {
            let mut view = View::new(proj, ruin).wobbling(wobbles).in_front_of(plane);
            if !wobbles {
                view = view.within(proj, r);
            }
            Pass { area: r.pixels(small), level: chunks.visible(&whole, &view, None), opaque: vec![] }
        };
        let mirror = shiny.map(|r| flipped(r, g.mirror_proj, g.mirror));
        let pool = wet.map(|r| flipped(r, g.pool_proj, g.pool_plane()));
        Plan { shadow, mirror, pool, level: chunks.visible(&whole[..1], &view, None) }
    }
}

/// The twelve edges of a box given by its corners, where bits 0, 1 and 2 of the index choose x, y and z.
fn edges() -> impl Iterator<Item = (usize, usize)> {
    (0..8).flat_map(|a| [1, 2, 4].into_iter().filter(move |b| a & b == 0).map(move |b| (a, a | b)))
}

fn corners(min: Vec3, max: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), max, min))
}

/// The part of a line that is in front of all planes.
fn clip(a: Vec3, b: Vec3, planes: &[Vec4]) -> Option<(Vec3, Vec3)> {
    let (mut from, mut to) = (0.0f32, 1.0f32);
    for p in planes {
        let (da, db) = (p.dot(a.extend(1.0)), p.dot(b.extend(1.0)));
        if da < 0.0 && db < 0.0 {
            return None;
        } else if da < 0.0 {
            from = from.max(da / (da - db));
        } else if db < 0.0 {
            to = to.min(da / (da - db));
        }
    }
    (from <= to).then(|| (a.lerp(b, from), a.lerp(b, to)))
}

fn planes(proj: Mat4) -> [Vec4; 6] {
    let [x, y, z, w] = [proj.row(0), proj.row(1), proj.row(2), proj.row(3)];
    [w + x, w - x, w + y, w - y, z, w - z]
}

/// The part of the shadow map that these cameras can look at. None if they see nothing that it covers.
pub fn footprint(sun: Mat4, cameras: &[Mat4]) -> Option<Rect> {
    let mut r = Rect::NONE;
    let whole = corners(Vec3::new(-1.0, -1.0, 0.0), Vec3::ONE);
    for cam in cameras {
        // Two boxes seen from the sun: the map itself, and what the camera sees. Where they overlap
        // is bounded by the edges of each that are inside the other.
        let from_sun = *cam * sun.inverse();
        let to_sun = from_sun.inverse();
        let sight = whole.map(|c| to_sun.project_point3(c));
        if !sight.iter().all(|c| c.is_finite()) {
            return Some(Rect::WHOLE);
        }
        for (a, b) in edges() {
            let inside = [clip(whole[a], whole[b], &planes(from_sun)), clip(sight[a], sight[b], &planes(Mat4::IDENTITY))];
            for (p, q) in inside.into_iter().flatten() {
                r.add(p.truncate());
                r.add(q.truncate());
            }
        }
    }
    r.min.cmple(r.max).all().then_some(r)
}

/// Neighbouring triangles of the level mesh, tested together.
struct Chunk {
    min: Vec3,
    max: Vec3,
    /// From the first level of ruin that shows any of it, up to where the last of it is gone.
    life: (f32, f32),
    sky: bool,
    /// Bounds of the corners that reflect. Empty if none do.
    shiny: (Vec3, Vec3),
    /// Texture layers whose alpha can cut holes in it.
    layers: Vec<u32>,
    opaque: bool,
}

#[derive(Default)]
pub struct Chunks {
    chunks: Vec<Chunk>,
    count: u32,
}

/// What one picture can show.
pub struct View {
    planes: [Vec4; 6],
    everything: bool,
    ruin: f32,
    mirror: Option<Vec4>,
}

impl View {
    /// `proj` is the camera, `ruin` how broken the level is.
    pub fn new(proj: Mat4, ruin: f32) -> View {
        View { planes: planes(proj), everything: false, ruin, mirror: None }
    }

    /// Only this part of the picture matters.
    pub fn within(mut self, proj: Mat4, r: Rect) -> View {
        let [x, y, w] = [proj.row(0), proj.row(1), proj.row(3)];
        self.planes[..4].copy_from_slice(&[x - w * r.min.x, w * r.max.x - x, y - w * r.min.y, w * r.max.y - y]);
        self
    }

    /// The shader moves the level about, so there is no telling what is in view.
    pub fn wobbling(mut self, on: bool) -> View {
        self.everything = on;
        self
    }

    /// Only what is in front of this plane shows, and the sky.
    pub fn in_front_of(mut self, plane: [f32; 4]) -> View {
        self.mirror = Some(plane.into());
        self
    }

    fn sees(&self, c: &Chunk) -> bool {
        if self.ruin < c.life.0 || self.ruin >= c.life.1 {
            return false;
        }
        // The corner that is furthest along the plane's normal. The slack covers rounding.
        let outside = |p: &Vec4| {
            let n = p.truncate();
            let far = Vec3::select(n.cmpge(Vec3::ZERO), c.max, c.min);
            n.dot(far) + p.w < -1e-4 * (n.abs().dot(far.abs()) + p.w.abs())
        };
        self.everything || !(self.planes.iter().any(outside) || !c.sky && self.mirror.iter().any(outside))
    }
}

impl Chunks {
    pub fn new(vertices: &[LevelVertex], indices: &[u32]) -> Chunks {
        let chunks = indices.chunks(CHUNK).map(|part| {
            let mut c = Chunk {
                min: Vec3::INFINITY, max: Vec3::NEG_INFINITY, life: (f32::INFINITY, f32::NEG_INFINITY),
                sky: false, shiny: (Vec3::INFINITY, Vec3::NEG_INFINITY), layers: vec![], opaque: false,
            };
            for i in part {
                let v = &vertices[*i as usize];
                let p = Vec3::from(v.pos);
                let low = if v.falls() { p - Vec3::Y * FALL } else { p };
                c.min = c.min.min(low);
                c.max = c.max.max(p);
                let (from, to) = v.life();
                c.life = (c.life.0.min(from), c.life.1.max(to));
                c.sky |= v.tex & SKY != 0;
                if v.tex & MIRROR != 0 {
                    c.shiny = (c.shiny.0.min(low), c.shiny.1.max(p));
                }
                if v.tex & GLOW == 0 {
                    c.layers.push(v.tex & 1023);
                }
            }
            c.layers.sort_unstable();
            c.layers.dedup();
            c
        }).collect();
        Chunks { chunks, count: indices.len() as u32 }
    }

    /// Where in the picture of camera `proj` a mirror can be, among these ranges and loose triangles. The latter
    /// need one of the bits in `flags`. None if there is no mirror in view.
    pub fn shiny(&self, lists: &[&[(u32, u32)]], loose: &[&[Vertex]], view: &View, proj: Mat4, flags: u32) -> Option<Rect> {
        let mut r = Rect::NONE;
        // What is behind the camera has no place in the picture.
        let ahead = [proj.row(3) - Vec4::W * 1e-3];
        let mut add = |a: Vec3, b: Vec3| {
            if let Some((a, b)) = clip(a, b, &ahead) {
                r.add(proj.project_point3(a).truncate());
                r.add(proj.project_point3(b).truncate());
            }
        };
        for (start, count) in self.visible(lists, view, None) {
            for c in &self.chunks[start as usize / CHUNK..(start + count).div_ceil(CHUNK as u32) as usize] {
                if c.shiny.0.x <= c.shiny.1.x {
                    let box_ = corners(c.shiny.0, c.shiny.1);
                    edges().for_each(|(a, b)| add(box_[a], box_[b]));
                }
            }
        }
        for t in loose.iter().flat_map(|l| l.chunks_exact(3)).filter(|t| t[0].tex & flags != 0) {
            let [a, b, c] = [t[0].pos, t[1].pos, t[2].pos].map(Vec3::from);
            [(a, b), (b, c), (c, a)].into_iter().for_each(|(a, b)| add(a, b));
        }
        r.grown(Vec2::ZERO)
    }

    /// `solid` says for each texture layer whether it has no holes.
    pub fn set_layers(&mut self, solid: &[bool]) {
        for c in &mut self.chunks {
            c.opaque = c.layers.iter().all(|l| solid.get(*l as usize) == Some(&true));
        }
    }

    /// Cuts (first index, count) ranges down to what `view` sees, in the same order. With `opaque`,
    /// only chunks with or without holes.
    pub fn visible(&self, lists: &[&[(u32, u32)]], view: &View, opaque: Option<bool>) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = vec![];
        let mut push = |start: u32, end: u32| match out.last_mut() {
            Some((s, n)) if *s + *n == start => *n += end - start,
            _ => out.push((start, end - start)),
        };
        for &(start, count) in lists.iter().copied().flatten() {
            let end = start.saturating_add(count).min(self.count);
            // Chunks hold whole triangles, so a range that starts inside one cannot be cut.
            if start % 3 != 0 {
                if opaque != Some(true) && start < end {
                    push(start, end);
                }
                continue;
            }
            let mut at = start;
            while at < end {
                let i = at as usize / CHUNK;
                let next = end.min(((i + 1) * CHUNK) as u32);
                let c = &self.chunks[i];
                if opaque.is_none_or(|o| o == c.opaque) && view.sees(c) {
                    push(at, next);
                }
                at = next;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One chunk of small triangles at each x, looked at along -Z from the origin.
    fn row(xs: &[f32], tex: u32, life: [f32; 2], extra: f32) -> Chunks {
        let v: Vec<LevelVertex> = xs.iter()
            .flat_map(|x| (0..CHUNK).map(move |i| [x + (i % 3) as f32 * 0.1, (i % 2) as f32 * 0.1, -10.0]))
            .map(|p| LevelVertex::new(p, [0.0; 2], tex, [1.0; 3], [1.0; 3], 0.0, life, extra)).collect();
        Chunks::new(&v, &(0..v.len() as u32).collect::<Vec<_>>())
    }

    fn view(ruin: f32) -> View {
        View::new(Mat4::perspective_rh(1.0, 1.0, 0.1, 100.0), ruin)
    }

    const N: u32 = CHUNK as u32;
    const ALL: &[&[(u32, u32)]] = &[&[(0, 4 * N)]];

    #[test]
    fn keeps_what_is_in_view_in_order() {
        let c = row(&[-50.0, 0.0, 1.0, 50.0], 0, [0.0, 9.0], 0.0);
        assert_eq!(c.visible(ALL, &view(0.0), None), [(N, 2 * N)]);
        assert_eq!(c.visible(ALL, &view(0.0).wobbling(true), None), [(0, 4 * N)]);
        assert_eq!(c.visible(&[&[(2 * N + 3, 6), (N - 3, 9)]], &view(0.0), None), [(2 * N + 3, 6), (N, 6)]);
    }

    #[test]
    fn never_cuts_a_triangle_in_two() {
        let c = row(&[-50.0, 0.0], 0, [0.0, 9.0], 0.0);
        assert_eq!(c.visible(&[&[(1, 2 * N - 3)]], &view(0.0), None), [(1, 2 * N - 3)]);
        assert_eq!(c.visible(&[&[(N, 99 * N)]], &view(0.0), None), [(N, N)]);
    }

    #[test]
    fn follows_the_life_of_the_level() {
        let c = row(&[0.0], 0, [0.25, 0.5], 0.0);
        for (ruin, shown) in [(0.2, 0), (0.25, 1), (0.49, 1), (0.5, 0)] {
            assert_eq!(c.visible(&[&[(0, N)]], &view(ruin), None).len(), shown, "{ruin}");
        }
    }

    #[test]
    fn bricks_can_fall_into_view() {
        let up = Mat4::from_translation(Vec3::Y * -7.0);
        let see = |extra| {
            let v = View::new(Mat4::perspective_rh(1.0, 1.0, 0.1, 100.0) * up.inverse(), 0.0);
            row(&[0.0], 0, [0.0, 9.0], extra).visible(&[&[(0, N)]], &v, None).len()
        };
        assert_eq!((see(0.0), see(2.0)), (0, 1));
    }

    #[test]
    fn mirror_leaves_out_what_is_behind_it_but_not_the_sky() {
        let see = |tex, height: f32| row(&[0.0], tex, [0.0, 9.0], 0.0)
            .visible(&[&[(0, N)]], &view(0.0).in_front_of([0.0, 1.0, 0.0, -height]), None).len();
        assert_eq!((see(0, -1.0), see(0, 0.05), see(0, 1.0), see(SKY, 1.0)), (1, 1, 0, 1));
    }

    #[test]
    fn knows_which_chunks_have_no_holes() {
        let mut c = row(&[0.0], 1, [0.0, 9.0], 0.0);
        let mut opaque = |solid: &[bool]| {
            c.set_layers(solid);
            c.visible(&[&[(0, N)]], &view(0.0), Some(true)).len()
        };
        assert_eq!((opaque(&[true, true]), opaque(&[true, false]), opaque(&[true])), (1, 0, 0));
    }

    #[test]
    fn mirror_area_covers_the_floor_and_not_the_sky() {
        let proj = Mat4::perspective_rh(1.0, 1.0, 0.1, 100.0);
        // A floor two metres down, from behind the camera to far ahead.
        let floor = |tex| {
            let v = [[-50.0, -2.0, 20.0], [50.0, -2.0, 20.0], [0.0, -2.0, -40.0]]
                .map(|p| LevelVertex::new(p, [0.0; 2], tex, [1.0; 3], [1.0; 3], 0.0, [0.0, 9.0], 0.0));
            Chunks::new(&v, &[0, 1, 2])
        };
        let see = |tex| floor(tex).shiny(&[&[(0, 3)]], &[], &view(0.0), proj, MIRROR);
        let far = proj.project_point3(Vec3::new(0.0, -2.0, -40.0)).y;
        let r = see(MIRROR).unwrap();
        assert_eq!((r.min, r.max.x), (Vec2::NEG_ONE, 1.0));
        assert!((r.max.y - far).abs() < 1e-3, "{r:?}");
        assert_eq!(see(0), None);
        let loose = [[-1.0, 0.0, -10.0], [1.0, 0.0, -10.0], [0.0, 1.0, -10.0]].map(|pos| Vertex { pos, uv: [0.0; 2], tex: MIRROR, color: [1.0; 4] });
        let r = floor(0).shiny(&[], &[&loose], &view(0.0), proj, MIRROR).unwrap();
        assert!(r.min.y.abs() < 1e-3 && r.max.x < 0.2, "{r:?}");
    }

    #[test]
    fn footprint_holds_everything_a_camera_sees() {
        let sun = Mat4::orthographic_rh(-30.0, 30.0, -30.0, 30.0, -90.0, 90.0) * Mat4::look_to_rh(Vec3::ZERO, Vec3::new(-0.5, -0.8, -0.3).normalize(), Vec3::Y);
        let lens = Mat4::perspective_rh(1.0, 1.5, 0.06, 500.0);
        let mut smaller = 0;
        for i in 0..24 {
            let a = i as f32 * 0.7;
            let cam = lens * Mat4::look_to_rh(Vec3::new(a.sin() * 9.0, 2.0, 1.0), Vec3::new(a.cos(), a.sin() * 0.6, a.sin()).normalize(), Vec3::Y);
            let r = footprint(sun, &[cam]).unwrap();
            smaller += (r.max - r.min).element_product().lt(&3.0) as i32;
            let back = cam.inverse();
            for n in 0..4000 {
                let ndc = Vec3::new((n % 20) as f32 / 9.5 - 1.0, (n / 20 % 20) as f32 / 9.5 - 1.0, 1.0 - 0.5f32.powi(n / 400 + 3));
                let p = sun.project_point3(back.project_point3(ndc));
                if p.truncate().abs().max_element() <= 1.0 && (0.0..=1.0).contains(&p.z) {
                    let q = p.truncate();
                    assert!(q.cmpge(r.min - 1e-3).all() && q.cmple(r.max + 1e-3).all(), "{q} is not in {r:?}");
                }
            }
        }
        assert!(smaller > 12, "{smaller}");
        let away = lens * Mat4::look_to_rh(Vec3::X * 900.0, Vec3::X, Vec3::Y);
        assert_eq!(footprint(sun, &[away]), None);
    }
}
