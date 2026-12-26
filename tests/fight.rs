//! That the fight in the examples looks like one.
#[allow(dead_code)]
#[path = "../examples/scenes/mod.rs"]
mod scenes;
use scenes::fight::{joints, watch, BEAT, HITS, LOOP};

#[test]
fn every_blow_lands() {
    let mut wrong = vec![];
    for h in HITS.iter().filter(|h| h.beat < 45.0) {
        let (by, to) = (joints(h.who, h.beat), joints(1 - h.who, h.beat));
        let at = by.weapon(h.with);
        // Blocked by hands, or into the body.
        let near = |p: &[glam::Vec3]| p.iter().map(|p| p.distance(at)).fold(9.0, f32::min);
        let gap = if h.harm > 0.0 { near(&to.middle()) } else { near(&to.hands).min(near(&to.middle())) };
        if !(0.10..0.30).contains(&gap) && !(h.harm == 0.0 && gap < 0.3) {
            wrong.push(format!("beat {}: {gap:.2} m away, at {at:.2}, them {:.2?}", h.beat, to.middle()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn nobody_sinks_or_overlaps() {
    let mut wrong = vec![];
    for i in 0..(LOOP * 50.0) as u32 {
        let beat = i as f32 / 50.0;
        let two = [joints(0, beat), joints(1, beat)];
        for (who, j) in two.iter().enumerate() {
            for p in j.feet.iter().chain(&j.hands).chain(&j.middle()) {
                if p.y < 0.03 {
                    wrong.push(format!("beat {beat}: fighter {who} is in the ground at {p:.2}"));
                }
            }
        }
        let gap = two[0].middle()[1].distance(two[1].middle()[1]);
        if gap < 0.42 {
            wrong.push(format!("beat {beat}: only {gap:.2} m between them"));
        }
    }
    assert!(wrong.is_empty(), "{} times\n{}", wrong.len(), wrong.iter().step_by(1 + wrong.len() / 25).cloned().collect::<Vec<_>>().join("\n"));
}

/// Fast, but not faster than people can.
#[test]
fn nothing_jumps() {
    let mut wrong = vec![];
    for i in 0..(LOOP * 100.0) as u32 - 1 {
        let (a, b) = (i as f32 / 100.0, (i + 1) as f32 / 100.0);
        for who in 0..2 {
            let (x, y) = (joints(who, a), joints(who, b));
            let far = x.hands.iter().chain(&x.feet).chain(&x.middle()).zip(y.hands.iter().chain(&y.feet).chain(&y.middle())).map(|(p, q)| p.distance(*q)).fold(0.0, f32::max);
            let speed = far / (0.01 * BEAT);
            if speed > 26.0 {
                wrong.push(format!("beat {a}: fighter {who} moves at {speed:.0} m/s"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} times\n{}", wrong.len(), wrong.iter().step_by(1 + wrong.len() / 25).cloned().collect::<Vec<_>>().join("\n"));
    for i in 0..3000 {
        let (eye, ahead, _) = watch(i as f32 * 0.01);
        assert!(eye.y > 0.2 && eye.z > 0.5 && (ahead.length() - 1.0).abs() < 1e-3, "camera at {eye}");
    }
}
