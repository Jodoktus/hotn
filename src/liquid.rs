//! Liquids that pour, splash, fill what they run into and carry what floats: water, slime and lava.
//!
//! ```
//! use hotn::prelude::*;
//! // A basin, as a level that you can also draw.
//! let level = Level::build(Light::day(), |b| {
//!     b.block(vec3(0.0, -0.1, 0.0), vec3(2.0, 0.2, 2.0), WHITE, Vec3::ONE);
//!     for side in [-1.0, 1.0] {
//!         b.block(vec3(side * 0.9, 0.5, 0.0), vec3(0.2, 1.0, 2.0), WHITE, Vec3::ONE);
//!         b.block(vec3(0.0, 0.5, side * 0.9), vec3(2.0, 1.0, 0.2), WHITE, Vec3::ONE);
//!     }
//! });
//! let mut world = World::from_level(&level);
//! let ball = world.add(Body::ball(vec3(0.0, 1.5, 0.0), 0.2));
//! let mut water = Liquid::water(&world, vec3(-1.5, -0.5, -1.5), vec3(1.5, 3.0, 1.5), 0.12);
//! water.fill(vec3(-0.8, 0.0, -0.8), vec3(0.8, 0.6, 0.8));
//! let mut frame = Frame::default();
//! for _ in 0..180 {
//!     world.step(1.0 / 60.0);
//!     water.step(1.0 / 60.0, &mut world.bodies);
//! }
//! water.draw(&mut frame, Light::day());
//! assert!(world.bodies[ball].pos.y > 0.4, "the ball swims");
//! ```
//!
//! A liquid is made of drops. The smaller they are, the finer it looks and the more of them it takes: a cubic metre
//! is about 580 drops of 12 cm. A few thousand at once are fine.
use crate::collide::{Body, Triangle, World};
use crate::font::WHITE;
use crate::gfx::{Frame, Vertex, EMISSIVE, LIQUID, SOFT};
use crate::mesh::Light;
use glam::{IVec3, Mat4, Vec3, Vec4};

/// How far drops feel each other, in drops.
const REACH: f32 = 2.0;
/// How often a step evens out the pressure.
const ROUNDS: usize = 4;
/// Longest step in seconds.
const STEP: f32 = 1.0 / 60.0;
/// How far a drop keeps from walls, in drops.
const SKIN: f32 = 0.5;

/// Water, slime, lava or something of your own, in a part of a [`World`].
pub struct Liquid {
    /// Colour. Above 1 it is brighter than white, for lava.
    pub color: Vec3,
    /// How little one sees through it, from 0 to 1.
    pub cloudy: f32,
    /// How white it gets where it falls or splashes, from 0 to 1.
    pub foam: f32,
    /// How thick it is, from 0 for water to 1 for honey.
    pub thick: f32,
    /// Shines by itself, and ignores lights.
    pub glows: bool,
    /// Kilograms in a cubic metre. What is lighter swims.
    pub weight: f32,
    /// Metres per second, every second.
    pub gravity: f32,
    /// There are never more drops than this. When more come in, the oldest go.
    pub limit: usize,
    size: f32,
    min: Vec3,
    max: Vec3,
    /// Oldest first.
    drops: Vec<Drop>,
    walls: Walls,
    /// How dense drops are that lie side by side.
    rest: f32,
    /// Seconds that no step has covered yet.
    left: f32,
    /// Fractions of drops that are still to come out.
    due: f32,
    /// Counts the drops that come out of an opening.
    out: u16,
    seed: u32,
}

#[derive(Clone, Copy)]
struct Drop {
    pos: Vec3,
    speed: Vec3,
}

impl Liquid {
    /// Clear blue water. It can go anywhere between the corners `min` and `max`, and flows around the level of
    /// `world`. What gets out of there is gone. `drop` is the size of a drop in metres.
    pub fn water(world: &World, min: Vec3, max: Vec3, drop: f32) -> Liquid {
        let size = drop.max(0.01);
        let mut rest = 0.0;
        let n = REACH.ceil() as i32;
        for x in -n..=n {
            for y in -n..=n {
                for z in -n..=n {
                    rest += near(IVec3::new(x, y, z).as_vec3().length() / REACH);
                }
            }
        }
        // At the top and along walls some neighbours are missing, so a little less keeps the volume.
        rest *= 0.88;
        Liquid {
            color: Vec3::new(0.06, 0.38, 0.66), cloudy: 0.68, foam: 0.7, thick: 0.0, glows: false, weight: 1000.0, gravity: 9.81, limit: 4000, size, min, max,
            drops: vec![], walls: Walls::new(world, min, max, size * REACH), rest, left: 0.0, due: 0.0, out: 0, seed: 1,
        }
    }

    /// Thick green slime. The rest is as with [`Liquid::water`].
    pub fn slime(world: &World, min: Vec3, max: Vec3, drop: f32) -> Liquid {
        Liquid { color: Vec3::new(0.22, 0.80, 0.12), cloudy: 0.82, foam: 0.0, thick: 0.55, ..Liquid::water(world, min, max, drop) }
    }

