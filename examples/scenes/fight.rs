//! A duel at sunset, on the beat of a song with 128 beats a minute.
//!
//! Each fighter has a list of poses, and is always on the way from one to the next. A pose says where hands and
//! feet are, and elbows and knees bend to fit.
use super::walk::{dye, joint, limb, loft, ANKLE, HEADS, SHIN, THIGH};
use super::*;
use hotn::mesh::Ui;
use std::sync::OnceLock;

const BLOSSOM: u32 = HALO + 17;

pub fn textures() -> Vec<Vec<u8>> {
    let grain = |x: usize, y: usize, size: usize| random((x / size + y / size * 131) as u32);
    vec![(0..TEX_SIZE * TEX_SIZE).flat_map(|i| {
        let (x, y) = (i % TEX_SIZE, i / TEX_SIZE);
        // Clumps of petals, with gaps between them.
        let c = Vec3::splat(0.72 + 0.14 * grain(x, y, 16) + 0.14 * grain(x + 3, y + 5, 8)) * 255.0;
        [c.x as u8, c.y as u8, c.z as u8, 255]
    }).collect()]
}

/// Seconds.
pub const BEAT: f32 = 60.0 / 128.0;
/// Beats until it starts over.
pub const LOOP: f32 = 64.0;

/// How someone stands. All in metres and radians, as seen by the fighter: x to the right, y up, z ahead.
#[derive(Clone, Copy, Debug)]
struct Pose {
    /// Along the stage.
    x: f32,
    /// Above the ground, with everything.
    air: f32,
    /// The whole body around itself, and over backwards.
    turn: f32,
    tip: f32,
    hip: Vec3,
    /// The chest: forward, and to the left.
    lean: f32,
    twist: f32,
    /// The head, down.
    nod: f32,
    /// Left and right.
    hands: [Vec3; 2],
    feet: [Vec3; 2],
    toes: [f32; 2],
}

const GUARD: Pose = Pose {
    x: 0.0, air: 0.0, turn: 0.0, tip: 0.0, hip: v(0.0, 0.80, 0.0), lean: 0.14, twist: -0.40, nod: 0.12,
    hands: [v(-0.10, 1.30, 0.42), v(0.13, 1.24, 0.24)], feet: [v(-0.12, ANKLE, 0.27), v(0.15, ANKLE, -0.27)], toes: [0.0, -0.15],
};
const STAND: Pose = Pose {
    hip: v(0.0, 0.92, 0.0), lean: 0.0, twist: 0.0, nod: 0.0, hands: [v(-0.27, 0.86, 0.06), v(0.27, 0.86, 0.06)],
    feet: [v(-0.11, ANKLE, 0.0), v(0.11, ANKLE, 0.0)], toes: [0.0; 2], ..GUARD
};
const BOW: Pose = Pose { hip: v(0.0, 0.90, -0.10), lean: 0.75, nod: 0.3, hands: [v(-0.20, 0.72, 0.22), v(0.20, 0.72, 0.22)], ..STAND };
const JAB: Pose = Pose { hip: v(0.0, 0.79, 0.10), lean: 0.20, twist: -0.65, hands: [v(-0.02, 1.40, 0.92), v(0.13, 1.26, 0.26)], ..GUARD };
const CROSS: Pose = Pose { hip: v(0.0, 0.78, 0.12), lean: 0.22, twist: 0.70, hands: [v(-0.14, 1.26, 0.24), v(0.02, 1.41, 0.98)], toes: [0.0, -0.7], ..GUARD };
const HOOK: Pose = Pose { hip: v(0.0, 0.70, 0.14), lean: 0.30, twist: 0.55, hands: [v(-0.14, 1.20, 0.28), v(0.02, 1.08, 0.80)], toes: [0.0, -0.7], ..GUARD };
const UPPERCUT: Pose = Pose { hip: v(0.0, 0.86, 0.14), lean: 0.02, twist: 0.65, hands: [v(-0.15, 1.18, 0.22), v(0.04, 1.56, 0.66)], toes: [0.0, -0.9], ..GUARD };
const BLOCK: Pose = Pose { hip: v(0.0, 0.76, -0.06), lean: 0.06, twist: -0.1, nod: 0.3, hands: [v(-0.09, 1.50, 0.36), v(0.10, 1.46, 0.34)], ..GUARD };
const DUCK: Pose = Pose { hip: v(0.0, 0.50, -0.02), lean: 0.55, nod: -0.2, hands: [v(-0.12, 0.98, 0.50), v(0.14, 0.94, 0.38)], toes: [0.0, -0.7], ..GUARD };
/// The knee comes up before a kick.
const CHAMBER: Pose = Pose {
    hip: v(-0.06, 0.84, 0.06), lean: -0.08, twist: 0.15, hands: [v(-0.16, 1.24, 0.34), v(0.20, 1.10, 0.10)],
    feet: [v(-0.08, ANKLE, 0.0), v(0.14, 0.62, 0.22)], toes: [0.0, -0.8], ..GUARD
};
const KICK: Pose = Pose { hip: v(-0.06, 0.86, 0.12), lean: -0.30, twist: 0.45, feet: [v(-0.08, ANKLE, 0.0), v(0.04, 1.06, 0.92)], toes: [0.0, 0.7], ..CHAMBER };
const HIGH: Pose = Pose { hip: v(-0.06, 0.88, 0.10), lean: -0.62, twist: 0.55, feet: [v(-0.08, ANKLE, 0.0), v(0.03, 1.48, 0.70)], toes: [0.0, 0.9], ..CHAMBER };
const SWEEP: Pose = Pose { hip: v(-0.05, 0.40, -0.05), lean: 0.25, twist: 0.5, hands: [v(-0.38, 0.45, 0.20), v(0.30, 0.95, 0.05)], feet: [v(-0.14, ANKLE, -0.05), v(0.10, 0.10, 0.78)], toes: [-0.5, 0.5], ..GUARD };
const HURT: Pose = Pose { hip: v(0.0, 0.78, -0.12), lean: -0.42, twist: 0.35, nod: -0.5, hands: [v(-0.38, 1.18, 0.22), v(0.36, 1.06, 0.12)], toes: [0.35, 0.0], ..GUARD };
const GUT: Pose = Pose { hip: v(0.0, 0.72, -0.20), lean: 0.62, twist: 0.1, nod: 0.35, hands: [v(-0.10, 0.92, 0.28), v(0.12, 0.90, 0.24)], ..GUARD };
const TUCK: Pose = Pose { hip: v(0.0, 0.86, 0.0), lean: 0.45, twist: 0.0, nod: 0.3, hands: [v(-0.24, 0.92, 0.34), v(0.24, 0.92, 0.34)], feet: [v(-0.12, 0.50, 0.16), v(0.12, 0.50, 0.16)], toes: [-0.6; 2], ..GUARD };
const FLYING: Pose = Pose {
    hip: v(0.0, 0.90, 0.0), lean: -0.12, twist: 0.4, nod: 0.05, hands: [v(-0.20, 1.26, 0.30), v(0.34, 1.02, -0.22)],
    feet: [v(-0.10, 0.62, -0.10), v(0.05, 0.86, 0.84)], toes: [-0.9, 0.7], ..GUARD
};
const FLUNG: Pose = Pose { hip: v(0.0, 0.80, -0.1), tip: 0.7, lean: 0.35, twist: 0.0, nod: 0.4, hands: [v(-0.30, 1.22, 0.62), v(0.30, 1.16, 0.60)], feet: [v(-0.14, 0.16, 0.42), v(0.14, 0.12, 0.30)], toes: [0.2; 2], ..GUARD };
const LYING: Pose = Pose { hip: v(0.0, 0.15, 0.0), tip: FRAC_PI_2, lean: 0.0, twist: 0.0, nod: 0.0, hands: [v(-0.52, 0.42, 0.0), v(0.50, 0.50, 0.02)], feet: [v(-0.16, -0.62, 0.03), v(0.12, -0.42, 0.32)], toes: [0.0; 2], ..GUARD };
const SITTING: Pose = Pose { hip: v(0.0, 0.15, 0.0), lean: 0.15, twist: 0.0, nod: -0.15, hands: [v(-0.30, 0.10, -0.20), v(0.12, 0.90, 0.42)], feet: [v(-0.16, ANKLE, 0.52), v(0.14, ANKLE, 0.44)], toes: [0.0; 2], ..GUARD };
const CHEER: Pose = Pose { hands: [v(-0.24, 0.98, 0.10), v(0.20, 1.98, 0.08)], nod: -0.25, ..STAND };
const HELP: Pose = Pose { hip: v(0.0, 0.78, 0.0), lean: 0.55, nod: 0.2, hands: [v(-0.24, 0.80, 0.16), v(0.10, 0.92, 0.60)], ..GUARD };

