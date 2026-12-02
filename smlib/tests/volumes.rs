// SPDX-License-Identifier: Apache-2.0
//! Volumes and mass properties against their closed forms.

use smlib::*;
use std::f64::consts::PI;

/// The edges of `body` whose two ends both lie at height `z`.
fn edges_at_height(body: &Brep, z: f64) -> Vec<EdgeHandle> {
    body.edges()
        .iter()
        .filter(|edge| {
            let (low, high) = edge.bounding_box(false).unwrap();
            (low[2] - z).abs() < 1e-6 && (high[2] - z).abs() < 1e-6
        })
        .map(|edge| edge.handle())
        .collect()
}

fn relative_error(value: f64, exact: f64) -> f64 {
    (value - exact).abs() / exact.abs()
}

/// A chamfer was fitted at 4 x its edge's tolerance, its face did not close on its neighbours, and
/// the volume of a cylinder r 5 h 10 with its top rim chamfered 1 was 3.1e-6 short.
#[test]
fn chamfered_cylinder_rim() {
    thread::start();
    let mut body = create_cylinder([0.0, 0.0, 0.0], 5.0, 10.0).unwrap();
    let rim = edges_at_height(&body, 10.0);
    assert_eq!(rim.len(), 1);
    body.fillet_edges_per_edge(&rim, &[1.0], &[CrossSection::Linear], 1, 1.0).unwrap();
    assert!(body.is_manifold_solid());
    // the chamfer takes a triangle of 1/2 mm² around a circle through its centroid, r 5 - 1/3
    let exact = PI * 25.0 * 10.0 - PI * (5.0 - 1.0 / 3.0);
    let volume = body.volume(1e-8).unwrap();
    assert!(relative_error(volume, exact) < 3e-7, "{volume} against {exact}");
    drop(body);
    thread::bury();
}

/// `volume` integrates the volume alone, not every mass property: it keeps to its accuracy, against
/// the closed form and against the volume `mass_properties` integrates with everything else.
#[test]
fn volume_alone_within_its_accuracy() {
    thread::start();
    let mut torus = create_torus([5.0, -3.0, 2.0], 10.0, 3.0).unwrap();
    torus.rotate([0.0, 0.0, 0.0], [1.0, 1.0, 0.0], 30.0).unwrap();
    let mut ellipsoid = create_sphere([0.0, 0.0, 0.0], 4.0).unwrap();
    ellipsoid.turn_to_nurbs().unwrap();
    ellipsoid.scale([1.0, 2.0, 0.5]).unwrap();
    let cases = [(torus, 2.0 * PI * PI * 10.0 * 9.0), (ellipsoid, 4.0 / 3.0 * PI * 4.0 * 8.0 * 2.0)];
    for (body, exact) in &cases {
        for accuracy in [1e-4, 1e-6] {
            let volume = body.volume(accuracy).unwrap();
            let integrated = body.mass_properties(accuracy, 1.0, None).unwrap().volume;
            assert!(relative_error(volume, *exact) < 2.0 * accuracy, "{volume} against {exact} at {accuracy}");
            assert!(relative_error(volume, integrated) < 2.0 * accuracy, "{volume} against {integrated} at {accuracy}");
        }
    }
    drop(cases);
    thread::bury();
}

/// As above, for the rim of a hole through a plate.
#[test]
fn chamfered_hole_rim() {
    thread::start();
    let plate = create_box([-20.0, -20.0, 0.0], 40.0, 40.0, 10.0).unwrap();
    let hole = create_cylinder([0.0, 0.0, -1.0], 4.0, 12.0).unwrap();
    let mut body = boolean_difference(plate, hole).unwrap();
    let rim: Vec<EdgeHandle> = body
        .edges()
        .iter()
        .filter(|edge| edge.length(1e-8).unwrap() < 30.0)
        .map(|edge| edge.handle())
        .filter(|handle| edges_at_height(&body, 10.0).contains(handle))
        .collect();
    assert_eq!(rim.len(), 1);
    let d = 0.5;
    body.fillet_edges_per_edge(&rim, &[d], &[CrossSection::Linear], 1, 1.0).unwrap();
    assert!(body.is_manifold_solid());
    let exact = 40.0 * 40.0 * 10.0 - PI * 16.0 * 10.0 - 2.0 * PI * (4.0 + d / 3.0) * d * d / 2.0;
    let volume = body.volume(1e-8).unwrap();
    assert!(relative_error(volume, exact) < 2e-8, "{volume} against {exact}");
    drop(body);
    thread::bury();
}