    /// Glowing lava, slow and heavy. The rest is as with [`Liquid::water`]. Put a lamp above it to light what is
    /// around.
    pub fn lava(world: &World, min: Vec3, max: Vec3, drop: f32) -> Liquid {
        Liquid { color: Vec3::new(1.9, 0.42, 0.05), cloudy: 1.0, foam: 0.0, thick: 0.75, glows: true, weight: 2500.0, ..Liquid::water(world, min, max, drop) }
    }

    /// Fills the box between two corners. Walls inside of it are not looked at, so choose a free place.
    pub fn fill(&mut self, min: Vec3, max: Vec3) {
        let n = ((max - min) / self.size + 0.01).floor().as_ivec3();
        for y in 0..n.y {
            for z in 0..n.z {
                for x in 0..n.x {
                    // Not quite in line, or the drops would stand on top of each other.
                    let off = self.any() * 0.1;
                    self.add(min + (IVec3::new(x, y, z).as_vec3() + 0.5 + off) * self.size, Vec3::ZERO);
                }
            }
        }
    }

    /// Lets it run out of a round opening of this radius for some time. Call it in every frame, with the seconds of
    /// the frame. `speed` is where to and how fast, in metres per second.
    pub fn pour(&mut self, from: Vec3, radius: f32, speed: Vec3, seconds: f32) {
        // As much as fits through the opening at that speed.
        self.due += std::f32::consts::PI * radius * radius * speed.length() * seconds.clamp(0.0, 0.25) / self.size.powi(3);
        let (side, up) = speed.normalize_or(Vec3::NEG_Y).any_orthonormal_pair();
        while self.due >= 1.0 {
            self.due -= 1.0;
            // Each one far from those just before it, as seeds sit in a sunflower. By chance alone, a jet would have
            // lumps and holes.
            let r = self.any() * 0.03;
            self.out = self.out.wrapping_add(1);
            let (sin, cos) = (self.out as f32 * 2.399_963).sin_cos();
            let wide = (self.out as f32 * 0.618_034 + r.x).rem_euclid(1.0).sqrt() * (radius - self.size * SKIN).max(0.0);
            // The first ones have been out for a while already.
            let ago = self.due.floor() / (self.due + 1.0) * seconds;
            self.add(from + (side * cos + up * sin) * wide + speed * ago, speed);
        }
    }

    /// Takes all of it away.
    pub fn clear(&mut self) {
        self.drops.clear();
    }