fn mix(a: &Pose, b: &Pose, w: f32) -> Pose {
    let f = |a: f32, b: f32| a + (b - a) * w;
    let two = |a: [Vec3; 2], b: [Vec3; 2]| [a[0].lerp(b[0], w), a[1].lerp(b[1], w)];
    Pose {
        x: f(a.x, b.x), air: f(a.air, b.air), turn: f(a.turn, b.turn), tip: f(a.tip, b.tip), hip: a.hip.lerp(b.hip, w), lean: f(a.lean, b.lean),
        twist: f(a.twist, b.twist), nod: f(a.nod, b.nod), hands: two(a.hands, b.hands), feet: two(a.feet, b.feet),
        toes: [f(a.toes[0], b.toes[0]), f(a.toes[1], b.toes[1])],
    }
}

struct Key {
    beat: f32,
    pose: Pose,
    /// Gets there with full speed instead of slowing down.
    sharp: bool,
}

/// What one fighter does.
struct Part {
    keys: Vec<Key>,
    x: f32,
    /// Full turns so far.
    turn: f32,
    tip: f32,
}

impl Part {
    fn key(&mut self, beat: f32, pose: Pose, sharp: bool) {
        debug_assert!(self.keys.last().is_none_or(|k| k.beat < beat), "beat {beat} is out of order");
        self.keys.push(Key { beat, pose: Pose { x: self.x, turn: self.turn + pose.turn, tip: self.tip + pose.tip, ..pose }, sharp });
    }

    /// Stays as it is until `beat`.
    fn wait(&mut self, beat: f32) {
        let last = self.keys.last().unwrap();
        if beat > last.beat + 0.02 {
            let pose = last.pose;
            self.keys.push(Key { beat, pose, sharp: false });
        }
    }

    /// Is in this pose at `beat`, `x` metres along the stage, and takes `long` beats to get there.
    fn go(&mut self, beat: f32, long: f32, x: f32, pose: Pose) {
        self.wait(beat - long);
        self.x = x;
        self.key(beat, pose, false);
    }

    /// Hits something exactly at `beat`, and stays there for a moment.
    fn strike(&mut self, beat: f32, x: f32, wind: Pose, pose: Pose) {
        self.wait(beat - 0.62);
        self.key(beat - 0.26, wind, false);
        self.x = x;
        self.key(beat, pose, true);
        self.key(beat + 0.16, pose, false);
    }

    /// Gets hit at `beat`, and is pushed to `x`.
    fn hurt(&mut self, beat: f32, x: f32, pose: Pose) {
        self.wait(beat);
        self.key(beat + 0.14, pose, true);
        self.x = x;
        self.key(beat + 0.55, pose, false);
    }

    /// Walks to `x`, one step for each half beat.
    fn walk(&mut self, from: f32, to: f32, x: f32, pose: Pose) {
        self.wait(from);
        let count = ((to - from) * 2.0).round().max(1.0) as usize;
        let long = (x - self.x) / count as f32;
        // Seen by the fighter, who may look the other way.
        let ahead = long.abs() * if (long > 0.0) == (self.keys[0].pose.x < 0.0) { 1.0 } else { -1.0 };
        for i in 1..=count {
            self.x += long;
            let side = if i % 2 == 0 { 0.5 } else { -0.5 };
            let feet = [pose.feet[0].with_z(ahead * side), pose.feet[1].with_z(-ahead * side)];
            let swing = side * 0.3;
            let hands = [pose.hands[0] - Vec3::Z * swing, pose.hands[1] + Vec3::Z * swing];
            self.key(from + i as f32 * 0.5, Pose { feet, hands, ..pose }, false);
        }
    }

    fn at(&self, beat: f32) -> Pose {
        let i = self.keys.partition_point(|k| k.beat <= beat).clamp(1, self.keys.len() - 1);
        let (a, b) = (&self.keys[i - 1], &self.keys[i]);
        let w = ((beat - a.beat) / (b.beat - a.beat)).clamp(0.0, 1.0);
        let ease = if b.sharp { w * w } else { w * w * (3.0 - 2.0 * w) };
        let mut p = mix(&a.pose, &b.pose, ease);
        // A foot that goes somewhere lifts off.
        for i in 0..2 {
            let way = ((b.pose.x - a.pose.x) + (b.pose.feet[i].z - a.pose.feet[i].z) * self.facing()).abs();
            if a.pose.feet[i].y < 0.12 && b.pose.feet[i].y < 0.12 && a.pose.feet[i].y > 0.0 {
                p.feet[i].y += (way * 0.25).min(0.09) * (ease * PI).sin();
            }
        }
        // Nobody stands quite still.
        p.hip.y += 0.010 * (beat * TAU / 2.0).sin();
        for (i, h) in p.hands.iter_mut().enumerate() {
            h.y += 0.012 * (beat * TAU / 2.0 - 0.6 - i as f32 * 0.5).sin();
        }
        p
    }

    /// 1 for whoever starts on the left.
    fn facing(&self) -> f32 {
        -self.keys[0].pose.x.signum()
    }
}

/// Who hits (0 or 1), with what (0 and 1 for the hands, 2 and 3 for the feet), and how much it hurts. Nothing if
/// it is blocked.
pub struct Hit {
    pub beat: f32,
    pub who: usize,
    pub with: usize,
    pub harm: f32,
}

