//! Cleans up triangle soup, and makes do with fewer triangles. For [`Model`](crate::model::Model).
use glam::{DMat3, DVec3, Vec3};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

/// Much faster than the usual one, for keys that nobody chose to cause trouble.
#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(4) {
            let mut word = [0; 4];
            word[..part.len()].copy_from_slice(part);
            self.write_u32(u32::from_le_bytes(word));
        }
    }

    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0.rotate_left(23) ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }

    fn write_i32(&mut self, v: i32) {
        self.write_u32(v as u32);
    }
}

pub type QuickMap<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

/// Triangles that share their corners.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub points: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
}

const NONE: u32 = u32::MAX;

/// Two corners, the lower first, then the face, and whether the face goes from the lower to the higher.
type Side = (u32, u32, u32, bool);

/// The sides of all faces, with those that meet next to each other.
fn sides(faces: &[[u32; 3]]) -> Vec<Side> {
    let mut all: Vec<Side> = Vec::with_capacity(faces.len() * 3);
    for (f, c) in faces.iter().enumerate() {
        for (a, b) in [(c[0], c[1]), (c[1], c[2]), (c[2], c[0])] {
            all.push((a.min(b), a.max(b), f as u32, a < b));
        }
    }
    all.sort_unstable();
    all
}

fn same(a: &Side, b: &Side) -> bool {
    (a.0, a.1) == (b.0, b.1)
}

impl Mesh {
    /// Joins corners less than `near` apart, and leaves out triangles without a surface and doubles.
    pub fn weld(triangles: &[[Vec3; 3]], near: f32) -> Mesh {
        // Cells are much larger than `near`, so there is hardly ever more than one to look into.
        let cell = near.max(f32::MIN_POSITIVE) * 64.0;
        let place = |p: Vec3| (p / cell).floor().as_ivec3().to_array();
        let mut first: QuickMap<[i32; 3], u32> = QuickMap::default();
        // The next point in the same cell.
        let mut next: Vec<u32> = vec![];
        let mut m = Mesh::default();
        let mut find = |p: Vec3| -> u32 {
            let (low, high) = (place(p - near), place(p + near));
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        let mut i = first.get(&[x, y, z]).copied().unwrap_or(NONE);
                        while i != NONE {
                            if m.points[i as usize].distance_squared(p) <= near * near {
                                return i;
                            }
                            i = next[i as usize];
                        }
                    }
                }
            }
            let i = m.points.len() as u32;
            m.points.push(p);
            next.push(first.insert(place(p), i).unwrap_or(NONE));
            i
        };
        for t in triangles {
            let mut c = t.map(&mut find);
            if c[0] != c[1] && c[1] != c[2] && c[2] != c[0] {
                // The lowest first, which makes doubles equal but keeps the side it faces.
                let low = (0..3).min_by_key(|i| c[*i]).unwrap_or(0);
                c.rotate_left(low);
                m.faces.push(c);
            }
        }
        m.faces.sort_unstable();
        m.faces.dedup();
        m
    }

    /// Turns neighbours so that they agree which side is out, as most of them say. Closed shapes face outwards.
    pub fn orient(&mut self) {
        let all = sides(&self.faces);
        // For each face its neighbours, and whether those are the other way round.
        let mut beside = vec![[(NONE, false); 3]; self.faces.len()];
        let mut closed = true;
        for group in all.chunk_by(same) {
            closed &= group.len() == 2;
            if let [a, b] = group {
                for (from, to) in [(a, b), (b, a)] {
                    if let Some(free) = beside[from.2 as usize].iter_mut().find(|n| n.0 == NONE) {
                        *free = (to.2, a.3 == b.3);
                    }
                }
            }
        }
        // 0 is not seen yet, 1 stays, 2 has to turn.
        let mut turn = vec![0u8; self.faces.len()];
        let mut part = vec![];
        for start in 0..self.faces.len() {
            if turn[start] != 0 {
                continue;
            }
            turn[start] = 1;
            part.clear();
            part.push(start as u32);
            let mut seen = 0;
            let mut size = [0.0f64; 3];
            while seen < part.len() {
                let f = part[seen] as usize;
                seen += 1;
                size[turn[f] as usize] += self.normal(f).length();
                for (n, against) in beside[f] {
                    if n != NONE && turn[n as usize] == 0 {
                        turn[n as usize] = if against { 3 - turn[f] } else { turn[f] };
                        part.push(n);
                    }
                }
            }
            if size[2] > size[1] {
                part.iter().for_each(|f| turn[*f as usize] = 3 - turn[*f as usize]);
            }
        }
        for (f, t) in self.faces.iter_mut().zip(turn) {
            if t == 2 {
                f.swap(1, 2);
            }
        }
        let volume: f64 = self.faces.iter().map(|f| {
            let [a, b, c] = f.map(|i| self.points[i as usize].as_dvec3());
            a.dot(b.cross(c))
        }).sum();
        if closed && volume < 0.0 {
            self.faces.iter_mut().for_each(|f| f.swap(1, 2));
        }
    }

    /// As long as twice the area.
    fn normal(&self, face: usize) -> DVec3 {
        let [a, b, c] = self.faces[face].map(|i| self.points[i as usize].as_dvec3());
        (b - a).cross(c - a)
    }

    /// Merges triangles until there are at most `triangles`, or until more would move the surface by about `far`.
    ///
    /// This is edge collapse with the quadric errors of Garland and Heckbert.
    pub fn simplify(&mut self, triangles: usize, far: f64) {
        // How far a triangle may tilt in one go. More only if it does not work out otherwise.
        let mut tilts = [0.5, 0.2, 0.0, -0.5].into_iter();
        let mut tilt = tilts.next();
        while let (Some(most), true) = (tilt, self.faces.len() > triangles) {
            let before = self.faces.len();
            Collapse::new(self, most, far.is_finite()).run(triangles, far);
            // What was in the way at first can be gone now. For small errors, once is enough.
            if far.is_finite() {
                break;
            } else if self.faces.len() > before / 10 * 9 {
                tilt = tilts.next();
            }
        }
    }
}

