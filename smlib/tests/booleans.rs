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

fn cube(origin: Point, size: f64) -> Brep {
    create_box(origin, size, size, size).unwrap()
}

/// A box of 10 with a cavity of 6 inside it.
fn hollow_box() -> Brep {
    boolean_difference(cube([0.0; 3], 10.0), cube([2.0; 3], 6.0)).unwrap()
}

/// A union that fills a cavity exactly is solid throughout, whichever operand comes first: with
/// the hollow body first, its material region was deleted with the faces between it and the void.
#[test]
fn union_filling_a_cavity() {
    thread::start();
    let with_other_box = || boolean_union(hollow_box(), cube([20.0, 0.0, 0.0], 10.0)).unwrap();
    let cases: [(&str, Brep, Brep, f64, (i64, i64)); 4] = [
        ("hollow box with its core", hollow_box(), cube([2.0; 3], 6.0), 1000.0, (1, 0)),
        ("core with the hollow box", cube([2.0; 3], 6.0), hollow_box(), 1000.0, (1, 0)),
        ("hollow and other box with the core", with_other_box(), cube([2.0; 3], 6.0), 2000.0, (2, 0)),
        ("core with the hollow and other box", cube([2.0; 3], 6.0), with_other_box(), 2000.0, (2, 0)),
    ];
    for (name, first, second, expected, census) in cases {
        let union = boolean_union(first, second).unwrap();
        assert_eq!(union.material_census().unwrap(), census, "{name}");
        let got = volume(&union);
        assert!((got - expected).abs() < 1e-6 * expected, "{name}: volume {got}, expected {expected}");
    }
    thread::bury();
}

/// Solids whose boxes lie apart unite without a boolean into one body that holds each of them
/// whole, by two and by a list, a hollow one with its cavity; solids that touch still go through
/// the boolean and become one.
#[test]
fn union_of_solids_apart() {
    thread::start();
    let pair = boolean_union(cube([0.0; 3], 10.0), cube([20.0, 0.0, 0.0], 10.0)).unwrap();
    assert!(pair.is_manifold_solid());
    assert_eq!((pair.material_census().unwrap(), pair.face_count()), ((2, 0), 12));
    assert!((volume(&pair) - 2000.0).abs() < 1e-6 * 2000.0, "pair volume {}", volume(&pair));

    let row: Vec<Brep> = (0..5).map(|index| cube([15.0 * index as f64, 0.0, 0.0], 10.0)).collect();
    let row = merge_breps(row, BooleanOp::Union).map_err(|(error, _)| error).unwrap();
    assert!(row.is_manifold_solid());
    assert_eq!((row.material_census().unwrap(), row.face_count()), ((5, 0), 30));
    assert!((volume(&row) - 5000.0).abs() < 1e-6 * 5000.0, "row volume {}", volume(&row));

    let hollow = boolean_union(hollow_box(), cube([20.0, 0.0, 0.0], 10.0)).unwrap();
    assert_eq!(hollow.material_census().unwrap(), (2, 1));
    assert!((volume(&hollow) - 1784.0).abs() < 1e-6 * 1784.0, "hollow volume {}", volume(&hollow));

    let touching = boolean_union(cube([0.0; 3], 10.0), cube([10.0, 0.0, 0.0], 10.0)).unwrap();
    assert_eq!(touching.material_census().unwrap(), (1, 0));
    assert!((volume(&touching) - 2000.0).abs() < 1e-6 * 2000.0, "touching volume {}", volume(&touching));
    thread::bury();
}