const fn hit(beat: f32, who: usize, with: usize, harm: f32) -> Hit {
    Hit { beat, who, with, harm }
}

pub const HITS: [Hit; 21] = [
    hit(8.0, 0, 0, 0.0), hit(9.0, 0, 1, 0.0), hit(10.0, 0, 3, 0.10), hit(13.0, 0, 1, 0.12), hit(18.0, 1, 0, 0.0), hit(18.5, 1, 1, 0.0),
    hit(19.5, 1, 3, 0.16), hit(24.0, 1, 1, 0.18), hit(30.0, 0, 1, 0.0), hit(31.0, 0, 0, 0.0), hit(31.5, 1, 0, 0.0), hit(32.0, 0, 1, 0.0),
    hit(32.5, 1, 1, 0.0), hit(33.0, 0, 3, 0.0), hit(34.0, 1, 1, 0.14), hit(35.0, 0, 1, 0.09), hit(35.5, 0, 0, 0.06), hit(36.0, 0, 1, 0.09),
    hit(37.0, 0, 3, 0.20), hit(44.0, 0, 3, 0.34), hit(46.0, 1, 2, 0.0),
];
/// The last kick.
const KO: f32 = 44.0;
/// When someone lands in the boxes.
const CRASH: f32 = 46.0;

fn parts() -> &'static [Part; 2] {
    static PARTS: OnceLock<[Part; 2]> = OnceLock::new();
    PARTS.get_or_init(|| {
        let new = |x: f32| Part { keys: vec![Key { beat: 0.0, pose: Pose { x, ..STAND }, sharp: false }], x, turn: 0.0, tip: 0.0 };
        let (mut a, mut b) = (new(-1.9), new(1.9));
        for p in [&mut a, &mut b] {
            let x = p.x;
            p.go(1.6, 0.9, x, BOW);
            p.go(3.0, 0.9, x, STAND);
            p.go(4.0, 0.5, x, GUARD);
            p.walk(5.0, 7.0, x.signum() * 0.72, GUARD);
        }
        // Two punches that are blocked, and a kick that is not.
        a.strike(8.0, -0.60, GUARD, JAB);
        a.strike(9.0, -0.60, GUARD, CROSS);
        a.strike(10.0, -0.52, CHAMBER, KICK);
        b.go(7.9, 0.3, 0.66, BLOCK);
        b.go(8.9, 0.2, 0.62, BLOCK);
        b.go(9.6, 0.3, 0.62, GUARD);
        b.hurt(10.0, 0.80, GUT);
        a.go(10.9, 0.5, -0.50, GUARD);
        // Under a punch, and up again.
        b.go(11.2, 0.4, 0.80, GUARD);
        b.strike(12.0, 0.58, GUARD, CROSS);
        a.go(12.0, 0.4, -0.46, DUCK);
        a.strike(13.0, -0.40, DUCK, UPPERCUT);
        b.go(12.7, 0.4, 0.58, GUARD);
        b.hurt(13.0, 1.05, HURT);
        a.go(14.0, 0.6, -0.52, GUARD);
        b.go(14.4, 0.6, 0.95, GUARD);
        // Once around for a kick over the head.
        b.go(15.5, 0.6, 0.72, Pose { turn: PI, ..CHAMBER });
        b.x = 0.60;
        b.key(16.0, Pose { turn: TAU, ..HIGH }, true);
        b.turn += TAU;
        b.go(16.9, 0.7, 0.72, GUARD);
        a.go(15.9, 0.35, -0.52, DUCK);
        a.go(17.0, 0.6, -0.52, GUARD);
        b.strike(18.0, 0.62, GUARD, JAB);
        b.wait(18.2);
        b.key(18.5, CROSS, true);
        b.go(18.9, 0.3, 0.62, GUARD);
        b.strike(19.5, 0.56, CHAMBER, KICK);
        a.go(17.85, 0.3, -0.60, BLOCK);
        a.go(19.1, 0.4, -0.60, GUARD);
        a.hurt(19.5, -1.00, GUT);
        a.go(21.0, 0.7, -0.80, GUARD);
        b.go(20.4, 0.6, 0.45, GUARD);
        // A sweep, a jump over it, and a punch from above.
        a.x = -0.42;
        a.go(21.7, 0.5, -0.42, Pose { feet: [SWEEP.feet[0], v(0.2, ANKLE, -0.35)], ..SWEEP });
        a.key(22.2, SWEEP, true);
        a.go(23.0, 0.6, -0.42, DUCK);
        b.go(22.2, 0.55, 0.50, Pose { air: 0.50, ..TUCK });
        b.go(23.0, 0.6, 0.52, Pose { hip: v(0.0, 0.62, 0.0), ..GUARD });
        a.go(23.6, 0.5, -0.45, GUARD);
        b.strike(24.0, 0.58, GUARD, CROSS);
        a.hurt(24.0, -0.95, HURT);
        // Backwards through the air, to get away.
        a.go(25.2, 0.4, -0.95, Pose { hands: [v(-0.25, 0.9, -0.2), v(0.25, 0.9, -0.2)], ..DUCK });
        a.x = -1.5;
        a.key(25.8, Pose { air: 0.55, tip: PI, ..TUCK }, false);
        a.x = -2.05;
        a.key(26.4, Pose { tip: TAU, ..DUCK }, false);
        a.tip += TAU;
        a.go(27.2, 0.6, -2.05, GUARD);
        b.go(25.4, 0.8, 0.70, GUARD);
        b.walk(26.0, 27.5, 1.90, GUARD);
        // Both run, and their fists meet.
        a.walk(28.0, 29.5, -0.74, GUARD);
        b.walk(28.0, 29.5, 0.74, GUARD);
        a.key(29.72, Pose { twist: -0.9, hands: [v(-0.1, 1.3, 0.4), v(0.25, 1.25, -0.15)], ..GUARD }, false);
        b.key(29.72, Pose { twist: -0.9, hands: [v(-0.1, 1.3, 0.4), v(0.25, 1.25, -0.15)], ..GUARD }, false);
        (a.x, b.x) = (-0.94, 0.94);
        for p in [&mut a, &mut b] {
            p.key(30.0, CROSS, true);
            p.key(30.3, CROSS, false);
        }
        // Blow for blow.
        (a.x, b.x) = (-0.62, 0.62);
        a.key(30.74, GUARD, false);
        b.key(30.85, BLOCK, false);
        a.key(31.0, JAB, true);
        a.key(31.35, BLOCK, false);
        b.key(31.25, GUARD, false);
        b.key(31.5, JAB, true);
        a.key(31.74, GUARD, false);
        b.key(31.85, BLOCK, false);
        a.key(32.0, CROSS, true);
        a.key(32.35, BLOCK, false);
        b.key(32.25, GUARD, false);
        b.key(32.5, CROSS, true);
        a.key(32.74, CHAMBER, false);
        b.key(32.85, BLOCK, false);
        a.key(33.0, Pose { feet: [KICK.feet[0], v(0.03, 1.32, 0.80)], ..KICK }, true);
        a.key(33.5, GUARD, false);
        b.strike(34.0, 0.47, GUARD, HOOK);
        a.hurt(34.0, -0.66, GUT);
        // The answer: three punches and a kick once around.
        a.key(34.74, GUARD, false);
        a.x = -0.50;
        a.key(35.0, HOOK, true);
        a.key(35.25, GUARD, false);
        a.key(35.5, JAB, true);
        // After the other one, who staggers.
        a.x = -0.34;
        a.key(35.74, GUARD, false);
        a.x = -0.17;
        a.key(36.0, CROSS, true);
        b.go(34.8, 0.4, 0.58, GUARD);
        b.wait(35.0);
        b.key(35.14, GUT, true);
        b.wait(35.5);
        b.key(35.64, HURT, true);
        b.wait(36.0);
        b.key(36.14, Pose { twist: -0.5, ..HURT }, true);
        a.x = -0.09;
        a.key(36.55, Pose { turn: PI, ..CHAMBER }, false);
        a.key(37.0, Pose { turn: TAU, feet: [HIGH.feet[0], v(0.03, 1.38, 0.78)], ..HIGH }, true);
        a.turn += TAU;
        b.hurt(37.0, 1.70, HURT);
        // One can hardly stand. The other steps back, and jumps.
        b.go(38.6, 0.8, 1.75, Pose { lean: 0.35, twist: 0.3, hands: [v(-0.28, 0.82, 0.18), v(0.25, 0.80, 0.12)], ..GUARD });
        b.go(40.2, 1.2, 1.80, Pose { lean: -0.05, twist: -0.3, nod: 0.4, hands: [v(-0.24, 0.90, 0.22), v(0.28, 0.78, 0.10)], ..GUARD });
        b.go(42.5, 1.8, 1.80, Pose { lean: 0.10, twist: 0.1, nod: 0.2, hands: [v(-0.24, 0.96, 0.26), v(0.24, 0.92, 0.18)], ..GUARD });
        a.go(37.8, 0.6, -0.50, GUARD);
        a.walk(38.0, 39.5, -1.90, GUARD);
        a.walk(40.0, 41.0, -0.90, GUARD);
        a.go(41.4, 0.4, -0.75, Pose { hands: [v(-0.25, 0.85, -0.2), v(0.25, 0.85, -0.2)], ..DUCK });
        a.x = 0.0;
        a.key(42.6, Pose { air: 0.62, ..TUCK }, false);
        a.x = 0.76;
        a.key(KO, Pose { air: 0.36, ..FLYING }, true);
        a.x = 0.90;
        a.key(44.4, Pose { air: 0.30, ..FLYING }, false);
        a.x = 1.0;
        a.key(45.4, Pose { hands: [v(-0.35, 0.55, 0.25), v(0.4, 0.95, -0.2)], ..DUCK }, false);
        a.go(47.5, 1.2, 1.0, GUARD);
        a.go(49.0, 1.0, 1.0, STAND);
        a.go(50.0, 0.7, 1.0, CHEER);
        a.go(51.8, 0.8, 1.0, STAND);
        b.wait(KO);
        b.key(44.2, Pose { air: 0.05, ..FLUNG }, true);
        b.x = 2.9;
        b.key(45.0, Pose { air: 0.42, tip: 1.1, ..FLUNG }, false);
        b.x = 3.9;
        b.key(CRASH, LYING, true);
        b.x = 4.0;
        b.key(46.3, Pose { hip: v(0.0, 0.24, 0.0), ..LYING }, false);
        b.key(46.6, LYING, false);
        // No hard feelings.
        a.walk(52.0, 54.0, 3.05, STAND);
        a.go(55.0, 0.8, 3.05, HELP);
        b.go(54.6, 1.4, 4.0, SITTING);
        b.go(55.2, 0.5, 4.0, Pose { hands: [SITTING.hands[0], v(-0.10, 0.92, 0.36)], ..SITTING });
        a.go(56.6, 1.1, 2.95, Pose { hands: [STAND.hands[0], v(0.10, 1.10, 0.45)], ..STAND });
        b.go(56.6, 1.1, 3.95, Pose { hands: [STAND.hands[0], v(-0.10, 1.10, 0.45)], ..STAND });
        a.go(57.6, 0.8, 2.95, STAND);
        b.go(57.6, 0.8, 3.95, STAND);
        a.go(60.0, 1.0, 2.95, BOW);
        b.go(60.0, 1.0, 3.95, BOW);
        a.go(61.6, 1.0, 2.95, STAND);
        b.go(61.6, 1.0, 3.95, STAND);
        for p in [&mut a, &mut b] {
            p.wait(LOOP + 1.0);
        }
        [a, b]
    })
}