/// The sum of squared distances to some planes, weighted by their area.
#[derive(Clone, Copy, Default)]
struct Quadric {
    /// xx, xy, xz, yy, yz, zz.
    a: [f64; 6],
    b: DVec3,
    c: f64,
    weight: f64,
}

impl Quadric {
    fn plane(n: DVec3, through: DVec3, weight: f64) -> Quadric {
        let d = -n.dot(through);
        let a = [n.x * n.x, n.x * n.y, n.x * n.z, n.y * n.y, n.y * n.z, n.z * n.z].map(|v| v * weight);
        Quadric { a, b: n * (d * weight), c: d * d * weight, weight }
    }

    fn plus(&self, o: &Quadric) -> Quadric {
        Quadric { a: std::array::from_fn(|i| self.a[i] + o.a[i]), b: self.b + o.b, c: self.c + o.c, weight: self.weight + o.weight }
    }

    fn times(&self, p: DVec3) -> DVec3 {
        let a = &self.a;
        DVec3::new(a[0] * p.x + a[1] * p.y + a[2] * p.z, a[1] * p.x + a[3] * p.y + a[4] * p.z, a[2] * p.x + a[4] * p.y + a[5] * p.z)
    }

    /// The sum of squared distances.
    fn error(&self, p: DVec3) -> f64 {
        (p.dot(self.times(p)) + 2.0 * self.b.dot(p) + self.c).max(0.0)
    }

    /// Where the error is smallest. A slight pull towards `middle` decides where there is no clear answer, and keeps
    /// points from sliding along surfaces that are almost flat.
    fn best(&self, middle: DVec3) -> DVec3 {
        let a = &self.a;
        let pull = (a[0] + a[3] + a[5]) * 5e-4;
        let m = DMat3::from_cols(DVec3::new(a[0] + pull, a[1], a[2]), DVec3::new(a[1], a[3] + pull, a[4]), DVec3::new(a[2], a[4], a[5] + pull));
        m.inverse() * (middle * pull - self.b)
    }
}