    /// Where the drops are.
    pub fn drops(&self) -> impl ExactSizeIterator<Item = Vec3> + '_ {
        self.drops.iter().map(|d| d.pos)
    }

    /// How high it stands at this place, or `None` if there is nothing. Good for telling whether someone is under
    /// water.
    pub fn height(&self, x: f32, z: f32) -> Option<f32> {
        let near = |d: &&Drop| (d.pos.x - x).hypot(d.pos.z - z) < self.size;
        self.drops.iter().filter(near).map(|d| d.pos.y + self.size * SKIN).max_by(f32::total_cmp)
    }

    /// Pushes everything within `radius` metres away from `at`, for things that fall in or blow up. `speed` is in
    /// metres per second.
    pub fn splash(&mut self, at: Vec3, radius: f32, speed: f32) {
        for d in &mut self.drops {
            let away = d.pos - at;
            let w = 1.0 - away.length() / radius;
            if w > 0.0 {
                d.speed += (away.normalize_or(Vec3::Y) + Vec3::Y).normalize_or(Vec3::Y) * speed * w;
            }
        }
    }

    fn add(&mut self, pos: Vec3, speed: Vec3) {
        self.drops.push(Drop { pos, speed });
    }

    /// Three numbers from -1 to 1. The same ones in every run.
    fn any(&mut self) -> Vec3 {
        let mut next = || {
            self.seed = self.seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
            let s = self.seed;
            ((s >> 16 ^ s).wrapping_mul(277_803_737) >> 8) as f32 / (1 << 23) as f32 - 1.0
        };
        Vec3::new(next(), next(), next())
    }

    /// Moves it on. Pass the seconds since the last frame, and everybody who can swim in it, usually
    /// `&mut world.bodies`. They push it aside, and it carries them.
    pub fn step(&mut self, seconds: f32, bodies: &mut [Body]) {
        if self.drops.len() > self.limit {
            self.drops.drain(..self.drops.len() - self.limit);
        }
        // Small drops need short steps.
        let part = STEP.min(0.28 * (self.size / self.gravity.abs().max(0.1)).sqrt());
        self.left += seconds.clamp(0.0, 0.1);
        while self.left > part * 0.5 {
            self.left -= part;
            self.part(part, bodies);
        }
    }

    fn part(&mut self, seconds: f32, bodies: &mut [Body]) {
        let (size, reach) = (self.size, self.size * REACH);
        let keep = size * SKIN;
        // Nobody gets further than one drop at once, so that nothing jumps past its neighbours.
        let fastest = size * 1.5 / seconds;
        let mut to: Vec<Vec3> = Vec::with_capacity(self.drops.len());
        for d in &mut self.drops {
            d.speed.y -= self.gravity * seconds;
            d.speed = d.speed.clamp_length_max(fastest);
            to.push(self.walls.stop(d.pos, d.pos + d.speed * seconds, keep));
        }
        // Neighbours lie next to each other in memory from here on, which is much faster.
        let (order, pairs) = pairs(&to, reach);
        let from: Vec<Vec3> = order.iter().map(|i| self.drops[*i as usize].pos).collect();
        let mut to: Vec<Vec3> = order.iter().map(|i| to[*i as usize]).collect();
        let n = to.len();
        if n == 0 {
            return;
        }
        let (rest, reached) = (1.0 / self.rest, 1.0 / reach);
        // Only drops that can get to a body need to look at it.
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for b in bodies.iter() {
            let half = Vec3::new(b.radius, b.height.max(b.radius * 2.0) / 2.0, b.radius) + size;
            (low, high) = (low.min(b.pos - half), high.max(b.pos + half));
        }
        // The slope of the density, then the density itself.
        let mut slope = vec![Vec4::ZERO; n];
        let (mut dense, mut sum) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut push = vec![Vec4::ZERO; n];
        let mut stuck = vec![false; n];
        // For each pair, how it pushes the first drop, and how much it counts.
        let mut links = vec![Vec4::ZERO; pairs.len().next_multiple_of(LANES)];
        for _ in 0..ROUNDS {
            // Lengths are in units of `reach` here, so that every size of drops behaves the same.
            slope.fill(Vec4::W);
            sum.fill(0.0);
            push.fill(Vec4::ZERO);
            // What the first drop of a pair gets so far. It stays the same for many pairs in a row, and waiting for
            // the memory each time would take longer than all the rest.
            let (mut own, mut own_slope, mut own_sum) = (0, slope[0], sum[0]);
            for (some, links) in pairs.chunks(LANES).zip(links.chunks_exact_mut(LANES)) {
                // Several at once, which processors are good at. Adding up goes one by one, always in the same order.
                let mut away = [[0.0; LANES]; 3];
                for (k, &(i, j)) in some.iter().enumerate() {
                    let d = (to[i as usize] - to[j as usize]) * reached;
                    (away[0][k], away[1][k], away[2][k]) = (d.x, d.y, d.z);
                }
                let square = pressure(&away, rest, links);
                for ((&(i, j), link), square) in some.iter().zip(links).zip(square) {
                    let (a, b) = (i as usize, j as usize);
                    if a != own {
                        (slope[own], sum[own]) = (own_slope, own_sum);
                        (own, own_slope, own_sum) = (a, slope[a], sum[a]);
                    }
                    own_slope += *link;
                    own_sum += square;
                    // The other way round, but it counts as much.
                    slope[b] += *link * Vec4::new(-1.0, -1.0, -1.0, 1.0);
                    sum[b] += square;
                }
            }
            (slope[own], sum[own]) = (own_slope, own_sum);
            for i in 0..n {
                // Too dense pushes. Too thin pulls a little, which holds drops and jets together.
                let much = slope[i].w * rest - 1.0;
                let much = if much < 0.0 { (much * 0.04).max(-0.012) } else { much };
                dense[i] = -much / (slope[i].truncate().length_squared() + sum[i] + 0.35);
            }
            let (mut own, mut own_push) = (0, push[0]);
            for (&(i, j), link) in pairs.iter().zip(&links) {
                let (a, b) = (i as usize, j as usize);
                let p = *link * (dense[a] + dense[b]);
                if a != own {
                    push[own] = own_push;
                    (own, own_push) = (a, push[a]);
                }
                own_push += p;
                push[b] -= p;
            }
            push[own] = own_push;
            for i in 0..n {
                let mut p = to[i] + (push[i].truncate() * reach).clamp_length_max(size * 0.4);
                if p.cmpge(low).all() && p.cmple(high).all() {
                    for b in bodies.iter() {
                        p = outside(b, p, size * 0.35).unwrap_or(p);
                    }
                }
                // Walls come last, because they never give way.
                to[i] = self.walls.stop(from[i], p, keep);
                stuck[i] = to[i].distance_squared(p) > 1e-12;
            }
        }
        let speed: Vec<Vec3> = to.iter().zip(&from).map(|(to, from)| (*to - *from) / seconds).collect();
        // Neighbours slow each other down, and what is thick also sticks to walls.
        let thick = self.thick.clamp(0.0, 1.0);
        let share = |rate: f32| 1.0 - (-rate * seconds).exp();
        let (inner, outer) = (share(2.5 + thick * thick * 300.0), share(thick * thick * 60.0));
        push.fill(Vec4::ZERO);
        sum.fill(1e-6);
        for (&(i, j), link) in pairs.iter().zip(&links) {
            let (a, b, w) = (i as usize, j as usize, link.truncate().length());
            let p = ((speed[b] - speed[a]) * w).extend(0.0);
            push[a] += p;
            push[b] -= p;
            sum[a] += w;
            sum[b] += w;
        }
        for (i, d) in order.iter().enumerate() {
            let speed = speed[i] + push[i].truncate() / sum[i] * inner;
            self.drops[*d as usize] = Drop { pos: to[i], speed: if stuck[i] { speed * (1.0 - outer) } else { speed } };
        }
        for b in bodies.iter_mut().filter(|b| !b.fixed) {
            self.carry(b, seconds);
        }
        let (min, max) = (self.min, self.max);
        self.drops.retain(|d| d.pos.cmpge(min).all() && d.pos.cmple(max).all());
    }

    /// Lifts and slows down who is in it.
    fn carry(&self, b: &mut Body, seconds: f32) {
        let (mut count, mut flow) = (0.0, Vec3::ZERO);
        let shell = b.radius + self.size;
        for d in &self.drops {
            if (d.pos - closest(b, d.pos)).length_squared() < shell * shell {
                count += 1.0;
                flow += d.speed;
            }
        }
        if count == 0.0 {
            return;
        }
        let volume = |r: f32| std::f32::consts::PI * r * r * ((b.height - 2.0 * b.radius).max(0.0) + r * 4.0 / 3.0);
        // As many drops as there would be all around someone who is right in it.
        let all = (volume(shell) - volume(b.radius)) / self.size.powi(3);
        let deep = (count / all * 1.15).min(1.0);
        let moved = deep * volume(b.radius) * self.weight;
        // Who moves takes some of the liquid along.
        b.speed.y += self.gravity * moved / (b.weight + moved * 0.5) * seconds;
        b.speed += (flow / count - b.speed) * (1.0 - (-deep * (3.0 + self.thick * 12.0) * seconds).exp());
    }

    /// Draws it. Call [`Frame::look`] before, because what is further away has to come first. `light` is for the
    /// side away from all lamps, as in [`Frame::shapes`].
    pub fn draw(&self, frame: &mut Frame, light: Light) {
        let eye = Vec3::from_slice(&frame.globals.cam[..3]);
        let tex = WHITE | LIQUID | SOFT | if self.glows { EMISSIVE } else { 0 };
        let corner = |(pos, n, foam): (Vec3, Vec3, f32)| {
            let shade = if self.glows { Vec3::ONE } else { light.at(n) };
            let foam = foam * self.foam;
            let color = self.color.lerp(Vec3::splat(0.9), foam) * shade;
            Vertex { pos: pos.into(), uv: pack(n), tex, color: color.extend(self.cloudy.max(foam)).into() }
        };
        let (mut order, mut faces) = (vec![], vec![]);
        self.surface(|t| {
            let middle = (t[0].0 + t[1].0 + t[2].0) / 3.0;
            order.push((middle.distance_squared(eye), faces.len()));
            faces.push(t);
        });
        order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        frame.blend.extend(order.iter().flat_map(|f| faces[f.1]).map(corner));
    }

    /// Calls `out` for each triangle of the skin around the drops: places, which way they face, and foam.
    fn surface(&self, mut out: impl FnMut([(Vec3, Vec3, f32); 3])) {
        if self.drops.is_empty() {
            return;
        }
        let cell = self.size * 0.95;
        let wide = self.size * 2.2;
        // Drops keep moving between two steps.
        let at = |d: &Drop| d.pos + d.speed * self.left;
        let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
        for d in &self.drops {
            (min, max) = (min.min(at(d)), max.max(at(d)));
        }
        // On a fixed grid, or the skin would shimmer.
        let low = ((min - wide) / cell).floor().as_ivec3() - 1;
        let n = ((max + wide) / cell).ceil().as_ivec3() + 2 - low;
        let (dx, dy) = (n.x as usize, (n.x * n.y) as usize);
        let index = |p: IVec3| p.x as usize + p.y as usize * dx + p.z as usize * dy;
        // Around each point, the middle of the drops that are near. The skin has the same distance to it everywhere,
        // which makes a flat top out of round drops. The last
        // number of the first is how much they count together, and the second is foam.
        let mut sums = vec![(Vec4::ZERO, 0.0f32); dy * n.z as usize];
        let r = wide / cell;
        let shrink = 1.0 / (r * r);
        for d in &self.drops {
            let p = at(d) / cell - low.as_vec3();
            let fast = ((d.speed.length() - 1.6) / 3.5).clamp(0.0, 1.0);
            // Nothing is below zero here, so cutting off the fraction rounds down.
            let (a, b) = ((p - r).as_ivec3() + 1, (p + r).as_ivec3());
            for z in a.z..=b.z {
                for y in a.y..=b.y {
                    let (up, deep) = (y as f32 - p.y, z as f32 - p.z);
                    let row = index(IVec3::new(a.x, y, z));
                    for (x, s) in (a.x..=b.x).zip(&mut sums[row..]) {
                        let away = Vec3::new(x as f32 - p.x, up, deep);
                        let w = (1.0 - away.length_squared() * shrink).max(0.0);
                        let w = w * w * w;
                        s.0 += away.extend(1.0) * w;
                        s.1 += fast * w;
                    }
                }
            }
        }
        let skin = self.size / cell * 0.75;
        let far: Vec<f32> = sums.iter().map(|(p, _)| if p.w > 1e-6 { (p.truncate() / p.w).length() - skin } else { r - skin }).collect();
        // One corner for each cell that the skin runs through, in the middle of where it cuts the edges.
        const CORNERS: [IVec3; 8] = [
            IVec3::new(0, 0, 0), IVec3::new(1, 0, 0), IVec3::new(0, 1, 0), IVec3::new(1, 1, 0),
            IVec3::new(0, 0, 1), IVec3::new(1, 0, 1), IVec3::new(0, 1, 1), IVec3::new(1, 1, 1),
        ];
        const EDGES: [(usize, usize); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
        let mut points: Vec<(Vec3, Vec3, f32)> = vec![];
        let mut which = vec![u32::MAX; far.len()];
        for z in 0..n.z - 1 {
            for y in 0..n.y - 1 {
                for x in 0..n.x - 1 {
                    let p = IVec3::new(x, y, z);
                    let i = index(p);
                    let v = [far[i], far[i + 1], far[i + dx], far[i + dx + 1], far[i + dy], far[i + dy + 1], far[i + dy + dx], far[i + dy + dx + 1]];
                    let inside = v.iter().filter(|v| **v < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let (mut sum, mut cuts) = (Vec3::ZERO, 0.0);
                    for (a, b) in EDGES {
                        if (v[a] < 0.0) != (v[b] < 0.0) {
                            let t = v[a] / (v[a] - v[b]);
                            sum += CORNERS[a].as_vec3().lerp(CORNERS[b].as_vec3(), t);
                            cuts += 1.0;
                        }
                    }
                    let slope = Vec3::new(
                        v[1] + v[3] + v[5] + v[7] - v[0] - v[2] - v[4] - v[6],
                        v[2] + v[3] + v[6] + v[7] - v[0] - v[1] - v[4] - v[5],
                        v[4] + v[5] + v[6] + v[7] - v[0] - v[1] - v[2] - v[3],
                    );
                    which[i] = points.len() as u32;
                    let foam = sums[i].1 / sums[i].0.w.max(1e-6);
                    points.push((((p + low).as_vec3() + sum / cuts) * cell, slope.normalize_or(Vec3::Y), foam));
                }
            }
        }
        // Two triangles for each edge of the grid that the skin cuts.
        for z in 1..n.z - 1 {
            for y in 1..n.y - 1 {
                for x in 1..n.x - 1 {
                    let i = index(IVec3::new(x, y, z));
                    for (next, u, w) in [(1, dx, dy), (dx, dy, 1), (dy, 1, dx)] {
                        let (a, b) = (far[i] < 0.0, far[i + next] < 0.0);
                        if a == b {
                            continue;
                        }
                        let mut q = [i - u - w, i - w, i, i - u].map(|k| points[which[k] as usize]);
                        if b {
                            q.reverse();
                        }
                        out([q[0], q[1], q[2]]);
                        out([q[0], q[2], q[3]]);
                    }
                }
            }
        }
    }
}

/// How much a neighbour counts, at 0 to 1 times the reach.
fn near(far: f32) -> f32 {
    let w = (1.0 - far).max(0.0);
    w * w * w
}

/// How many pairs `pressure` looks at together.
const LANES: usize = 8;

/// For drops that are `away` from each other, in units of the reach. Fills in how the first of each pair is pushed and,
/// as the last number, how much they count. Both are zero if they are too far apart. Returns the squares of the pushes.
#[inline]
fn pressure(away: &[[f32; LANES]; 3], rest: f32, links: &mut [Vec4]) -> [f32; LANES] {
    // Three directions, then how much it counts.
    let (mut all, mut square) = ([[0.0; LANES]; 4], [0.0; LANES]);
    for k in 0..LANES {
        let (x, y, z) = (away[0][k], away[1][k], away[2][k]);
        let far = x * x + y * y + z * z;
        let touches = far < 1.0;
        let far = far.sqrt();
        let steep = if touches { -3.0 * (1.0 - far) * (1.0 - far) * rest } else { 0.0 };
        // Right on top of each other, one goes up.
        let (apart, by) = (far > 1e-4, if far > 1e-4 { far } else { 1.0 });
        let x = if apart { x / by } else { 0.0 } * steep;
        let y = if apart { y / by } else { 1.0 } * steep;
        let z = if apart { z / by } else { 0.0 } * steep;
        (all[0][k], all[1][k], all[2][k], all[3][k]) = (x, y, z, near(far));
        square[k] = x * x + y * y + z * z;
    }
    for (half, links) in links.chunks_exact_mut(4).enumerate() {
        let row = |i: usize| Vec4::from_slice(&all[i][half * 4..]);
        let turned = Mat4::from_cols(row(0), row(1), row(2), row(3)).transpose();
        links.copy_from_slice(&[turned.x_axis, turned.y_axis, turned.z_axis, turned.w_axis]);
    }
    square
}

/// The point closest to `p` on the line inside a body.
fn closest(b: &Body, p: Vec3) -> Vec3 {
    let half = (b.height / 2.0 - b.radius).max(0.0);
    b.pos + Vec3::Y * (p.y - b.pos.y).clamp(-half, half)
}

/// Where a drop goes that is inside of a body.
fn outside(b: &Body, p: Vec3, keep: f32) -> Option<Vec3> {
    let from = closest(b, p);
    let r = b.radius + keep;
    ((p - from).length_squared() < r * r).then(|| from + (p - from).normalize_or(Vec3::Y) * r)
}

/// A direction in two numbers: a ball, unfolded into a square.
fn pack(n: Vec3) -> [f32; 2] {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs());
    let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    if n.y >= 0.0 { [n.x, n.z] } else { [(1.0 - n.z.abs()) * sign(n.x), (1.0 - n.x.abs()) * sign(n.z)] }
}

