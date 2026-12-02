// SPDX-License-Identifier: Apache-2.0
//! Booleans whose results once came out wrong.

use smlib::*;

fn volume(body: &Brep) -> f64 {
    body.volume(1e-6).unwrap()
}

/// A capsule of radius 1 from `a` to `b`: a ball swept along the line between them.
fn capsule(a: Point, b: Point) -> Brep {
    let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
    let profile = vec![
        create_arc([length, 0.0, 0.0], 1.0, 0.0, 90.0).unwrap(),
        create_line_segment([length, 1.0, 0.0], [0.0, 1.0, 0.0]).unwrap(),
        create_arc([0.0, 0.0, 0.0], 1.0, 90.0, 180.0).unwrap(),
        create_line_segment([-1.0, 0.0, 0.0], [length + 1.0, 0.0, 0.0]).unwrap(),
    ];
    let mut body = rotational_sweep(&profile, [0.0; 3], [1.0, 0.0, 0.0], 360.0, false).unwrap();
    let x = [(b[0] - a[0]) / length, (b[1] - a[1]) / length, (b[2] - a[2]) / length];
    let mut y = if x[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let along = y[0] * x[0] + y[1] * x[1] + y[2] * x[2];
    (0..3).for_each(|index| y[index] -= along * x[index]);
    let norm = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt();
    (0..3).for_each(|index| y[index] /= norm);
    body.transform(a, x, y).unwrap();
    body
}

/// Two capsules of length 10 meeting at right angles in a shared ball, in and out of the plane of
/// the first: the shape check that tells coincident surfaces apart sampled a pole of a ball, took
/// its meridian on the other capsule's cylinder for coincidence, and the union lost most of a
/// capsule (35.34, less than one).
#[test]
fn union_of_capsules_meeting_at_a_ball() {
    thread::start();
    let pi = std::f64::consts::PI;
    let one = 10.0 * pi + 4.0 / 3.0 * pi;
    // what the two share: the ball, and a quarter of the bicylinder of their cylinders
    let expected = 2.0 * one - pi - 4.0 / 3.0;
    let pairs = [
        ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ([10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [10.0, 10.0, 0.0], [10.0, 10.0, 10.0]),
        ([10.0, 10.0, 0.0], [10.0, 10.0, 10.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
    ];
    for (a, b, c, d) in pairs {
        let union = boolean_union(capsule(a, b), capsule(c, d)).unwrap();
        assert!(union.is_manifold_solid());
        let got = volume(&union);
        assert!((got - expected).abs() < 1e-3, "{a:?}-{b:?} with {c:?}-{d:?}: volume {got}, expected {expected}");
    }
    thread::bury();
}
