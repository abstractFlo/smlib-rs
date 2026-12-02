// SPDX-License-Identifier: Apache-2.0
//! Bodies built from curves and profiles: sweeps, extrusions, planar faces.

use smlib::*;

fn square(size: f64) -> Vec<Curve> {
    let corners = [[0.0, 0.0, 0.0], [size, 0.0, 0.0], [size, size, 0.0], [0.0, size, 0.0]];
    (0..4).map(|index| create_line_segment(corners[index], corners[(index + 1) % 4]).unwrap()).collect()
}

/// The caller's curves stay the caller's: the body's edges have curves of their own, and dropping
/// the curves first leaves the body whole.
#[test]
fn planar_faces_leave_the_curves_to_the_caller() {
    thread::start();
    let curves = square(2.0);
    let given: Vec<usize> = curves.iter().map(|curve| curve.raw_curve() as usize).collect();
    let body = create_planar_faces(&curves).unwrap();
    for edge in body.edges() {
        let curve = edge.curve().unwrap();
        assert!(!given.contains(&(curve.raw_curve() as usize)), "an edge uses one of the caller's curves");
    }
    drop(curves);
    let mut body = body;
    body.translate([1.0, 0.0, 0.0]).unwrap();
    let area = body.area(1e-6).unwrap();
    assert!((area - 4.0).abs() < 1e-6, "area {area}");
    let copy = body.copy().unwrap();
    drop(body);
    assert_eq!(copy.face_count(), 1);
    drop(copy);
    thread::bury();
}

/// A whole circle tapered to its apex is a cone (it read past the end of its one-curve profile).
#[test]
fn taper_of_a_whole_circle_to_its_apex() {
    thread::start();
    let height = 2.0f64;
    let draft = 1.0f64.atan2(height).to_degrees();
    let cone = std::f64::consts::PI * height / 3.0;
    for profile in [vec![create_circle([0.0; 3], 1.0).unwrap()], vec![create_arc([0.0; 3], 1.0, 0.0, 360.0).unwrap()]] {
        let body = taper_extrude(&profile, height, draft, 3, false).unwrap();
        assert!(body.is_manifold_solid());
        let volume = body.volume(1e-4).unwrap();
        assert!((volume - cone).abs() < 1e-4 * cone, "volume {volume}, the cone's {cone}");
    }
    thread::bury();
}