/// Where the parts of a body are in the world.
#[derive(Clone, Copy, Debug)]
pub struct Joints {
    pub chest: Mat4,
    pub head: Mat4,
    body: Mat4,
    pub shoulders: [Vec3; 2],
    elbows: [Vec3; 2],
    /// Fists.
    pub hands: [Vec3; 2],
    tops: [Vec3; 2],
    knees: [Vec3; 2],
    /// Ankles.
    pub feet: [Vec3; 2],
    toes: [f32; 2],
}

const UPPER: f32 = 0.29;
const FORE: f32 = 0.30;

pub fn joints(who: usize, beat: f32) -> Joints {
    let part = &parts()[who];
    let p = part.at(beat);
    let (ahead, up) = (Vec3::X * part.facing(), Vec3::Y);
    let right = ahead.cross(up);
    let stand = Mat4::from_cols(right.extend(0.0), up.extend(0.0), (-ahead).extend(0.0), v(p.x, p.air, 0.0).extend(1.0));
    let local = |p: Vec3| v(p.x, p.y, -p.z);
    let hip = local(p.hip);
    let body = stand * Mat4::from_rotation_y(p.turn) * Mat4::from_translation(hip) * Mat4::from_rotation_x(p.tip) * Mat4::from_translation(-hip);
    let chest = body * Mat4::from_translation(hip) * Mat4::from_rotation_y(p.twist) * Mat4::from_rotation_x(-p.lean);
    // The eyes stay on the other one, however the chest turns.
    let head = chest * Mat4::from_translation(v(0.0, 0.575, -0.02)) * Mat4::from_rotation_y(-p.twist * 0.9) * Mat4::from_rotation_x(p.lean * 0.7 - p.nod);
    // Nobody can reach further than their limbs.
    let reach = |from: Vec3, to: Vec3, long: f32| from + (to - from).clamp_length_max(long * 0.995);
    let mut j = Joints {
        chest, head, body, shoulders: [Vec3::ZERO; 2], elbows: [Vec3::ZERO; 2], hands: [Vec3::ZERO; 2], tops: [Vec3::ZERO; 2],
        knees: [Vec3::ZERO; 2], feet: [Vec3::ZERO; 2], toes: p.toes,
    };
    for i in 0..2 {
        let out = if i == 0 { -1.0 } else { 1.0 };
        j.shoulders[i] = chest.transform_point3(v(out * 0.195, 0.425, 0.0));
        j.hands[i] = reach(j.shoulders[i], body.transform_point3(local(p.hands[i])), UPPER + FORE);
        let bend = body.transform_vector3(v(out * 0.55, -0.8, 0.25));
        j.elbows[i] = joint(j.shoulders[i], j.hands[i], UPPER, FORE, bend);
        j.tops[i] = body.transform_point3(hip + v(out * 0.095, -0.01, 0.0));
        j.feet[i] = reach(j.tops[i], body.transform_point3(local(p.feet[i])), THIGH + SHIN);
        j.knees[i] = joint(j.tops[i], j.feet[i], THIGH, SHIN, body.transform_vector3(v(out * 0.25, 0.15, -1.0)));
    }
    j
}

