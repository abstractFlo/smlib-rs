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

/// `volume` keeps to its accuracy, against the closed form and against the volume
/// `mass_properties` integrates.
#[test]
fn volume_within_its_accuracy() {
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

/// A whole sphere's volume at 1e-8 and finer failed with an error until usd-brep 1.1.0.
#[test]
fn sphere_volume_at_fine_accuracies() {
    thread::start();
    let sphere = create_sphere([0.0, 0.0, 0.0], 10.0).unwrap();
    let exact = 4000.0 / 3.0 * PI;
    for accuracy in [1e-8, 1e-9] {
        let volume = sphere.volume(accuracy).unwrap();
        assert!(relative_error(volume, exact) < 3.0 * accuracy, "{volume} against {exact} at {accuracy}");
    }
    drop(sphere);
    thread::bury();
}

/// The two sides of a thin wall cancel in the volume. usd-brep 1.1.0 keeps each face's share to the
/// accuracy and not their sum: at 1e-7 these bodies were 3.4e-6, 2.1e-5 and 8.1e-7 off.
#[test]
fn thin_walls_keep_the_accuracy() {
    thread::start();
    let ball = boolean_difference(create_sphere([0.0; 3], 50.0).unwrap(), create_sphere([0.0; 3], 49.0).unwrap()).unwrap();
    let tube = boolean_difference(create_cylinder([0.0; 3], 50.0, 100.0).unwrap(), create_cylinder([0.0, 0.0, -1.0], 49.9, 102.0).unwrap()).unwrap();
    let ring = boolean_difference(create_torus([0.0; 3], 40.0, 10.0).unwrap(), create_torus([0.0; 3], 40.0, 9.9).unwrap()).unwrap();
    let cases = [
        (ball, 4.0 / 3.0 * PI * (50.0f64.powi(3) - 49.0f64.powi(3))),
        (tube, PI * 100.0 * (50.0f64.powi(2) - 49.9f64.powi(2))),
        (ring, 2.0 * PI * PI * 40.0 * (10.0f64.powi(2) - 9.9f64.powi(2))),
    ];
    for (mut body, exact) in cases {
        body.rotate([0.0; 3], [1.0, 1.0, 0.3], 33.0).unwrap();
        let volume = body.volume(1e-7).unwrap();
        assert!(relative_error(volume, exact) < 3e-7, "{volume} against {exact}, {:e} off", relative_error(volume, exact));
    }
    thread::bury();
}

/// The b-spline of a circle has a kink at each quarter, and the integration stepped across it without
/// seeing its error: a torus was 1.7e-4 off at 1e-4 and 1.8e-6 at 1e-6. Finer than 1e-9 it failed on
/// some faces, and a hollow sphere of radius 50 with a 1 mm wall stayed 9.4e-9 off at 1e-9.
#[test]
fn quarters_of_a_circle_keep_the_accuracy() {
    thread::start();
    let torus = create_torus([0.0; 3], 10.0, 3.0).unwrap();
    let exact = 2.0 * PI * PI * 10.0 * 9.0;
    for accuracy in [1e-4, 1e-6] {
        let error = relative_error(torus.volume(accuracy).unwrap(), exact);
        assert!(error < 0.2 * accuracy, "{error:e} off at {accuracy:e}");
    }
    let ball = boolean_difference(create_sphere([0.0; 3], 50.0).unwrap(), create_sphere([0.0; 3], 49.0).unwrap()).unwrap();
    let error = relative_error(ball.volume(1e-9).unwrap(), 4.0 / 3.0 * PI * (50.0f64.powi(3) - 49.0f64.powi(3)));
    assert!(error < 1e-9, "{error:e} off at 1e-9");
    drop((torus, ball));
    thread::bury();
}

/// Without an origin, the moments are about the centroid: shifted there from one integration, they
/// are those of a second integration about the centroid, and the closed forms.
#[test]
fn mass_properties_about_the_centroid() {
    thread::start();
    let density = 2.5;
    let cylinder = create_cylinder([100.0, -40.0, 7.0], 5.0, 10.0).unwrap();
    let mass = density * PI * 25.0 * 10.0;
    let properties = cylinder.mass_properties(1e-8, density, None).unwrap();
    assert!(relative_error(properties.mass, mass) < 1e-8);
    let centroid = [100.0, -40.0, 12.0];
    for axis in 0..3 {
        assert!((properties.centroid[axis] - centroid[axis]).abs() < 1e-6, "centroid {:?}", properties.centroid);
    }
    let across = mass * (3.0 * 25.0 + 100.0) / 12.0;
    let along = mass * 25.0 / 2.0;
    for (moment, exact) in properties.moments_of_inertia.iter().zip([across, across, along]) {
        assert!(relative_error(*moment, exact) < 1e-7, "moments {:?}", properties.moments_of_inertia);
    }
    for product in properties.products_of_inertia {
        assert!(product.abs() < 1e-7 * along, "products {:?}", properties.products_of_inertia);
    }

    let mut torus = create_torus([5.0, -3.0, 2.0], 10.0, 3.0).unwrap();
    torus.rotate([0.0, 0.0, 0.0], [1.0, 1.0, 0.0], 30.0).unwrap();
    for accuracy in [1e-4, 1e-6] {
        let shifted = torus.mass_properties(accuracy, density, None).unwrap();
        let again = torus.mass_properties(accuracy, density, Some(shifted.centroid)).unwrap();
        let scale = shifted.moments_of_inertia.iter().fold(0.0f64, |largest, moment| largest.max(moment.abs()));
        for axis in 0..3 {
            assert!((shifted.moments_of_inertia[axis] - again.moments_of_inertia[axis]).abs() < 1e-12 * scale);
            assert!((shifted.products_of_inertia[axis] - again.products_of_inertia[axis]).abs() < 1e-12 * scale);
        }
        assert_eq!(shifted.volume, again.volume);
    }
    drop((cylinder, torus));
    thread::bury();
}

/// The end faces of a ring revolved part of a turn are trimmed by arcs wider than 90 degrees, whose
/// middle control point lies outside the face: their UV trim curves were fitted instead of exact, and
/// the volume at 120 degrees was 2.6e-6 off whatever accuracy was asked.
#[test]
fn partial_revolve() {
    thread::start();
    let corners = [[2.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 3.0], [2.0, 0.0, 3.0]];
    for angle in [90.0, 120.0, 180.0, 300.0] {
        let profile: Vec<Curve> = (0..4).map(|k| create_line_segment(corners[k], corners[(k + 1) % 4]).unwrap()).collect();
        let ring = rotational_sweep(&profile, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], angle, true).unwrap();
        assert!(ring.is_manifold_solid());
        let exact = PI * 12.0 * 3.0 * angle / 360.0;
        let volume = ring.mass_properties(1e-9, 1.0, None).unwrap().volume;
        assert!(relative_error(volume, exact) < 1e-8, "{angle} degrees: {volume} against {exact}");
    }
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

/// Between a cylinder's faces and any level lie the prisms under its two ends, and beside its upright wall nothing; the
/// faces have the whole volume together however it is turned.
#[test]
fn volume_by_faces() {
    thread::start();
    let (radius, height, foot) = (3.0, 8.0, 5.0);
    let mut body = create_cylinder([1.0, 2.0, foot], radius, height).unwrap();
    let disc = PI * radius * radius;
    let shares = |body: &Brep, level: f64| {
        let mut shares: Vec<f64> = body.faces().iter().map(|face| face.volume_above(level, 1e-8).unwrap()).collect();
        shares.sort_by(f64::total_cmp);
        shares
    };
    for (level, exact) in [(foot, [0.0, 0.0, disc * height]), (90.0, [disc * (foot + height - 90.0), 0.0, disc * (90.0 - foot)])] {
        for (share, exact) in shares(&body, level).iter().zip(exact) {
            assert!((share - exact).abs() < 1e-6 * disc * height, "above {level}: {share} against {exact}");
        }
    }
    body.rotate([0.0, 0.0, 0.0], [1.0, 2.0, 0.5], 40.0).unwrap();
    let turned = shares(&body, -3.0);
    assert!(turned.iter().all(|share| share.abs() > 1.0));
    assert!(relative_error(turned.iter().sum(), disc * height) < 1e-6);
    drop(body);
    thread::bury();
}