/// The points in an order that keeps neighbours together, and all pairs in that order that are close enough.
fn pairs(at: &[Vec3], reach: f32) -> (Vec<u32>, Vec<(u32, u32)>) {
    let Some(low) = at.iter().copied().reduce(Vec3::min) else { return (vec![], vec![]) };
    let high = at.iter().copied().fold(low, Vec3::max);
    let n = ((high - low) / reach).as_ivec3() + 1;
    let cell = |p: Vec3| ((p - low) / reach).as_ivec3().min(n - 1);
    let index = |c: IVec3| (c.x + (c.y + c.z * n.y) * n.x) as usize;
    let cells: Vec<usize> = at.iter().map(|p| index(cell(*p))).collect();
    let mut start = vec![0u32; (n.x * n.y * n.z) as usize + 1];
    cells.iter().for_each(|c| start[c + 1] += 1);
    (1..start.len()).for_each(|i| start[i] += start[i - 1]);
    let (mut fill, mut order) = (start.clone(), vec![0u32; at.len()]);
    for (i, c) in cells.iter().enumerate() {
        order[fill[*c] as usize] = i as u32;
        fill[*c] += 1;
    }
    let at: Vec<Vec3> = order.iter().map(|i| at[*i as usize]).collect();
    let far = reach * reach;
    let (mut out, mut count) = (vec![(0, 0); at.len() * 18], 0);
    for (i, p) in at.iter().enumerate() {
        let c = cell(*p);
        let row = |x: i32, y: i32, z: i32| {
            if y < 0 || y >= n.y || z >= n.z {
                return 0..0;
            }
            // Three cells in a row lie side by side.
            start[index(IVec3::new(x.max(0), y, z))] as usize..start[index(IVec3::new((c.x + 1).min(n.x - 1), y, z)) + 1] as usize
        };
        // Only those that come later, so that each pair is found once.
        let own = i + 1..row(c.x, c.y, c.z).end;
        for near in [own, row(c.x - 1, c.y + 1, c.z), row(c.x - 1, c.y - 1, c.z + 1), row(c.x - 1, c.y, c.z + 1), row(c.x - 1, c.y + 1, c.z + 1)] {
            if out.len() < count + near.len() {
                out.resize((count + near.len()) * 2, (0, 0));
            }
            // Writes down every one and keeps the close ones. About half are, so a branch would mostly guess wrong.
            for (j, other) in near.clone().zip(&at[near]) {
                out[count] = (i as u32, j as u32);
                count += (p.distance_squared(*other) < far) as usize;
            }
        }
    }
    out.truncate(count);
    (order, out)
}