impl Joints {
    /// The part that a `Hit` is made with.
    pub fn weapon(&self, with: usize) -> Vec3 {
        if with < 2 { self.hands[with] } else { self.feet[with - 2] }
    }

    /// Middle of the head, chest and belly.
    pub fn middle(&self) -> [Vec3; 3] {
        [self.head.transform_point3(v(0.0, 0.11, 0.0)), self.chest.transform_point3(v(0.0, 0.33, 0.0)), self.chest.transform_point3(v(0.0, 0.08, 0.0))]
    }
}

/// Suit, belt and skin. The first two are colours of the scene `walk`.
const LOOKS: [(usize, usize, usize); 2] = [(8, 13, 0), (15, 14, 1)];
const SKINS: [usize; 3] = [4, 5, 6];

fn fighter(s: &mut Scene, who: usize, beat: f32) {
    let j = joints(who, beat);
    let (suit, color, skin) = LOOKS[who];
    let right = j.body.transform_vector3(Vec3::X);
    let mut b = s.moving(0);
    b.density = 1.0;
    for i in 0..2 {
        limb(&mut b, j.tops[i], j.knees[i], 0.098, 0.074, right, suit);
        limb(&mut b, j.knees[i], j.feet[i], 0.078, 0.066, right, suit);
        // Bare feet.
        let shin = (j.feet[i] - j.knees[i]).normalize();
        let level = j.body.transform_vector3(v(0.0, j.toes[i].sin(), -j.toes[i].cos()));
        let ahead = if j.toes[i] > 0.4 { (level - shin * level.dot(shin) * 0.5).normalize() } else { level };
        let side = ahead.cross(-shin).normalize_or(right);
        let up = side.cross(ahead);
        let m = Mat4::from_cols(side.extend(0.0), up.extend(0.0), (-ahead).extend(0.0), j.feet[i].extend(1.0));
        let start = b.out.len();
        b.taper(&m, v(0.0, -0.045, -0.05), v(0.088, 0.075, 0.23), Vec2::new(0.95, 0.45), WHITE, ONE);
        dye(&mut b, start, SKINS[skin]);
        limb(&mut b, j.shoulders[i], j.elbows[i], 0.070, 0.058, right, suit);
        limb(&mut b, j.elbows[i], j.hands[i], 0.056, 0.040, right, if who == 0 { SKINS[skin] } else { suit });
        let fore = (j.hands[i] - j.elbows[i]).normalize();
        let side = fore.cross(right.cross(fore)).normalize_or(right);
        let m = Mat4::from_cols(side.extend(0.0), side.cross(fore).extend(0.0), (-fore).extend(0.0), j.hands[i].extend(1.0));
        let start = b.out.len();
        b.taper(&m, v(0.0, 0.0, -0.03), v(0.100, 0.095, 0.13), Vec2::splat(0.85), WHITE, ONE);
        dye(&mut b, start, color);
    }
    let jacket = [
        (-0.17, 0.0, 0.205, 0.170), (-0.04, 0.0, 0.180, 0.142), (0.12, 0.0, 0.162, 0.122), (0.32, 0.01, 0.200, 0.138), (0.44, 0.0, 0.205, 0.122),
        (0.505, -0.005, 0.135, 0.095), (0.525, 0.0, 0.080, 0.080),
    ];
    let start = b.out.len();
    loft(&mut b, &j.chest, &jacket, 12, 0, WHITE, ONE);
    dye(&mut b, start, suit);
    let start = b.out.len();
    loft(&mut b, &j.chest, &[(-0.03, 0.0, 0.186, 0.149), (0.05, 0.0, 0.182, 0.144)], 12, 0, WHITE, ONE);
    b.cube(&j.chest, v(0.0, 0.01, -0.155), v(0.07, 0.07, 0.05), WHITE, ONE);
    // The jacket is crossed over the chest.
    for (from, to) in [(v(-0.085, 0.50, -0.105), v(0.055, 0.05, -0.150)), (v(0.085, 0.50, -0.105), v(-0.015, 0.24, -0.150))] {
        let at = |p: Vec3| j.chest.transform_point3(p);
        limb(&mut b, at(from), at(to), 0.020, 0.020, right, color);
    }
    let neck = j.head.transform_point3(v(0.0, 0.03, 0.0));
    dye(&mut b, start, color);
    limb(&mut b, neck, j.chest.transform_point3(v(0.0, 0.48, 0.0)), 0.056, 0.062, right, SKINS[skin]);
    let shape = [
        (-0.02, 0.012, 0.0, 0.0), (0.0, 0.022, 0.046, 0.050), (0.035, 0.012, 0.070, 0.082), (0.10, 0.004, 0.084, 0.098),
        (0.165, 0.0, 0.086, 0.100), (0.215, -0.004, 0.068, 0.080), (0.24, -0.005, 0.0, 0.0),
    ];
    let shut = who == 1 && (KO + 0.1..54.2).contains(&beat) || HITS.iter().any(|h| h.who != who && h.harm > 0.0 && (0.0..0.7).contains(&(beat - h.beat)));
    loft(&mut b, &j.head, &shape, 16, 0, HEADS + if shut && skin == 0 { 3 } else { skin as u32 }, ONE);
    let start = b.out.len();
    b.taper(&j.head, v(0.0, 0.092, -0.108), v(0.022, 0.034, 0.022), Vec2::new(0.7, 0.4), WHITE, ONE);
    for out in [-1.0, 1.0] {
        b.cube(&j.head, v(out * 0.088, 0.105, 0.005), v(0.014, 0.045, 0.028), WHITE, ONE);
    }
    dye(&mut b, start, SKINS[skin]);
    let start = b.out.len();
    loft(&mut b, &j.head, &[(0.148, 0.0, 0.091, 0.105), (0.178, 0.0, 0.088, 0.102)], 16, 0, WHITE, ONE);
    dye(&mut b, start, color);

    // Ends of the headband and the belt. They hang where the knot was a moment ago.
    for (at, long, wide) in [(v(-0.015, 0.16, 0.10), 6, 0.022), (v(0.02, 0.15, 0.10), 5, 0.022), (v(-0.03, -0.01, -0.17), 4, 0.03), (v(0.04, -0.01, -0.17), 4, 0.03)] {
        let head = at.z > 0.0;
        let knot = |ago: f32| {
            let j = joints(who, (beat - ago).max(0.0));
            if head { j.head.transform_point3(at) } else { j.chest.transform_point3(at) }
        };
        let mut points: Vec<Vec3> = (0..=long).map(|i| {
            let k = i as f32;
            let blow = if head { v(0.030 * k, -0.045 * k, 0.012 * k * (beat * 5.0 - k + at.x * 60.0).sin()) } else { v(0.004 * k, -0.075 * k, 0.004 * k * (beat * 4.0 - k).sin()) };
            let p = knot(k * 0.07) + blow;
            v(p.x, p.y.max(0.02), p.z)
        }).collect();
        // Cloth does not stretch.
        for i in 1..points.len() {
            points[i] = points[i - 1] + (points[i] - points[i - 1]).clamp_length_max(0.085);
        }
        let start = b.out.len();
        for w in points.windows(2) {
            let wide = Vec3::Y.cross(w[1] - w[0]).cross(w[1] - w[0]).normalize_or(Vec3::Y) * wide;
            let quad = [w[0] - wide, w[1] - wide, w[1] + wide, w[0] + wide];
            let back = [quad[3], quad[2], quad[1], quad[0]];
            for q in [quad, back] {
                b.face(&Mat4::IDENTITY, &q, &[Vec2::splat(0.5); 4], WHITE, ONE);
            }
        }
        dye(&mut b, start, color);
    }
}