/// A block with a round recess in its front, cut by a rod of radius 2 along x from `from` to `to`.
/// The wall of the recess is at y 3 at x 7 and at x 13, where the rod's side is at y 3 as well when
/// `aside` is 0: a rod that ends there touches the wall in one point of its rim.
fn recess_cut_by_a_rod(from: f64, to: f64, aside: f64) -> Brep {
    let block = create_box([0.0; 3], 20.0, 15.0, 10.0).unwrap();
    let recess = create_cylinder([10.0, -1.0, 2.0], 5.0, 14.0).unwrap();
    let mut rod = create_cylinder([0.0; 3], 2.0, to - from).unwrap();
    rod.transform([from, 5.0 + aside, 5.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
    boolean_difference(boolean_difference(block, recess).unwrap(), rod).unwrap()
}

/// The curve in which the rod's side meets the wall closes and touches the rod's rim in one point.
/// Tracing it from there, SMLib did not notice that it was back and went on for 5000 points: the
/// body came out 63 too large with the rod on to x 16, and from x 7 to x 13 (touching at both
/// ends) SMLib crashed. With the rod a hair aside, the start lies a hair beside the curve.
#[test]
fn rod_ending_where_it_touches_a_round_wall() {
    thread::start();
    for aside in [0.0, 1e-9, 1e-6] {
        for (from, to) in [(7.0, 16.0), (7.0, 13.0), (4.0, 13.0)] {
            let cut = recess_cut_by_a_rod(from, to, aside);
            assert!(cut.is_manifold_solid(), "{from}..{to}, {aside} aside");
            // shorter and longer by a hair, the rod touches nothing and the result was always right
            let hair = 1e-3;
            let shorter = volume(&recess_cut_by_a_rod(from + hair, to - hair, aside));
            let longer = volume(&recess_cut_by_a_rod(from - hair, to + hair, aside));
            let (got, expected) = (volume(&cut), (shorter + longer) / 2.0);
            assert!((got - expected).abs() < 1e-3, "{from}..{to}, {aside} aside: volume {got}, expected {expected}");
        }
    }
    thread::bury();
}

/// A hole from below ends under a block and touches the block's side from inside: the ceiling it leaves there is a
/// face of its own. Taken for a part of the plate's top, it left a body of the right volume with a face missing.
#[test]
fn hole_ending_under_a_block_whose_side_it_touches() {
    thread::start();
    let plate = create_box([0.0; 3], 60.0, 40.0, 5.0).unwrap();
    let block = create_box([9.5, 16.0, 5.0], 5.0, 16.0, 3.0).unwrap();
    let hole = create_cylinder([12.0, 30.0, 0.0], 2.0, 5.0).unwrap();
    let body = boolean_difference(boolean_union(plate, block).unwrap(), hole).unwrap();
    assert!(body.is_manifold_solid());
    let ceiling = std::f64::consts::PI * 4.0;
    assert!((volume(&body) - (12240.0 - 5.0 * ceiling)).abs() < 1e-4, "volume {}", volume(&body));
    let level = |face: &Face| {
        let (low, high) = face.bounding_box(true).unwrap();
        (low[2] - 5.0).abs() < 1e-6 && (high[2] - 5.0).abs() < 1e-6
    };
    let mut areas: Vec<f64> = body.faces().iter().filter(|face| level(face)).map(|face| face.area(1e-9).unwrap()).collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 2, "the faces at the plate's top: {areas:?}");
    assert!((areas[0] - ceiling).abs() < 1e-4 && (areas[1] - 2320.0).abs() < 1e-4, "{areas:?}");
    // the plate's 6, the block's 5, the hole's wall and ceiling
    assert_eq!(body.face_count(), 13);
    thread::bury();
}

/// A rod put back into a hole of its own size, a hair beside its middle. With "outside a hole's loop" taken for "in the
/// face" in booleans too, as it is where rounds are merged, the rod was gone.
#[test]
fn rod_a_hair_beside_the_middle_of_its_hole() {
    thread::start();
    let plate = create_box([0.0; 3], 40.0, 20.0, 5.0).unwrap();
    let drilled = boolean_difference(plate, create_cylinder([20.0, 10.0, -1.0], 1.0, 7.0).unwrap()).unwrap();
    let body = boolean_union(drilled, create_cylinder([20.0, 10.0001, -1.0], 1.0, 7.0).unwrap()).unwrap();
    assert!(body.is_manifold_solid());
    let expected = 4000.0 + 2.0 * std::f64::consts::PI;
    assert!((volume(&body) - expected).abs() < 2e-3, "volume {}, expected {expected}", volume(&body));
    thread::bury();
}
