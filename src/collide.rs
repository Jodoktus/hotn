//! Keeps things from passing through each other: players and balls against the level, against things that move,
//! and against one another.
//!
//! ```
//! use hotn::prelude::*;
//! // The same level that you draw.
//! let level = Level::build(Light::day(), |b| b.block(vec3(0.0, -0.5, 0.0), vec3(20.0, 1.0, 20.0), WHITE, Vec3::ONE));
//! let mut world = World::from_level(&level);
//! let me = world.add(Body::player(vec3(0.0, 2.0, 0.0)));
//! for _ in 0..120 {
//!     world.step(1.0 / 60.0);
//! }
//! // It fell to the floor and stands there.
//! assert!(world.bodies[me].grounded && world.bodies[me].foot().y.abs() < 0.01);
//! // From now on, in every frame:
//! world.bodies[me].walk(vec3(0.0, 0.0, -4.0));
//! world.step(1.0 / 60.0);
//! ```
use crate::gfx::{LevelVertex, Vertex, SKY};
use crate::mesh::Level;
use glam::{IVec3, Quat, Vec3, Vec3A};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::Range;

/// Steeper ground than this does not hold a player. It is the height of the ground's normal, so about 45 degrees.
const WALKABLE: f32 = 0.7;
/// Edge of a grid cell in metres.
const CELL: f32 = 4.0;
/// Nothing gets faster, in metres per second.
const FASTEST: f32 = 60.0;

/// A ball, or an upright capsule if it is higher than it is wide.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// The middle.
    pub pos: Vec3,
    /// Metres per second.
    pub speed: Vec3,
    /// Metres.
    pub radius: f32,
    /// From bottom to top, at least twice the radius.
    pub height: f32,
    /// Heavy bodies push light ones away.
    pub weight: f32,
    /// How much of its speed it keeps when it hits something, from 0 to 1.
    pub bounce: f32,
    /// How well it holds on to what it touches, from 0 for ice to 1.
    pub grip: f32,
    /// 1 falls as usual, 0 floats.
    pub gravity: f32,
    /// Climbs steps up to this height, and stands still on slopes. 0 for things that roll.
    pub climb: f32,
    /// Stays where it is, whatever hits it.
    pub fixed: bool,
    /// Whether it stood on something in the last step.
    pub grounded: bool,
    /// Which way up it is. Balls turn as they roll.
    pub turn: Quat,
}

impl Body {
    /// A ball that falls, bounces and rolls. Draw it with [`Builder::ball`](crate::mesh::Builder::ball).
    pub fn ball(pos: Vec3, radius: f32) -> Body {
        Body {
            pos, speed: Vec3::ZERO, radius, height: radius * 2.0, weight: radius.powi(3) * 400.0, bounce: 0.5, grip: 0.25, gravity: 1.0,
            climb: 0.0, fixed: false, grounded: false, turn: Quat::IDENTITY,
        }
    }

    /// Someone 1.75 m tall whose feet are at `foot`. Move them with
    /// [`Body::walk`] and [`Body::jump`].
    pub fn player(foot: Vec3) -> Body {
        let mut b = Body { height: 1.75, weight: 80.0, bounce: 0.0, grip: 0.0, climb: 0.4, ..Body::ball(foot, 0.3) };
        b.pos.y += b.height / 2.0;
        b
    }

    /// Goes this way until the next call, in metres per second. Up and down stay as they are, so call it in every
    /// frame, also with `Vec3::ZERO` to stop.
    pub fn walk(&mut self, speed: Vec3) {
        (self.speed.x, self.speed.z) = (speed.x, speed.z);
    }

    /// Jumps about `height` metres high with the usual gravity. Only from the ground: false if there is none.
    pub fn jump(&mut self, height: f32) -> bool {
        let stood = self.grounded;
        if stood {
            self.speed.y = (2.0 * 9.81 * height.max(0.0)).sqrt();
            self.grounded = false;
        }
        stood
    }

    /// Where a player's eyes are, a little below the top.
    pub fn eye(&self) -> Vec3 {
        self.foot() + Vec3::Y * (self.height * 0.925)
    }

    /// The lowest point.
    pub fn foot(&self) -> Vec3 {
        self.pos - Vec3::Y * (self.height / 2.0)
    }

    /// The ends of the line inside that is `radius` away from the skin.
    fn line(&self) -> (Vec3, Vec3) {
        let half = Vec3::Y * (self.height / 2.0 - self.radius).max(0.0);
        (self.pos - half, self.pos + half)
    }