/// What someone has left, from 1 to 0.
fn health(who: usize, beat: f32) -> f32 {
    let lost: f32 = HITS.iter().filter(|h| h.who != who).map(|h| h.harm * ((beat - h.beat) * 4.0).clamp(0.0, 1.0)).sum();
    (1.0 - lost).max(0.0)
}

/// Beats and how strong it shakes the picture.
fn shake(beat: f32) -> f32 {
    HITS.iter().filter(|h| beat >= h.beat).map(|h| (0.25 + h.harm * 3.0) * (-(beat - h.beat) * 3.5).exp()).sum::<f32>().min(1.5)
}

/// Like a film: beat it starts at, angle around the fighters, distance, height, each from and to, and who is in
/// the middle.
const CUTS: [(f32, [f32; 2], [f32; 2], [f32; 2], f32); 14] = [
    (0.0, [0.55, 0.30], [6.4, 5.0], [0.9, 1.2], 0.5), (4.0, [-0.55, -0.25], [4.4, 3.4], [0.35, 0.7], 0.5), (8.0, [0.20, -0.15], [3.1, 2.8], [1.3, 1.2], 0.5),
    (12.0, [0.75, 0.45], [2.9, 3.0], [1.0, 1.4], 0.5), (15.0, [-0.55, -0.10], [3.5, 3.2], [0.6, 0.9], 0.5), (20.0, [0.15, 0.50], [3.4, 3.2], [0.45, 0.6], 0.5),
    (24.0, [0.10, -0.25], [4.2, 5.0], [1.0, 1.2], 0.5), (28.0, [-0.45, 0.75], [4.6, 2.9], [0.8, 1.2], 0.5), (34.0, [-0.35, 0.10], [2.8, 3.1], [1.1, 0.9], 0.5),
    (38.0, [0.45, 0.20], [5.0, 5.4], [0.6, 0.7], 0.5), (41.0, [-0.75, 0.55], [3.9, 3.5], [0.7, 1.0], 0.5), (45.0, [0.15, 0.05], [5.4, 5.0], [1.2, 1.0], 0.5),
    (49.0, [0.70, 0.45], [3.3, 2.7], [0.6, 0.8], 0.0), (52.0, [-0.25, 0.15], [4.2, 5.6], [1.2, 1.7], 0.5),
];

/// The camera at some time: position, direction and how far it leans.
pub fn watch(time: f32) -> (Vec3, Vec3, f32) {
    let beat = (time / BEAT).rem_euclid(LOOP);
    let i = CUTS.partition_point(|c| c.0 <= beat) - 1;
    let end = CUTS.get(i + 1).map_or(LOOP, |c| c.0);
    let (start, a, far, high, who) = CUTS[i];
    let w = (beat - start) / (end - start);
    let at = |r: [f32; 2]| r[0] + (r[1] - r[0]) * (w * 0.6 + 0.4 * w * w * (3.0 - 2.0 * w));
    // Averaged over a moment, or it would jump along with every blow.
    let mut middle = Vec3::ZERO;
    for k in -4..=4 {
        let t = (beat + k as f32 * 0.22).clamp(start, end);
        let [a, b] = parts().each_ref().map(|p| p.at(t));
        middle += v(a.x + (b.x - a.x) * who, 0.98 + (a.air + b.air) * 0.3 - (0.8 - a.hip.y.min(b.hip.y)).max(0.0) * 0.4, 0.0) / 9.0;
    }
    let (sin, cos) = at(a).sin_cos();
    let mut eye = middle + v(sin, 0.0, cos) * at(far);
    eye.y = at(high);
    let s = shake(beat);
    let wobble = v((beat * 61.0).sin(), (beat * 53.0).cos(), (beat * 47.0).sin()) * 0.028 * s;
    let ahead = (middle - eye).normalize();
    (eye + wobble, (ahead + wobble * 0.35).normalize(), (beat * 57.0).sin() * 0.012 * s)
}

/// Flashes, sparks and the marks that fast hands and feet leave in the air.
fn blows(s: &mut Scene, beat: f32) {
    for h in &HITS {
        let age = beat - h.beat;
        let color = if h.harm > 0.0 { v(1.6, 0.8, 0.25) } else { v(0.5, 0.75, 1.2) };
        let hurts = if h.harm > 0.0 { 0.8 + h.harm * 3.0 } else { 0.55 };
        if h.beat != CRASH && (-0.30..0.35).contains(&age) {
            let mut last: Option<(Vec3, Vec3)> = None;
            for k in 0..=10 {
                let t = h.beat - 0.30 + k as f32 * 0.03;
                if t > beat {
                    break;
                }
                let j = joints(h.who, t);
                let tip = j.weapon(h.with);
                let root = if h.with < 2 { j.elbows[h.with] } else { j.knees[h.with - 2] };
                let inner = tip.lerp(root, 0.42);
                if let Some((a, b)) = last {
                    let fade = (k as f32 / 10.0).powi(2) * (1.0 - (age / 0.35).max(0.0)) * 0.5;
                    let c = |p: Vec3, a: f32| Vertex { pos: p.into(), uv: [0.5; 2], tex: WHITE | GLOWING, color: (color * 0.7).extend(a).into() };
                    let q = [c(a, fade), c(tip, fade), c(inner, 0.0), c(b, 0.0)];
                    for k in [0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2] {
                        s.frame.add.push(q[k]);
                    }
                }
                last = Some((tip, inner));
            }
        }
        if !(0.0..1.2).contains(&age) || h.beat == CRASH {
            continue;
        }
        let at = joints(h.who, h.beat).weapon(h.with);
        let bright = (-age * 7.0).exp();
        s.halo(at, 0.30 * hurts + age * 0.5, color * bright);
        s.frame.globals.add_light(at + Vec3::Z * 0.3, 3.0, color * bright * 0.55 * hurts);
        for i in 0..(9.0 * hurts) as u32 {
            let k = (h.beat * 8.0) as u32 * 64 + i;
            let a = random(k) * TAU;
            let dir = v(a.cos() * 0.9, a.sin(), random(k + 7000) - 0.5).normalize();
            let fast = 1.4 + 2.2 * random(k + 900);
            // Slower and slower, and down in the end.
            let go = |t: f32| at + dir * fast * hurts.min(1.4) * (1.0 - (-t * 5.0).exp()) * 0.30 - Vec3::Y * t * t * 0.5;
            let glow = (1.0 - age / 0.9).max(0.0);
            beam(&mut s.frame.add, s.eye, go(age), go((age - 0.12).max(0.0)), 0.010, WHITE | GLOWING, (color * 1.3).extend(glow));
        }
    }
}

