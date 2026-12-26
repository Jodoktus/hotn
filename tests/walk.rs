//! How the people in the example `walk` put their feet.
#[allow(dead_code)]
#[path = "../examples/scenes/mod.rs"]
mod scenes;
use scenes::walk::{follow, foot, hips, way, HALF, LEG, STEP};

const PARTS: u32 = 400;

#[test]
fn feet_stay_where_they_are_put() {
    for side in 0..2 {
        for i in 0..PARTS * 6 {
            let (a, b) = (foot(side, i as f32 / PARTS as f32), foot(side, (i + 1) as f32 / PARTS as f32));
            if a.planted && b.planted {
                assert!((a.along - b.along).abs() < 1e-4, "slides at step {i}: {a:?}, then {b:?}");
            }
            assert!((a.along - b.along).abs() < 0.02 && (a.high - b.high).abs() < 0.01, "jumps at step {i}: {a:?}, then {b:?}");
        }
    }
}

#[test]
fn one_foot_is_always_down_and_legs_reach() {
    for i in 0..PARTS * 4 {
        let steps = i as f32 / PARTS as f32;
        let feet = [foot(0, steps), foot(1, steps)];
        assert!(feet.iter().any(|f| f.high < 0.13), "in the air at {steps}: {feet:?}");
        for f in feet {
            let far = (f.along - steps * STEP).hypot(hips(steps) - f.high);
            assert!(far < LEG, "a leg would have to be {far} m long at {steps}");
        }
    }
}

/// Also where the way starts over.
#[test]
fn the_way_and_the_camera_are_smooth() {
    for i in 0..9000 {
        let along = i as f32 * 0.01;
        for out in [0.0, 4.0] {
            let ((a, d), (b, e)) = (way(along, out), way(along + 0.01, out));
            assert!((a.distance(b) - 0.01).abs() < 1e-3 && d.distance(e) < 0.01, "at {along} m, {out} m out");
        }
        let ((a, d), (b, e)) = (follow(i as f32 / 60.0), follow((i + 1) as f32 / 60.0));
        assert!(a.distance(b) < 0.12 && d.distance(e) < 0.03, "the camera jumps after {i} frames");
        assert!(a.x.abs() < 12.0 && a.z.abs() < HALF + 12.0 && a.y > 0.8);
    }
}