    fn lightness(&self) -> f32 {
        if self.fixed { 0.0 } else { 1.0 / self.weight.max(1e-3) }
    }
}

/// Where a body touches something.
#[derive(Clone, Copy)]
struct Touch {
    /// Points out of the thing it touches.
    normal: Vec3,
    depth: f32,
    /// The thing moves by itself.
    moving: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Triangle(pub(crate) [Vec3; 3]);

impl Triangle {
    pub(crate) fn bounds(&self) -> (Vec3, Vec3) {
        let [a, b, c] = self.0;
        (a.min(b).min(c), a.max(b).max(c))
    }

    fn is_flat(&self) -> bool {
        let [a, b, c] = self.0;
        (b - a).cross(c - a).length_squared() < 1e-12
    }

    /// The point on it that is closest to `p`.
    pub(crate) fn closest(&self, p: Vec3) -> Vec3 {
        let [a, b, c] = self.0;
        let (ab, ac, ap) = (b - a, c - a, p - a);
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return a;
        }
        let bp = p - b;
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        if d3 >= 0.0 && d4 <= d3 {
            return b;
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            return a + ab * (d1 / (d1 - d3));
        }
        let cp = p - c;
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return c;
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            return a + ac * (d2 / (d2 - d6));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 >= d3 && d5 >= d6 {
            return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
        }
        let all = 1.0 / (va + vb + vc);
        a + ab * (vb * all) + ac * (vc * all)
    }

    /// Where an upright line comes closest: a point on the line, and one on the triangle.
    fn near(&self, low: Vec3, high: Vec3) -> (Vec3, Vec3) {
        let mut best = (low, self.closest(low));
        let mut try_it = |on: Vec3, at: Vec3| {
            if on.distance_squared(at) < best.0.distance_squared(best.1) {
                best = (on, at);
            }
        };
        if high.y - low.y > 1e-5 {
            try_it(high, self.closest(high));
            for i in 0..3 {
                let (on, at) = between(low, high, self.0[i], self.0[(i + 1) % 3]);
                try_it(on, at);
            }
        }
        best
    }

    /// Where a body with this line inside touches it.
    fn touch(&self, (low, high): (Vec3, Vec3), radius: f32) -> Option<Touch> {
        let (on, at) = self.near(low, high);
        let away = on - at;
        let far = away.length();
        if far >= radius {
            return None;
        }
        let [a, b, c] = self.0;
        let normal = if far > 1e-5 { away / far } else { (b - a).cross(c - a).normalize_or(Vec3::Y) };
        Some(Touch { normal, depth: radius - far, moving: false })
    }
}

/// The box around something.
#[derive(Clone, Copy)]
struct Bounds {
    min: Vec3A,
    max: Vec3A,
}

impl Bounds {
    fn new((min, max): (Vec3, Vec3)) -> Bounds {
        Bounds { min: min.into(), max: max.into() }
    }

    #[inline]
    fn misses(&self, other: &Bounds) -> bool {
        self.min.cmpgt(other.max).any() || self.max.cmplt(other.min).any()
    }
}

/// Mixes the three numbers of a cell. The usual hasher keeps attackers out, which costs a lot and is no use here.
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_i32(*b as i32));
    }

    fn write_i32(&mut self, n: i32) {
        self.0 = (self.0.rotate_left(5) ^ n as u32 as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    }

    fn finish(&self) -> u64 {
        // The table looks at the lowest and the highest bits, and only the high ones are well mixed.
        self.0 ^ self.0 >> 32
    }
}