/// Boxes that someone falls into. They fly apart and stay where they come to rest.
fn boxes(s: &mut Scene, beat: f32) {
    let t = (beat - CRASH + 0.12).max(0.0) * BEAT;
    for i in 0..11u32 {
        let (row, high) = if i < 5 { (i, 0) } else if i < 9 { (i - 5, 1) } else { (i - 9, 2) };
        let size = 0.42;
        let home = v(5.15 + 0.05 * random(i + 40), size / 2.0 + high as f32 * size, (row as f32 - 2.0 + high as f32 * 0.5) * (size + 0.02));
        let go = v(1.2 + 2.0 * random(i + 60), 1.6 + 2.4 * random(i + 70), home.z * 2.0 + random(i + 80) - 0.5);
        let low = size / 2.0;
        // Up, down, and once more a little.
        let first = (go.y + (go.y * go.y + 2.0 * 9.81 * (home.y - low)).sqrt()) / 9.81;
        let second = first * 0.45;
        let y = if t < first { home.y + go.y * t - 4.905 * t * t } else { low + (4.905 * (t - first) * (second - (t - first))).max(0.0) };
        let slide = t.min(first) + (1.0 - (-(t - first).max(0.0) * 3.0).exp()) * 0.25;
        let turns = (random(i + 90) * 3.0).round() * FRAC_PI_2 * (t / (first + second)).min(1.0);
        let yaw = (random(i) - 0.5) * 0.3 + (random(i + 20) - 0.5) * slide * 2.5;
        let m = Mat4::from_translation(v(home.x + go.x * slide, y, home.z + go.z * slide)) * Mat4::from_rotation_y(yaw) * Mat4::from_rotation_z(-turns);
        let mut b = s.moving(0);
        b.density = 1.6;
        b.cube(&m, Vec3::ZERO, Vec3::splat(size), PLANKS, v(1.1, 0.95, 0.75));
        for x in [-1.0, 1.0] {
            b.cube(&m, v(x * (size / 2.0 - 0.03), 0.0, 0.0), v(0.05, size + 0.02, size + 0.02), PLANKS, v(0.7, 0.55, 0.42));
        }
    }
    if t > 0.0 && t < 1.6 {
        for i in 0..14u32 {
            let a = random(i + 300) * TAU;
            let at = v(4.4 + a.cos() * t * 1.3, 0.15 + 0.5 * random(i + 330) * t, a.sin() * t * 1.3);
            sprite(&mut s.frame.blend, s.right, s.up, at, 0.25 + t * 0.4, a, HALO | SOFT, v(0.55, 0.42, 0.36).extend(0.30 * (1.0 - t / 1.6)));
        }
    }
}

/// Names, health and what the announcer shouts.
fn signs(s: &mut Scene, size: (f32, f32), beat: f32) {
    let (w, h) = size;
    let mut ui = Ui { out: &mut s.frame.ui, w, h };
    let long = (w * 0.36).min(170.0).round();
    let y = h - 26.0;
    for (who, name) in ["ember", "tide"].into_iter().enumerate() {
        let x = if who == 0 { w / 2.0 - 14.0 - long } else { w / 2.0 + 14.0 };
        let left = health(who, beat);
        // The part that was just lost stays white for a moment.
        let before = health(who, beat - 1.2);
        ui.rect(x - 2.0, y - 2.0, long + 4.0, 11.0, [0.02, 0.02, 0.04, 0.9]);
        let mut bar = |part: f32, color: [f32; 4]| {
            let wide = (long * part).round();
            ui.rect(if who == 0 { x + long - wide } else { x }, y, wide, 7.0, color);
        };
        bar(before, [1.0, 0.95, 0.85, 1.0]);
        bar(left, if left < 0.3 { [1.0, 0.55, 0.05, 1.0] } else if who == 0 { [0.90, 0.16, 0.10, 1.0] } else { [0.04, 0.48, 0.62, 1.0] });
        let at = if who == 0 { x } else { x + long - Ui::text_width(name, 1.0) };
        ui.label(at, y - 14.0, 1.0, [1.0, 0.93, 0.82, 1.0], name);
    }
    let shout = [(1.0, 3.6, "round 1"), (4.0, 5.6, "fight!"), (45.0, 48.8, "k.o."), (50.0, 52.0, "ember wins")].into_iter().find(|c| (c.0..c.1).contains(&beat));
    if let Some((from, to, text)) = shout {
        // Not over the face of the winner.
        let high = if from == 50.0 { 0.66 } else { 0.24 };
        let big = if w > 300.0 { 4.0 } else { 2.0 };
        // It lands with a jolt, and blinks away.
        let jolt = ((-(beat - from) * 9.0).exp() * 26.0).round();
        if to - beat > 0.35 || (beat * 16.0) as u32 % 2 == 0 {
            ui.neon((w - Ui::text_width(text, big)) / 2.0, h * high - jolt, big, [1.0, 0.42, 0.18], 1.0, text);
        }
    }
    // Blows in a row by the same one.
    let landed: Vec<&Hit> = HITS.iter().filter(|h| h.harm > 0.0 && h.beat <= beat).collect();
    if let Some(last) = landed.last().filter(|h| beat - h.beat < 1.3 && beat < KO) {
        let row = landed.iter().rev().zip(landed.iter().rev().skip(1)).take_while(|(a, b)| a.who == last.who && b.who == last.who && a.beat - b.beat < 1.2).count() + 1;
        if row > 1 {
            let text = format!("{row} hits");
            let x = if last.who == 0 { w * 0.12 } else { w * 0.88 - Ui::text_width(&text, 2.0) };
            ui.label(x, h * 0.36, 2.0, [1.0, 0.85, 0.3, 1.0], &text);
        }
    }
}

