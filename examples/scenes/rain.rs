//! Falling signs, in rows of columns that one can walk through. Now and then they spell a word.
use super::*;
use hotn::font::{glyph, GLYPH_COLS};

/// The layer after those of the city.
const SIGNS: u32 = HALO + 6;
/// Signs in a row of the texture.
const ROW: u32 = 8;
/// Five by seven pixels each: Katakana, digits and a few marks.
const SHAPES: [[u8; 7]; 50] = [
    [0x1F, 0x01, 0x05, 0x06, 0x04, 0x08, 0x10], [0x02, 0x04, 0x0C, 0x14, 0x04, 0x04, 0x04], [0x04, 0x1F, 0x11, 0x01, 0x02, 0x04, 0x08],
    [0x00, 0x1F, 0x04, 0x04, 0x04, 0x1F, 0x00], [0x02, 0x1F, 0x06, 0x0A, 0x12, 0x02, 0x06], [0x08, 0x1F, 0x09, 0x09, 0x09, 0x12, 0x03],
    [0x04, 0x1F, 0x04, 0x1F, 0x04, 0x04, 0x02], [0x0F, 0x09, 0x11, 0x01, 0x02, 0x04, 0x18], [0x08, 0x0F, 0x12, 0x02, 0x02, 0x04, 0x08],
    [0x1F, 0x01, 0x01, 0x01, 0x01, 0x1F, 0x00], [0x0A, 0x1F, 0x0A, 0x0A, 0x02, 0x04, 0x08], [0x18, 0x01, 0x19, 0x01, 0x02, 0x1C, 0x00],
    [0x1F, 0x01, 0x02, 0x02, 0x05, 0x09, 0x10], [0x08, 0x1F, 0x09, 0x0A, 0x08, 0x08, 0x07], [0x11, 0x11, 0x09, 0x01, 0x02, 0x04, 0x08],
    [0x0F, 0x09, 0x15, 0x03, 0x02, 0x04, 0x18], [0x02, 0x1C, 0x04, 0x1F, 0x04, 0x04, 0x08], [0x15, 0x15, 0x15, 0x01, 0x02, 0x04, 0x08],
    [0x0E, 0x00, 0x1F, 0x04, 0x04, 0x04, 0x08], [0x08, 0x08, 0x0C, 0x0A, 0x08, 0x08, 0x08], [0x04, 0x1F, 0x04, 0x04, 0x04, 0x08, 0x10],
    [0x00, 0x0E, 0x00, 0x00, 0x00, 0x1F, 0x00], [0x00, 0x0A, 0x0A, 0x11, 0x11, 0x11, 0x00], [0x10, 0x12, 0x1C, 0x10, 0x10, 0x10, 0x0F],
    [0x1F, 0x01, 0x01, 0x01, 0x02, 0x04, 0x08], [0x04, 0x1F, 0x04, 0x15, 0x15, 0x04, 0x0C], [0x1F, 0x01, 0x01, 0x0A, 0x04, 0x02, 0x00],
    [0x01, 0x01, 0x0A, 0x04, 0x0A, 0x10, 0x00], [0x1E, 0x08, 0x1F, 0x08, 0x08, 0x07, 0x00], [0x1F, 0x01, 0x0F, 0x01, 0x01, 0x1F, 0x00],
    [0x0E, 0x00, 0x1F, 0x01, 0x01, 0x02, 0x0C], [0x12, 0x12, 0x12, 0x12, 0x02, 0x04, 0x08], [0x0A, 0x0A, 0x0A, 0x0A, 0x0B, 0x12, 0x00],
    [0x10, 0x10, 0x10, 0x11, 0x12, 0x14, 0x18], [0x1F, 0x11, 0x11, 0x01, 0x02, 0x04, 0x08], [0x18, 0x01, 0x01, 0x01, 0x02, 0x1C, 0x00],
    [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E], [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E], [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
    [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E], [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02], [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08], [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E], [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F], [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00], [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
    [0x00, 0x04, 0x15, 0x0E, 0x15, 0x04, 0x00], [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
];

pub fn textures() -> Vec<Vec<u8>> {
    let size = TEX_SIZE as u32;
    vec![(0..size * size).flat_map(|i| {
        let (x, y) = (i % size, i / size);
        let shape = SHAPES.get((x / 16 + y / 16 * ROW) as usize);
        let (px, py) = ((x % 16) as i32 - 3, (y % 16) as i32 - 1);
        let on = shape.is_some_and(|s| (0..10).contains(&px) && (0..14).contains(&py) && s[py as usize / 2] >> (4 - px / 2) & 1 == 1);
        [255, 255, 255, if on { 255 } else { 0 }]
    }).collect()]
}

/// What the rain spells, one after the other.
const WORDS: [&str; 5] = ["HOTN", "HACK", "OLD", "THINGS", "NEW"];
/// Seconds for each.
const EACH: f32 = 6.0;

/// One column of rain: how bright each of its signs is at a time. Row 0 is at the top.
struct Drop {
    seed: u32,
    /// Signs per second, signs in the tail, and signs from one head to the next.
    speed: f32,
    tail: f32,
    gap: f32,
}

impl Drop {
    fn new(seed: u32) -> Drop {
        let tail = 9.0 + random(seed + 1) * 20.0;
        Drop { seed, speed: 7.0 + random(seed) * 13.0, tail, gap: tail + 6.0 + random(seed + 2) * 24.0 }
    }

    /// 1 just behind the head, down to 0 at the end of the tail. Above 1 is the head itself.
    fn at(&self, row: f32, time: f32) -> f32 {
        // Heads move by whole signs, as on an old screen.
        let head = (time * self.speed + random(self.seed + 3) * self.gap).floor();
        let behind = (head - row).rem_euclid(self.gap.floor());
        if behind < 1.0 { 2.0 } else { (1.0 - behind / self.tail).max(0.0).powf(1.4) }
    }

    /// Which sign is shown. Most stay as they are, some change all the time.
    fn sign(&self, row: u32, time: f32) -> u32 {
        let n = self.seed + row * 977;
        let speed = if random(n + 5) > 0.8 { 9.0 } else { 0.7 };
        (random(n + ((time + random(n) * 3.0) * speed) as u32 * 31) * SHAPES.len() as f32) as u32
    }
}

pub fn draw(shot: &Shot) -> Scene {
    let mut s = Scene::new(shot, 1.0, night(), v(0.0, 0.006, 0.003), 44.0);
    s.block(v(0.0, -0.1, 0.0), v(140.0, 0.2, 140.0), STONE | MIRROR, v(0.10, 0.20, 0.14));
    let t = s.time;

    // Columns all around. They stand in a box that repeats around the camera, so there is no end to them.
    let area = 52.0;
    const HIGH: f32 = 0.42;
    for i in 0..460u32 {
        let seed = i * 64 + 11;
        let (x, z) = (random(seed + 20) * area, random(seed + 21) * area);
        let away = |p: f32, eye: f32| (p - eye).rem_euclid(area) - area / 2.0;
        let (dx, dz) = (away(x, s.eye.x), away(z, s.eye.z));
        let at = v(s.eye.x + dx, 0.0, s.eye.z + dz);
        let far = dx.hypot(dz);
        // Leaves room around the words and right in front of the camera.
        if far < 1.6 || v(dx, 0.0, dz).dot(shot.ahead) < -1.0 || (at.x.abs() < 8.0 && (-8.0..9.0).contains(&at.z)) {
            continue;
        }
        let drop = Drop::new(seed);
        let fade = (area / 2.0 - far).clamp(0.0, 4.0) / 4.0 * ((far - 1.6) / 2.0).min(1.0);
        column(&mut s, &drop, at, HIGH, 34, |_, light| light * fade);
    }

    // The word hangs in a curtain of finer columns.
    let turn = t / EACH;
    let word = WORDS[turn as usize % WORDS.len()];
    let part = turn.fract();
    let shown = (part / 0.16).min((1.0 - part) / 0.14).clamp(0.0, 1.0);
    const FINE: f32 = 0.18;
    const COLUMNS: u32 = 72;
    const ROWS: u32 = 52;
    // Whole signs for each pixel of a letter, so that all strokes are equally thick.
    let long = word.len() as u32 * 6 - 1;
    let pixel = (COLUMNS / long).clamp(1, 3);
    let (left, top) = ((COLUMNS - long * pixel) / 2, 32 - 7 * pixel / 2);
    let inside = |column: u32, row: u32| {
        let (x, y) = (column.wrapping_sub(left) / pixel, row.wrapping_sub(top) / pixel);
        x < long && y < 7 && letter(word, x, y)
    };
    for i in 0..COLUMNS {
        let drop = Drop::new(i * 64 + 90_011);
        let at = v((i as f32 + 0.5 - COLUMNS as f32 / 2.0) * FINE, 0.15, -3.0);
        // Each column writes its part of the word from the top.
        let from = random(i + 4000) * 0.4;
        column(&mut s, &drop, at, FINE, ROWS, |row, light| {
            let there = ((shown - from) / 0.6 * ROWS as f32 - row as f32 * 0.6).clamp(0.0, 1.0);
            if inside(i, row) { (light * 0.6).max(there * 0.95) + light * 0.3 * there } else { light * (0.42 - 0.30 * shown) }
        });
    }
    for x in [-4.0, 0.0, 4.0] {
        s.frame.globals.add_light(v(x, 2.5, -1.8), 9.0, v(0.04, 0.5, 0.16) * (0.4 + 0.6 * shown));
    }
    let g = &mut s.frame.globals;
    g.set_mirror(Vec3::ZERO, Vec3::Y, 0.8);
    g.set_puddles(1.0, 1.0);
    g.set_bloom(1.1, 0.35);
    // A trace of the old screen.
    g.post[0] = [0.0, 0.22, 0.0, 0.0];
    s
}

/// Whether a pixel of the word is set, looked up in the font.
fn letter(word: &str, x: u32, y: u32) -> bool {
    static FONT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let font = FONT.get_or_init(|| font::textures().swap_remove(1));
    let Some((gx, gy)) = word.chars().nth(x as usize / 6).and_then(glyph) else { return false };
    debug_assert!(gx < GLYPH_COLS * font::GLYPH_W);
    // Capitals begin two rows below the top, where accents go.
    font[((gy + TOP + y as usize) * TEX_SIZE + gx + x as usize % 6) * 4 + 3] > 127
}

/// Empty rows above a letter in the font.
const TOP: usize = 2;

/// Draws the signs of one column that stands on `at`. `light` says how bright each is.
fn column(s: &mut Scene, drop: &Drop, at: Vec3, high: f32, rows: u32, light: impl Fn(u32, f32) -> f32) {
    // They turn to the camera, but stay upright.
    let side = (s.eye - at).with_y(0.0).normalize_or(Vec3::Z);
    let right = Vec3::Y.cross(side) * high * 0.5;
    let up = Vec3::Y * high * 0.5;
    for row in 0..rows {
        let own = drop.at(row as f32, s.time);
        let bright = light(row, own.min(1.0));
        if bright < 0.02 {
            continue;
        }
        let color = if own > 1.0 { v(0.55, 1.3, 0.75) } else { v(0.03, 0.85, 0.22).lerp(v(0.25, 1.15, 0.45), (bright - 0.6).clamp(0.0, 1.0)) };
        let p = at + Vec3::Y * high * ((rows - row) as f32 - 0.5);
        let n = drop.sign(row, s.time);
        let (x, y) = ((n % ROW) as f32 / ROW as f32, (n / ROW) as f32 / ROW as f32);
        let one = 1.0 / ROW as f32;
        // Left and right are swapped, as if one looked at the screen from behind.
        let q = [(p - right - up, [x + one, y + one]), (p + right - up, [x, y + one]), (p + right + up, [x, y]), (p - right + up, [x + one, y])];
        for k in [0, 1, 2, 0, 2, 3] {
            s.frame.add.push(Vertex { pos: q[k].0.into(), uv: q[k].1, tex: SIGNS | GLOWING, color: (color * bright.min(1.2)).extend(1.0).into() });
        }
    }
}