/// Where the lines from `a` to `b` and from `c` to `d` come closest: a point on each.
fn between(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> (Vec3, Vec3) {
    let (u, w, r) = (b - a, d - c, a - c);
    let (uu, ww, uw, ur, wr) = (u.dot(u), w.dot(w), u.dot(w), u.dot(r), w.dot(r));
    if ww < 1e-10 {
        return (a + u * (-ur / uu.max(1e-10)).clamp(0.0, 1.0), c);
    }
    let across = uu * ww - uw * uw;
    let mut s = if across > 1e-10 { ((uw * wr - ur * ww) / across).clamp(0.0, 1.0) } else { 0.0 };
    let t = ((uw * s + wr) / ww).clamp(0.0, 1.0);
    s = ((uw * t - ur) / uu.max(1e-10)).clamp(0.0, 1.0);
    (a + u * s, c + w * t)
}

/// Everything that can touch.
///
/// The level never moves. [`World::set_moving`] is for things that you move yourself, and `bodies` for what moves by
/// itself.
#[derive(Default)]
pub struct World {
    /// Players, balls and whatever else moves by itself.
    pub bodies: Vec<Body>,
    /// Metres per second, every second.
    pub gravity: f32,
    pub(crate) level: Vec<Triangle>,
    /// Which part of `list` and `bounds` belongs to a cell of the grid.
    cells: HashMap<IVec3, Range<u32>, BuildHasherDefault<Mix>>,
    /// Places in `level`, cell by cell. Triangles that are too large for the grid, such as the ground, come last.
    list: Vec<u32>,
    /// The box around each triangle in `list`. Most are out of reach, and this tells without looking at them.
    bounds: Vec<Bounds>,
    /// Where the large ones start in `list`.
    large: usize,
    moving: Vec<(Triangle, Bounds)>,
}

fn cell(p: Vec3) -> IVec3 {
    (p / CELL).floor().as_ivec3()
}

impl World {
    /// Makes everything in `level` solid.
    pub fn from_level(level: &Level) -> World {
        World::new(&level.vertices, &level.indices)
    }

    /// Adds a body, and returns its place in `bodies`.
    pub fn add(&mut self, body: Body) -> usize {
        self.bodies.push(body);
        self.bodies.len() - 1
    }

    /// Takes the level mesh, as `Gfx::set_static` does. All of it becomes solid.
    pub fn new(vertices: &[LevelVertex], indices: &[u32]) -> World {
        let mut w = World { gravity: 9.81, ..World::default() };
        // For each entry in the grid, the number of its cell and the triangle.
        let (mut entries, mut large): (Vec<(u32, u32)>, Vec<u32>) = (vec![], vec![]);
        let mut sizes: Vec<u32> = vec![];
        // Neighbours in the list are mostly in the same cell.
        let mut last: Option<(IVec3, u32)> = None;
        for t in indices.chunks_exact(3) {
            let t = [t[0], t[1], t[2]].map(|i| &vertices[i as usize]);
            if t[0].tex & SKY != 0 {
                continue;
            }
            let t = Triangle(t.map(|p| p.pos.into()));
            if t.is_flat() {
                continue;
            }
            let n = w.level.len() as u32;
            w.level.push(t);
            let (min, max) = t.bounds();
            let (low, high) = (cell(min - 0.01), cell(max + 0.01));
            let size = (high - low + 1).as_i64vec3();
            if size.x * size.y * size.z > 256 {
                large.push(n);
                continue;
            }
            for x in low.x..=high.x {
                for y in low.y..=high.y {
                    for z in low.z..=high.z {
                        let at = IVec3::new(x, y, z);
                        let number = last.filter(|l| l.0 == at).map_or_else(|| {
                            // Until all are counted, the range holds only the number of the cell.
                            let new = sizes.len() as u32;
                            let number = w.cells.entry(at).or_insert(new..new).start;
                            if number == new {
                                sizes.push(0);
                            }
                            number
                        }, |l| l.1);
                        last = Some((at, number));
                        sizes[number as usize] += 1;
                        entries.push((number, n));
                    }
                }
            }
        }
        let mut ends = sizes;
        let mut sum = 0;
        for n in &mut ends {
            // Starts for now. Filling in the cells moves them on to the ends.
            sum += std::mem::replace(n, sum);
        }
        let starts = ends.clone();
        w.list = vec![0; entries.len()];
        for (cell, n) in entries {
            let at = &mut ends[cell as usize];
            w.list[*at as usize] = n;
            *at += 1;
        }
        w.cells.values_mut().for_each(|r| *r = starts[r.start as usize]..ends[r.start as usize]);
        w.large = w.list.len();
        w.list.append(&mut large);
        w.bounds = w.list.iter().map(|i| Bounds::new(w.level[*i as usize].bounds())).collect();
        w
    }

    /// Things that move by themselves and push bodies aside, such as cars. Pass the triangles of each frame, for
    /// one `Frame::solid`. Only those near a body are kept.
    pub fn set_moving(&mut self, triangles: &[Vertex]) {
        self.moving.clear();
        let reach = |b: &Body| Vec3::new(b.radius, b.height / 2.0, b.radius) + 1.0;
        let near: Vec<_> = self.bodies.iter().filter(|b| !b.fixed).map(|b| Bounds::new((b.pos - reach(b), b.pos + reach(b)))).collect();
        let Some(all) = near.iter().copied().reduce(|a, b| Bounds { min: a.min.min(b.min), max: a.max.max(b.max) }) else { return };
        for t in triangles.chunks_exact(3) {
            let (tex, t) = (t[0].tex, Triangle([t[0].pos.into(), t[1].pos.into(), t[2].pos.into()]));
            let bounds = Bounds::new(t.bounds());
            if tex & SKY == 0 && !bounds.misses(&all) && near.iter().any(|b| !bounds.misses(b)) && !t.is_flat() {
                self.moving.push((t, bounds));
            }
        }
    }

    /// The deepest touch.
    fn deepest(&self, body: &Body) -> Option<Touch> {
        let mut best: Option<Touch> = None;
        let line = body.line();
        let skin = Bounds::new((line.0 - body.radius, line.1 + body.radius));
        let mut look = |t: &Triangle, moving: bool| {
            if let Some(t) = t.touch(line, body.radius).filter(|t| best.is_none_or(|b| t.depth > b.depth)) {
                best = Some(Touch { moving, ..t });
            }
        };
        let mut part = |r: Range<usize>| {
            for (b, i) in self.bounds[r.clone()].iter().zip(&self.list[r]) {
                if !b.misses(&skin) {
                    look(&self.level[*i as usize], false);
                }
            }
        };
        let reach = Vec3::new(body.radius, body.height / 2.0, body.radius);
        let (low, high) = (cell(body.pos - reach), cell(body.pos + reach));
        // Some triangles come more than once.
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    if let Some(r) = self.cells.get(&IVec3::new(x, y, z)) {
                        part(r.start as usize..r.end as usize);
                    }
                }
            }
        }
        part(self.large..self.list.len());
        for (t, b) in &self.moving {
            if !b.misses(&skin) {
                look(t, true);
            }
        }
        best
    }

    /// Whether a body has room here, without touching the level or anything in `set_moving`.
    pub fn is_free(&self, body: &Body) -> bool {
        self.deepest(body).is_none_or(|t| t.depth < 1e-3)
    }

    /// Moves everything on. Pass the seconds since the last frame; long ones are cut up as needed.
    pub fn step(&mut self, seconds: f32) {
        let seconds = seconds.clamp(0.0, 0.25);
        // Nobody may move further at once than half their radius, or they could jump over a wall.
        let mut parts = seconds * 120.0;
        for b in self.bodies.iter().filter(|b| !b.fixed) {
            let fastest = b.speed.length().min(FASTEST) + self.gravity * b.gravity.abs() * seconds;
            parts = parts.max(fastest * seconds / (b.radius * 0.5));
        }
        let parts = parts.ceil().max(1.0) as u32;
        for _ in 0..parts {
            self.part(seconds / parts as f32, seconds);
        }
    }

    fn part(&mut self, seconds: f32, whole: f32) {
        for i in 0..self.bodies.len() {
            let mut b = self.bodies[i];
            if !b.fixed {
                b.speed.y -= self.gravity * b.gravity * seconds;
                b.speed = b.speed.clamp_length_max(FASTEST);
                b.pos += b.speed * seconds;
                self.settle(&mut b, seconds, whole);
                self.bodies[i] = b;
            }
        }
        // Then against each other.
        let mut spots = Spots::default();
        self.bodies.iter().for_each(|b| spots.add(b));
        for i in 0..self.bodies.len() {
            let mut from = i + 1;
            while let Some(j) = spots.next(i, from) {
                let (first, rest) = self.bodies.split_at_mut(j);
                collide(&mut first[i], &mut rest[0]);
                spots.set(i, &first[i]);
                spots.set(j, &rest[0]);
                from = j + 1;
            }
        }
    }

    /// Takes a body out of all that it is stuck in. `whole` is the time since things moved last.
    fn settle(&self, b: &mut Body, seconds: f32, whole: f32) {
        let stood = b.grounded;
        b.grounded = false;
        for _ in 0..6 {
            let Some(t) = self.deepest(b) else { break };
            if t.depth < 1e-5 {
                break;
            }
            let steady = b.climb > 0.0 && t.normal.y > WALKABLE;
            if b.climb > 0.0 && stood && t.normal.y.abs() <= WALKABLE && b.speed.y < 0.5 && self.climb(b, t.normal) {
                b.grounded = true;
                b.speed.y = 0.0;
                continue;
            }
            let into = b.speed.dot(t.normal);
            if steady {
                // Straight up, so that nobody slides down gentle slopes.
                b.pos.y += t.depth / t.normal.y;
                b.speed.y = b.speed.y.max(0.0);
            } else {
                b.pos += t.normal * t.depth;
                if into < 0.0 {
                    // Slow hits do not bounce, or things would never come to rest.
                    let bounce = if into < -0.8 { b.bounce } else { 0.0 };
                    b.speed -= t.normal * into * (1.0 + bounce);
                }
                if t.moving {
                    // It takes the body along, as fast as it must have come.
                    let push = (t.depth / whole).min(15.0) - b.speed.dot(t.normal);
                    b.speed += t.normal * push.max(0.0);
                }
            }
            b.grounded |= t.normal.y > 0.5;
            if b.climb == 0.0 {
                let along = b.speed - t.normal * b.speed.dot(t.normal);
                // Rolls without sliding.
                let spin = t.normal.cross(along) / b.radius * seconds;
                b.turn = (Quat::from_scaled_axis(spin) * b.turn).normalize();
                b.speed -= along * (b.grip * 2.0 * seconds).min(1.0);
            }
        }
    }

    /// Tries to get up on something low. True if that worked.
    fn climb(&self, b: &mut Body, normal: Vec3) -> bool {
        let mut up = *b;
        // A little further on, or a wall that is barely touched would count as free.
        up.pos -= Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero() * 0.05;
        up.pos.y += b.climb;
        if self.deepest(&up).is_some_and(|t| t.depth > 0.002) {
            return false;
        }
        // Down again, as far as there is room.
        let (mut free, mut stuck) = (b.climb, 0.0);
        for _ in 0..8 {
            let middle = (free + stuck) / 2.0;
            up.pos.y = b.pos.y + middle;
            if self.deepest(&up).is_none_or(|t| t.depth < 0.002) { free = middle } else { stuck = middle }
        }
        b.pos.y += free;
        true
    }
}

