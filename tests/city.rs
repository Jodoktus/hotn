//! The flight through the example's city.
#[allow(dead_code)]
#[path = "../examples/scenes/mod.rs"]
mod scenes;
use glam::Vec3;
use scenes::city;

/// Way points in the time of one flight.
const STEPS: u32 = 6000;

fn at(step: u32) -> (Vec3, Vec3, f32) {
    city::flight(step as f32 / STEPS as f32 * city::LOOP)
}

#[test]
fn the_flight_hits_nothing() {
    for step in 0..STEPS {
        let (eye, ..) = at(step);
        assert!(eye.y > 1.5, "too low at {eye}");
        for (min, max) in city::obstacles() {
            let gap = eye.distance(eye.clamp(*min, *max));
            assert!(gap > 1.2, "{gap} m from a house at {eye}, {} s: {min} {max}", step as f32 / STEPS as f32 * city::LOOP);
        }
    }
}

/// Also where it starts over.
#[test]
fn the_flight_is_smooth() {
    for step in 0..STEPS {
        let ((eye, ahead, roll), (eye2, ahead2, roll2)) = (at(step), at(step + 1));
        assert!((ahead.length() - 1.0).abs() < 1e-3);
        assert!(eye.distance(eye2) < 1.0, "jumps from {eye} to {eye2}");
        assert!(ahead.distance(ahead2) < 0.015, "turns too fast at {eye}: {}", ahead.distance(ahead2));
        assert!((roll - roll2).abs() < 0.03 && roll.abs() < 0.7, "leans too much at {eye}: {roll}, then {roll2}");
    }
}