/// A side that could go: what it costs, and its ends with how often they had changed by then.
type Offer = (Reverse<u64>, [u32; 2], [u32; 2]);

struct Collapse<'a> {
    mesh: &'a mut Mesh,
    points: Vec<DVec3>,
    quadrics: Vec<Quadric>,
    /// The faces around each point.
    around: Vec<Vec<u32>>,
    gone: Vec<bool>,
    changed: Vec<u32>,
    /// On the edge of an open surface.
    rim: Vec<bool>,
    offers: BinaryHeap<Offer>,
    left: usize,
    /// The least that the old and the new direction of a triangle have in common, as a cosine.
    tilt: f64,
    /// Errors count as an average distance, to stop at a limit. Otherwise large surfaces matter more, so that what
    /// is tiny goes first.
    average: bool,
    /// For looking up neighbours: the last question that each point was part of.
    marks: Vec<u32>,
    asked: u32,
}

impl Collapse<'_> {
    fn new(mesh: &mut Mesh, tilt: f64, average: bool) -> Collapse<'_> {
        let n = mesh.points.len();
        let points: Vec<DVec3> = mesh.points.iter().map(|p| p.as_dvec3()).collect();
        let mut c = Collapse {
            points, quadrics: vec![Quadric::default(); n], around: vec![vec![]; n], gone: vec![false; mesh.faces.len()], changed: vec![0; n],
            rim: vec![false; n], offers: BinaryHeap::new(), left: mesh.faces.len(), tilt, average, marks: vec![0; n], asked: 0, mesh,
        };
        for f in 0..c.mesh.faces.len() {
            let corners = c.mesh.faces[f];
            let normal = c.mesh.normal(f);
            let q = Quadric::plane(normal.normalize_or_zero(), c.points[corners[0] as usize], normal.length());
            for i in corners {
                c.quadrics[i as usize] = c.quadrics[i as usize].plus(&q);
                c.around[i as usize].push(f as u32);
            }
        }
        let all = sides(&c.mesh.faces);
        let mut pairs = Vec::with_capacity(all.len() / 2);
        for group in all.chunk_by(same) {
            let (a, b, face, _) = group[0];
            pairs.push([a, b]);
            if group.len() == 1 {
                // A wall along the rim keeps it in its place.
                let along = c.points[b as usize] - c.points[a as usize];
                let out = along.cross(c.mesh.normal(face as usize)).normalize_or_zero();
                let mut wall = Quadric::plane(out, c.points[a as usize], along.length_squared());
                wall.weight = 0.0;
                for i in [a, b] {
                    c.quadrics[i as usize] = c.quadrics[i as usize].plus(&wall);
                    c.rim[i as usize] = true;
                }
            }
        }
        c.offers = pairs.into_iter().map(|p| c.offer(p)).collect::<Vec<_>>().into();
        c
    }

    /// The best place for a point instead of these two, and what it costs.
    fn place(&self, [a, b]: [u32; 2]) -> (DVec3, f64) {
        let (p, r) = (self.points[a as usize], self.points[b as usize]);
        let q = self.quadrics[a as usize].plus(&self.quadrics[b as usize]);
        let (middle, long) = ((p + r) * 0.5, p.distance_squared(r));
        // Where nothing is lost, short sides go first, which keeps triangles compact.
        let size = if self.average { q.weight.max(1e-300) } else { 1.0 };
        let cost = |at: DVec3| q.error(at) / size + long * 1e-10;
        let best = q.best(middle);
        // The ends come first: if one costs nothing, sharp corners stay exactly where they are.
        [r, middle, best].into_iter().filter(|at| at.distance_squared(middle) <= long).map(|at| (at, cost(at)))
            .fold((p, cost(p)), |least, new| if new.1 < least.1 { new } else { least })
    }

    fn offer(&self, ends: [u32; 2]) -> Offer {
        let [a, b] = ends.map(|i| i as usize);
        // Positive numbers sort like their bits.
        (Reverse(self.place(ends).1.to_bits()), ends, [self.changed[a], self.changed[b]])
    }

    /// Points that share a face with this one, each once.
    fn neighbours(&mut self, of: u32) -> Vec<u32> {
        self.asked += 1;
        let mut found = vec![];
        for f in &self.around[of as usize] {
            for i in self.mesh.faces[*f as usize] {
                if i != of && self.marks[i as usize] != self.asked {
                    self.marks[i as usize] = self.asked;
                    found.push(i);
                }
            }
        }
        found
    }

    /// Whether no rims grow together and no triangle turns over, if both ends move to `at`.
    ///
    /// Tunnels may close. Scans are full of tiny ones, which would otherwise grow into holes.
    fn may(&self, [a, b]: [u32; 2], at: DVec3) -> bool {
        let shared = self.around[a as usize].iter().filter(|f| self.mesh.faces[**f as usize].contains(&b)).count();
        if shared == 0 || shared >= self.left || (self.rim[a as usize] && self.rim[b as usize] && shared != 1) {
            return false;
        }
        for (end, other) in [(a, b), (b, a)] {
            for f in &self.around[end as usize] {
                let corners = self.mesh.faces[*f as usize];
                if corners.contains(&other) {
                    continue;
                }
                let old = corners.map(|i| self.points[i as usize]);
                let new = corners.map(|i| if i == end { at } else { self.points[i as usize] });
                let ((before, slim), (after, slimmer)) = (shape(old), shape(new));
                // Files from CAD programs have triangles that are only a line, and face nowhere.
                let turns = before != DVec3::ZERO && before.dot(after) <= self.tilt;
                if turns || (slimmer < 1e-6 && slimmer < slim) {
                    return false;
                }
            }
        }
        true
    }

    fn run(mut self, triangles: usize, far: f64) {
        let most = far * far;
        while self.left > triangles {
            let Some((cost, ends, changed)) = self.offers.pop() else { break };
            let [a, b] = ends.map(|i| i as usize);
            if [self.changed[a], self.changed[b]] != changed {
                continue;
            }
            if f64::from_bits(cost.0) > most {
                break;
            }
            let (at, _) = self.place(ends);
            if !self.may(ends, at) {
                continue;
            }
            self.points[a] = at;
            self.quadrics[a] = self.quadrics[a].plus(&self.quadrics[b]);
            self.rim[a] |= self.rim[b];
            // Offers for both are out of date.
            self.changed[a] += 1;
            self.changed[b] += 1;
            let mut moved = std::mem::take(&mut self.around[b]);
            for f in &moved {
                let corners = &mut self.mesh.faces[*f as usize];
                if corners.contains(&ends[0]) {
                    self.gone[*f as usize] = true;
                    self.left -= 1;
                    for i in *corners {
                        self.around[i as usize].retain(|g| g != f);
                    }
                } else {
                    corners.iter_mut().filter(|i| **i == ends[1]).for_each(|i| *i = ends[0]);
                }
            }
            moved.retain(|f| !self.gone[*f as usize]);
            self.around[a].append(&mut moved);
            for n in self.neighbours(ends[0]) {
                let offer = self.offer([ends[0], n]);
                self.offers.push(offer);
            }
        }
        // Leave out what is not used any more.
        let mut names = vec![NONE; self.points.len()];
        let (mut points, mut faces) = (vec![], Vec::with_capacity(self.left));
        for (f, gone) in self.mesh.faces.iter().zip(&self.gone) {
            if !gone {
                faces.push(f.map(|i| {
                    let name = &mut names[i as usize];
                    if *name == NONE {
                        *name = points.len() as u32;
                        points.push(self.points[i as usize].as_vec3());
                    }
                    *name
                }));
            }
        }
        *self.mesh = Mesh { points, faces };
    }
}

/// Which way a triangle faces, and how compact it is: 0 is a line, and 0.87 is even on all sides.
fn shape([a, b, c]: [DVec3; 3]) -> (DVec3, f64) {
    let n = (b - a).cross(c - a);
    let long = a.distance_squared(b).max(b.distance_squared(c)).max(c.distance_squared(a));
    (n.normalize_or_zero(), n.length() / long.max(1e-300))
}