/// Where bodies are as seen from above. Side by side in memory, eight can be compared at once.
#[derive(Default)]
struct Spots {
    x: Vec<f32>,
    z: Vec<f32>,
    radius: Vec<f32>,
}

impl Spots {
    fn add(&mut self, b: &Body) {
        self.x.push(b.pos.x);
        self.z.push(b.pos.z);
        self.radius.push(b.radius);
    }

    fn set(&mut self, i: usize, b: &Body) {
        (self.x[i], self.z[i]) = (b.pos.x, b.pos.z);
    }

    /// The first body in the list, starting at `from`, that could touch body `i`.
    fn next(&self, i: usize, from: usize) -> Option<usize> {
        let (x, z, radius) = (self.x[i], self.z[i], self.radius[i]);
        // A little more than they reach, for rounding. Numbers that make no sense count as near.
        let far = |x2: f32, z2: f32, r2: f32| {
            let (dx, dz, reach) = (x - x2, z - z2, radius + r2);
            dx * dx + dz * dz > reach * reach * 1.001
        };
        let (xs, zs, rs) = (&self.x[from..], &self.z[from..], &self.radius[from..]);
        let mut at = 0;
        for ((x, z), r) in xs.chunks_exact(8).zip(zs.chunks_exact(8)).zip(rs.chunks_exact(8)) {
            if (0..8).fold(true, |all, k| all & far(x[k], z[k], r[k])) {
                at += 8;
            } else {
                break;
            }
        }
        (at..xs.len()).find(|k| !far(xs[*k], zs[*k], rs[*k])).map(|k| from + k)
    }
}