pub fn draw(shot: &Shot) -> Scene {
    let beat = (shot.time / BEAT).rem_euclid(LOOP);
    let sun = v(-0.42, 0.36, -0.62);
    let light = Light { ambient: v(0.27, 0.23, 0.36), dir: sun.normalize(), color: v(1.10, 0.58, 0.28) };
    let sky = v(0.27, 0.075, 0.10);
    let mut s = Scene::new(shot, 0.95, light, sky, 130.0);
    // The stage, on stones.
    s.block(v(0.0, -0.1, 0.0), v(15.0, 0.2, 8.6), PLANKS | MIRROR, v(1.05, 0.85, 0.75));
    s.block(v(0.0, -0.35, 0.0), v(15.6, 0.3, 9.2), STONE, v(0.7, 0.62, 0.62));
    s.block(v(0.0, -0.75, 0.0), v(260.0, 0.5, 260.0), STONE, v(0.42, 0.30, 0.30));
    for x in [-7.35, 7.35] {
        for z in [-4.15, 4.15] {
            s.block(v(x, 0.4, z), v(0.22, 1.0, 0.22), PLANKS, v(0.75, 0.25, 0.18));
        }
    }
    // A gate, and lanterns.
    let red = v(0.85, 0.20, 0.14);
    for x in [-2.6, 2.6] {
        s.column(v(x, -0.5, -9.0), 0.24, 6.2, WHITE, red);
        s.block(v(x, -0.2, -9.0), v(0.8, 0.6, 0.8), STONE, Vec3::splat(0.4));
    }
    s.block(v(0.0, 4.5, -9.0), v(6.4, 0.32, 0.28), WHITE, red);
    s.block(v(0.0, 5.75, -9.0), v(7.6, 0.36, 0.5), WHITE, red);
    s.block(v(0.0, 6.02, -9.0), v(8.3, 0.2, 0.7), WHITE, Vec3::splat(0.10));
    s.block(v(0.0, 5.1, -9.0), v(0.5, 0.9, 0.16), WHITE, Vec3::splat(0.12));
    for (i, (x, z)) in [(-6.3, -3.7), (-2.1, -3.7), (2.1, -3.7), (6.3, -3.7), (-6.9, 3.2), (6.9, 3.2)].into_iter().enumerate() {
        s.block(v(x, 0.35, z), v(0.16, 0.7, 0.16), STONE, Vec3::splat(0.5));
        s.block(v(x, 0.74, z), v(0.46, 0.08, 0.46), STONE, Vec3::splat(0.6));
        s.block(v(x, 0.96, z), v(0.28, 0.34, 0.28), WHITE | EMISSIVE, v(1.9, 1.0, 0.36));
        s.block(v(x, 1.18, z), v(0.56, 0.10, 0.56), STONE, Vec3::splat(0.5));
        let flicker = 0.9 + 0.1 * (s.time * 9.0 + i as f32 * 2.0).sin() * (s.time * 5.3 + i as f32).cos();
        s.frame.globals.add_light(v(x, 1.1, z + if z < 0.0 { 0.5 } else { -0.5 }), 4.6, v(1.0, 0.50, 0.16) * flicker);
        s.halo(v(x, 0.98, z), 0.75, v(0.55, 0.27, 0.09) * flicker);
    }
    if !s.moving_only {
        // Hills, the further the paler, and trees in bloom.
        for i in 0..26u32 {
            let far = 45.0 + 30.0 * random(i + 610);
            let a = (i as f32 / 26.0 - 0.5) * 3.6 + PI;
            let high = 8.0 + 14.0 * random(i + 640) * far / 60.0;
            let m = Mat4::from_translation(v(a.sin() * far, -1.0, a.cos() * far)) * Mat4::from_rotation_y(random(i) * 3.0) * Mat4::from_rotation_x(FRAC_PI_2);
            s.build(0).taper(&m, v(0.0, 0.0, -high / 2.0), v(26.0, 26.0, high), Vec2::splat(0.12), WHITE, v(0.16, 0.09, 0.13));
        }
        for i in 0..9u32 {
            let x = [-13.0, -9.5, -6.2, 6.4, 9.0, 12.5, -11.5, 11.0, 15.0][i as usize];
            let at = v(x, -0.5, -8.0 - 5.0 * random(i + 700) + if i > 5 { 9.0 } else { 0.0 });
            let tall = 2.4 + random(i + 710);
            s.column(at, 0.20, tall, PLANKS, v(0.42, 0.28, 0.25));
            for k in 0..6u32 {
                let n = i * 8 + k + 720;
                let p = at + v((random(n) - 0.5) * 2.6, tall + 1.3 * random(n + 100), (random(n + 200) - 0.5) * 2.4);
                s.build(0).sphere(&Mat4::from_translation(p), 0.75 + 0.55 * random(n + 300), BLOSSOM, v(1.75, 0.72, 0.95) * (0.8 + 0.3 * random(n + 400)));
            }
        }
    }
    let far = s.eye + sun.normalize() * 200.0;
    for (half, color) in [(120.0, v(0.42, 0.16, 0.06)), (46.0, v(0.65, 0.28, 0.10))] {
        sprite(&mut s.frame.add, s.right, s.up, far, half, 0.0, HALO | GLOWING | SKY, color.extend(1.0));
    }
    // The sun itself is a clean disc.
    for i in 0..40 {
        let at = |i: i32| {
            let (sin, cos) = (i as f32 / 40.0 * TAU).sin_cos();
            far + (s.right * cos + s.up * sin) * 15.0
        };
        for p in [far, at(i), at(i + 1)] {
            s.frame.add.push(Vertex { pos: p.into(), uv: [0.5; 2], tex: WHITE | GLOWING | SKY, color: [1.6, 0.85, 0.42, 1.0] });
        }
    }

    for who in 0..2 {
        fighter(&mut s, who, beat);
    }
    boxes(&mut s, beat);
    blows(&mut s, beat);
    // Petals in the wind.
    for i in 0..70u32 {
        let fall = 0.35 + 0.3 * random(i + 820);
        let y = 5.0 - (s.time * fall + random(i + 830) * 5.4).rem_euclid(5.4);
        let x = (random(i + 840) * 18.0 + s.time * 0.7 + (s.time * 0.8 + i as f32).sin() * 0.4).rem_euclid(18.0) - 9.0;
        let at = v(x, y, random(i + 850) * 9.0 - 5.2 + (s.time * 0.6 + i as f32 * 2.0).cos() * 0.3);
        let turn = s.time * (1.0 + random(i + 860)) + i as f32;
        let flat = 0.35 + 0.65 * (turn * 1.7).sin().abs();
        let (right, up) = (s.right * flat, s.up);
        sprite(&mut s.frame.blend, right, up, at, 0.035, turn, WHITE | SOFT, v(0.95, 0.42, 0.52).extend(0.95));
    }
    signs(&mut s, shot.size, beat);

    s.frame.globals.set_sun(sun, v(1.0, 0.0, 0.0), 10.0, 0.6);
    s.frame.globals.set_mirror(Vec3::ZERO, Vec3::Y, 0.28);
    s.frame.globals.set_bloom(0.40, 0.80);
    // A white flash for the last kick, and black between the rounds.
    let flash = (-(beat - KO).max(0.0) * 7.0).exp() * (beat >= KO) as u32 as f32;
    s.frame.globals.set_brightness(1.0 + flash * 1.6);
    s.frame.globals.set_color_split(shake(beat) * 0.35);
    s.frame.globals.set_fade((1.0 - beat / 0.7).max(1.0 - (LOOP - beat) / 1.2).clamp(0.0, 1.0));
    s
}