/// The triangles of the level around here, in a fine grid.
struct Walls {
    low: Vec3,
    cell: f32,
    n: IVec3,
    /// Where the list of each cell begins in `list`.
    start: Vec<u32>,
    list: Vec<u32>,
    faces: Vec<(Triangle, Vec3)>,
}

impl Walls {
    fn new(world: &World, min: Vec3, max: Vec3, cell: f32) -> Walls {
        let low = min - cell;
        let n = ((max + cell - low) / cell).ceil().as_ivec3().max(IVec3::ONE);
        let mut faces = vec![];
        let mut cells = vec![];
        for t in &world.level {
            let (a, b) = t.bounds();
            if a.cmpgt(max + cell).any() || b.cmplt(low).any() {
                continue;
            }
            let normal = (t.0[1] - t.0[0]).cross(t.0[2] - t.0[0]).normalize();
            // A little more than it covers, for drops that only come near.
            let (a, b) = (((a - low) / cell - 0.3).floor().as_ivec3().max(IVec3::ZERO), ((b - low) / cell + 0.3).floor().as_ivec3().min(n - 1));
            for z in a.z..=b.z {
                for y in a.y..=b.y {
                    for x in a.x..=b.x {
                        cells.push(((x + (y + z * n.y) * n.x) as u32, faces.len() as u32));
                    }
                }
            }
            faces.push((*t, normal));
        }
        cells.sort_unstable();
        let mut start = vec![0u32; (n.x * n.y * n.z) as usize + 1];
        cells.iter().for_each(|c| start[c.0 as usize + 1] += 1);
        (1..start.len()).for_each(|i| start[i] += start[i - 1]);
        Walls { low, cell, n, start, list: cells.iter().map(|c| c.1).collect(), faces }
    }