/// Pushes two bodies apart, the lighter one further.
fn collide(a: &mut Body, b: &mut Body) {
    let all = a.lightness() + b.lightness();
    let ((a0, a1), (b0, b1)) = (a.line(), b.line());
    // Both lines are upright, so only their heights matter.
    let y = if a0.y > b1.y { a0.y - b1.y } else if b0.y > a1.y { a1.y - b0.y } else { 0.0 };
    let away = Vec3::new(a.pos.x - b.pos.x, y, a.pos.z - b.pos.z);
    let (far, reach) = (away.length(), a.radius + b.radius);
    if far >= reach || all == 0.0 {
        return;
    }
    let normal = if far > 1e-5 { away / far } else { Vec3::Y };
    let push = normal * ((reach - far) / all);
    a.pos += push * a.lightness();
    b.pos -= push * b.lightness();
    if normal.y.abs() > 0.5 {
        if normal.y > 0.0 { a.grounded = true } else { b.grounded = true }
    }
    let into = (a.speed - b.speed).dot(normal);
    if into < 0.0 {
        let bounce = if into < -0.8 { a.bounce.max(b.bounce) } else { 0.0 };
        let hit = normal * (-into * (1.0 + bounce) / all);
        a.speed += hit * a.lightness();
        b.speed -= hit * b.lightness();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world of boxes, given by two corners each.
    fn world(boxes: &[[[f32; 3]; 2]]) -> World {
        let mut points = vec![];
        for [a, b] in boxes {
            let p = |i: usize| [[a, b][i & 1][0], [a, b][i >> 1 & 1][1], [a, b][i >> 2 & 1][2]];
            for q in [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]] {
                points.extend([0, 1, 2, 0, 2, 3].map(|k| p(q[k])));
            }
        }
        let mesh: Vec<_> = points.iter().map(|p| LevelVertex::new(*p, [0.0; 2], 0, [1.0; 3], [1.0; 3], 9.0, [0.0, 9.0], 0.0)).collect();
        World::new(&mesh, &(0..mesh.len() as u32).collect::<Vec<_>>())
    }

    const GROUND: [[f32; 3]; 2] = [[-50.0, -1.0, -50.0], [50.0, 0.0, 50.0]];

    fn run(w: &mut World, seconds: f32, mut each: impl FnMut(&mut World)) {
        for _ in 0..(seconds * 60.0) as u32 {
            each(w);
            w.step(1.0 / 60.0);
        }
    }

    #[test]
    fn a_ball_comes_to_rest_on_the_ground() {
        let mut w = world(&[GROUND]);
        w.bodies.push(Body::ball(Vec3::new(0.3, 6.0, 0.2), 0.25));
        run(&mut w, 8.0, |w| assert!(w.bodies[0].pos.y > 0.2, "in the ground: {:?}", w.bodies[0].pos));
        let b = w.bodies[0];
        assert!(b.grounded && (b.pos.y - 0.25).abs() < 0.01 && b.speed.length() < 0.1, "{b:?}");
    }

    #[test]
    fn nothing_gets_through_a_thin_wall_however_fast() {
        for speed in [2.0, 20.0, 200.0] {
            let mut w = world(&[GROUND, [[4.0, 0.0, -20.0], [4.01, 9.0, 20.0]]]);
            w.bodies.push(Body::player(Vec3::ZERO));
            w.bodies.push(Body::ball(Vec3::new(0.0, 1.0, 5.0), 0.1));
            run(&mut w, 2.0, |w| w.bodies.iter_mut().for_each(|b| b.speed.x = speed));
            for b in &w.bodies {
                assert!(b.pos.x < 4.0 - b.radius + 0.01 && b.pos.x > 3.0, "at {speed} m/s: {b:?}");
            }
        }
    }

    #[test]
    fn a_player_slides_along_a_wall() {
        let mut w = world(&[GROUND, [[2.0, 0.0, -20.0], [3.0, 3.0, 20.0]]]);
        w.bodies.push(Body::player(Vec3::ZERO));
        run(&mut w, 2.0, |w| (w.bodies[0].speed.x, w.bodies[0].speed.z) = (3.0, 3.0));
        let p = w.bodies[0].pos;
        assert!((p.x - 1.7).abs() < 0.02 && p.z > 5.5, "{p}");
    }

    #[test]
    fn a_player_climbs_stairs_but_no_walls() {
        let stairs: Vec<_> = (0..8).map(|i| { let i = i as f32; [[2.0 + i * 0.4, 0.0, -2.0], [9.0, 0.25 * (i + 1.0), 2.0]] }).collect();
        let mut w = world(&[&[GROUND, [[2.0, 0.0, 6.0], [9.0, 0.8, 9.0]]], &stairs[..]].concat());
        w.bodies.push(Body::player(Vec3::ZERO));
        w.bodies.push(Body::player(Vec3::new(0.0, 0.0, 7.5)));
        run(&mut w, 3.0, |w| w.bodies.iter_mut().for_each(|b| b.speed.x = 2.5));
        let [a, b] = [w.bodies[0].foot(), w.bodies[1].foot()];
        assert!((a.y - 2.0).abs() < 0.02 && a.x > 5.0, "on the stairs: {a}");
        assert!(b.y < 0.02 && b.x < 1.75, "at the wall: {b}");
    }

    #[test]
    fn balls_and_players_keep_apart() {
        let mut w = world(&[GROUND, [[-3.0, 0.0, -3.0], [-2.0, 4.0, 3.0]], [[2.0, 0.0, -3.0], [3.0, 4.0, 3.0]], [[-3.0, 0.0, -3.0], [3.0, 4.0, -2.0]], [[-3.0, 0.0, 2.0], [3.0, 4.0, 3.0]]]);
        w.bodies.push(Body::player(Vec3::ZERO));
        for i in 0..40 {
            w.bodies.push(Body::ball(Vec3::new((i % 5) as f32 * 0.6 - 1.2, 2.5 + (i / 5) as f32 * 0.6, (i % 3) as f32 * 0.5 - 0.5), 0.25));
        }
        run(&mut w, 6.0, |_| {});
        for (i, a) in w.bodies.iter().enumerate() {
            assert!(a.pos.x.abs() < 2.0 && a.pos.z.abs() < 2.0 && a.foot().y > -0.03, "{i} got out: {:?}", a.pos);
            for b in &w.bodies[i + 1..] {
                let (mut x, mut y) = (*a, *b);
                collide(&mut x, &mut y);
                assert!(x.pos.distance(a.pos) + y.pos.distance(b.pos) < 0.05, "{:?} is in {:?}", a.pos, b.pos);
            }
        }
    }

    #[test]
    fn spots_miss_nobody() {
        let mut spots = Spots::default();
        let bodies: Vec<_> = (0..100).map(|i| {
            let i = i as f32;
            Body::ball(Vec3::new((i * 7.3).sin() * 4.0, 0.0, (i * 3.1).cos() * 4.0), 0.2 + (i * 1.7).sin().abs() * 0.3)
        }).collect();
        bodies.iter().for_each(|b| spots.add(b));
        let mut count = 0;
        for (i, a) in bodies.iter().enumerate() {
            let mut from = i + 1;
            for (j, b) in bodies.iter().enumerate().skip(i + 1) {
                if a.pos.distance(b.pos) < a.radius + b.radius {
                    while from < j && spots.next(i, from) != Some(j) {
                        from += 1;
                    }
                    assert_eq!(spots.next(i, from), Some(j), "{i} and {j}");
                    (from, count) = (j + 1, count + 1);
                }
            }
        }
        assert!(count > 100, "{count}");
    }

    #[test]
    fn moving_things_push() {
        let mut w = world(&[GROUND]);
        w.bodies.push(Body::player(Vec3::ZERO));
        for i in 0..120 {
            let x = -3.0 + i as f32 / 60.0 * 3.0;
            let p = |y: f32, z: f32| Vertex { pos: [x, y, z], uv: [0.0; 2], tex: 0, color: [1.0; 4] };
            w.set_moving(&[p(0.0, -2.0), p(3.0, -2.0), p(3.0, 2.0), p(0.0, -2.0), p(3.0, 2.0), p(0.0, 2.0)]);
            w.step(1.0 / 60.0);
        }
        assert!(w.bodies[0].pos.x > 3.2, "{:?}", w.bodies[0].pos);
    }

    #[test]
    fn a_player_stands_still_on_a_slope_and_a_ball_rolls() {
        let p = |x: f32, z: f32| LevelVertex::new([x, x * -0.5, z], [0.0; 2], 0, [1.0; 3], [1.0; 3], 9.0, [0.0, 9.0], 0.0);
        let mut w = World::new(&[p(-20.0, -20.0), p(-20.0, 20.0), p(40.0, 20.0), p(40.0, -20.0)], &[0, 1, 2, 0, 2, 3]);
        w.bodies.push(Body::player(Vec3::new(0.0, 0.2, 0.0)));
        w.bodies.push(Body::ball(Vec3::new(0.0, 0.5, 4.0), 0.25));
        run(&mut w, 3.0, |_| {});
        assert!(w.bodies[0].pos.x.abs() < 0.2, "{:?}", w.bodies[0]);
        assert!(w.bodies[1].pos.x > 5.0, "{:?}", w.bodies[1]);
    }
}