    /// Where a drop gets to that wants to go from `from` to `to`, and stays `keep` away from walls.
    fn stop(&self, from: Vec3, to: Vec3, keep: f32) -> Vec3 {
        let mut p = to;
        for _ in 0..4 {
            let (mut hit, mut crossed) = (false, false);
            let cell = |p: Vec3| ((p - self.low) / self.cell).as_ivec3().clamp(IVec3::ZERO, self.n - 1);
            let (a, b) = (cell(from.min(p)), cell(from.max(p)));
            for z in a.z..=b.z {
                for y in a.y..=b.y {
                    let i = ((y + z * self.n.y) * self.n.x) as usize;
                    for &f in &self.list[self.start[i + a.x as usize] as usize..self.start[i + b.x as usize + 1] as usize] {
                        let (t, normal) = &self.faces[f as usize];
                        let (before, now) = (normal.dot(from - t.0[0]), normal.dot(p - t.0[0]));
                        // Only from the front. Everything solid is closed, so nobody comes from behind.
                        if before < 0.0 || now >= keep {
                            continue;
                        }
                        if now < 0.0 {
                            let cut = from.lerp(p, before / (before - now));
                            if t.closest(cut).distance_squared(cut) < 1e-8 {
                                p += *normal * (keep - now);
                                (hit, crossed) = (true, true);
                            }
                        } else {
                            let near = t.closest(p);
                            let away = p - near;
                            let far = away.length();
                            if far < keep * 0.999 {
                                p = near + away.normalize_or(*normal) * keep;
                                hit = true;
                            }
                        }
                    }
                }
            }
            if !hit {
                return p;
            }
            if !crossed && p.distance_squared(to) < 1e-12 {
                return p;
            }
        }
        // Wedged in a corner. Stays, if there is still a wall in between.
        if self.free(from, p) { p } else { from }
    }

    /// Whether no wall is in between.
    fn free(&self, from: Vec3, to: Vec3) -> bool {
        let cell = |p: Vec3| ((p - self.low) / self.cell).as_ivec3().clamp(IVec3::ZERO, self.n - 1);
        let (a, b) = (cell(from.min(to)), cell(from.max(to)));
        (a.z..=b.z).all(|z| (a.y..=b.y).all(|y| {
            let i = ((y + z * self.n.y) * self.n.x) as usize;
            self.list[self.start[i + a.x as usize] as usize..self.start[i + b.x as usize + 1] as usize].iter().all(|f| {
                let (t, normal) = &self.faces[*f as usize];
                let (before, now) = (normal.dot(from - t.0[0]), normal.dot(to - t.0[0]));
                if before < 0.0 || now >= 0.0 {
                    return true;
                }
                let cut = from.lerp(to, before / (before - now));
                t.closest(cut).distance_squared(cut) >= 1e-8
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Level;

    /// A basin with these inner sizes. Its walls are only 2 cm thick.
    fn basin(wide: f32, high: f32) -> World {
        let level = Level::build(Light::day(), |b| {
            b.block(Vec3::new(0.0, -0.01, 0.0), Vec3::new(wide + 0.04, 0.02, wide + 0.04), WHITE, Vec3::ONE);
            for s in [-1.0, 1.0] {
                let at = s * (wide / 2.0 + 0.01);
                b.block(Vec3::new(at, high / 2.0, 0.0), Vec3::new(0.02, high, wide + 0.04), WHITE, Vec3::ONE);
                b.block(Vec3::new(0.0, high / 2.0, at), Vec3::new(wide, high, 0.02), WHITE, Vec3::ONE);
            }
        });
        World::from_level(&level)
    }

    fn run(l: &mut Liquid, w: &mut World, seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            w.step(1.0 / 60.0);
            l.step(1.0 / 60.0, &mut w.bodies);
        }
    }

    fn speed(l: &Liquid) -> f32 {
        l.drops.iter().map(|d| d.speed.length()).sum::<f32>() / l.drops.len() as f32
    }

    #[test]
    fn it_fills_a_basin_and_comes_to_rest() {
        for drop in [0.08, 0.12] {
            let mut w = basin(1.6, 1.5);
            let mut l = Liquid::water(&w, Vec3::splat(-3.0), Vec3::splat(3.0), drop);
            // Stands in one half at first.
            l.fill(Vec3::new(-0.8, 0.0, -0.8), Vec3::new(0.0, 0.96, 0.8));
            let n = l.drops.len();
            let full = n as f32 * drop.powi(3) / 2.56;
            run(&mut l, &mut w, 10.0);
            assert_eq!(l.drops.len(), n, "some got out");
            let level: Vec<f32> = [(-0.5, -0.5), (0.5, 0.5), (0.0, 0.0), (0.5, -0.5)].iter().map(|(x, z)| l.height(*x, *z).unwrap()).collect();
            for y in &level {
                assert!((y - full).abs() < 0.05, "{drop}: stands at {level:?} and not at {full}");
            }
            assert!(speed(&l) < 0.12, "{drop}: still moves at {}", speed(&l));
        }
    }

    #[test]
    fn nothing_gets_through_thin_walls() {
        let mut w = basin(1.2, 2.5);
        // With a lid.
        let lid = Level::build(Light::day(), |b| b.block(Vec3::new(0.0, 2.51, 0.0), Vec3::new(1.4, 0.02, 1.4), WHITE, Vec3::ONE));
        w.level.extend(World::from_level(&lid).level);
        let mut l = Liquid::water(&w, Vec3::new(-3.0, -1.0, -3.0), Vec3::new(3.0, 9.0, 3.0), 0.1);
        for i in 0..240 {
            l.pour(Vec3::new(0.0, 2.2, 0.0), 0.15, Vec3::new((i as f32 * 0.1).sin() * 9.0, -6.0, 3.0), 1.0 / 60.0);
            if i % 40 == 0 {
                l.splash(Vec3::ZERO, 1.5, 4.0);
            }
            run(&mut l, &mut w, 1.0 / 59.0);
            for p in l.drops() {
                assert!(p.y > 0.0 && p.y < 2.5 && p.x.abs() < 0.6 && p.z.abs() < 0.6, "outside at {p}");
            }
        }
        assert!(l.drops.len() > 500);
    }

    #[test]
    fn light_balls_swim_and_heavy_ones_sink() {
        let mut w = basin(1.6, 1.5);
        w.add(Body::ball(Vec3::new(-0.35, 1.2, 0.0), 0.2));
        w.add(Body { weight: 200.0, ..Body::ball(Vec3::new(0.35, 1.2, 0.0), 0.2) });
        let mut l = Liquid::water(&w, Vec3::splat(-3.0), Vec3::splat(3.0), 0.1);
        l.fill(Vec3::new(-0.8, 0.0, -0.8), Vec3::new(0.8, 0.8, 0.8));
        run(&mut l, &mut w, 6.0);
        let top = l.height(0.0, 0.6).unwrap();
        let [light, heavy] = [w.bodies[0].pos.y, w.bodies[1].pos.y];
        assert!((light - top).abs() < 0.22, "swims at {light}, the water ends at {top}");
        assert!(heavy < 0.25, "sinks to {heavy}");
    }

    #[test]
    fn slime_is_slower_than_water() {
        let w = basin(6.0, 1.0);
        let far = |mut l: Liquid| {
            l.fill(Vec3::new(-0.4, 0.0, -0.4), Vec3::new(0.4, 0.8, 0.4));
            run(&mut l, &mut World::default(), 0.8);
            l.drops().map(|p| p.x.hypot(p.z)).sum::<f32>() / l.drops.len() as f32
        };
        let (a, b) = (Vec3::splat(-4.0), Vec3::splat(4.0));
        let (water, slime) = (far(Liquid::water(&w, a, b, 0.1)), far(Liquid::slime(&w, a, b, 0.1)));
        assert!(water > slime * 1.3, "water {water}, slime {slime}");
    }

    #[test]
    fn the_skin_is_closed_and_faces_out() {
        let mut l = Liquid::water(&World::default(), Vec3::splat(-3.0), Vec3::splat(3.0), 0.1);
        l.fill(Vec3::splat(-0.5), Vec3::splat(0.5));
        let mut volume = 0.0;
        l.surface(|[a, b, c]| {
            volume += a.0.dot(b.0.cross(c.0)) / 6.0;
            assert!(a.1.dot(a.0) > 0.0, "{a:?}");
        });
        // A closed skin has the volume of what is in it, whatever its shape.
        assert!((volume - 1.0).abs() < 0.15, "{volume}");
    }

    #[test]
    fn the_oldest_go_when_there_are_too_many() {
        let mut l = Liquid::lava(&World::default(), Vec3::splat(-9.0), Vec3::splat(9.0), 0.1);
        l.limit = 200;
        for _ in 0..240 {
            l.pour(Vec3::Y * 5.0, 0.2, Vec3::NEG_Y * 2.0, 1.0 / 60.0);
            l.step(1.0 / 60.0, &mut []);
        }
        assert!((190..=220).contains(&l.drops.len()), "{}", l.drops.len());
    }

    #[test]
    fn nothing_and_a_single_drop_work_too() {
        let mut l = Liquid::slime(&World::default(), Vec3::splat(-1.0), Vec3::splat(1.0), 0.1);
        let mut frame = Frame::default();
        l.step(0.1, &mut []);
        l.draw(&mut frame, Light::day());
        assert!(frame.blend.is_empty() && l.height(0.0, 0.0).is_none());
        l.fill(Vec3::ZERO, Vec3::splat(0.1));
        l.draw(&mut frame, Light::day());
        assert!(!frame.blend.is_empty());
        l.step(2.0, &mut []);
    }
}
