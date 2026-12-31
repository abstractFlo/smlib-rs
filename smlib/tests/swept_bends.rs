// SPDX-License-Identifier: Apache-2.0
//! A profile swept along a path with bends (`sweep_along_planar_path`): along an arc each wall is the
//! exact surface that a turn about the arc's axis makes, and the volume is Pappus', the profile's area
//! times the way of its centroid.

use smlib::*;
use std::f64::consts::{FRAC_PI_2, PI};

/// The bends' radius, at the profile's centroid: every profile here is symmetric about it.
const BEND: f64 = 14.0;

fn line(start: Point, end: Point) -> Curve {
    create_line_segment(start, end).unwrap()
}

/// A polygon in the xy plane, the plane the profile is given in.
fn polygon(corners: &[[f64; 2]]) -> Vec<Curve> {
    (0..corners.len())
        .map(|index| {
            let (from, to) = (corners[index], corners[(index + 1) % corners.len()]);
            line([from[0], from[1], 0.0], [to[0], to[1], 0.0])
        })
        .collect()
}

/// 10 x 16 with slanted corners: its sides are parallel, square and at a slant to a bend's axis.
fn chamfered_rectangle() -> (Vec<Curve>, f64) {
    let corners = [[-3.0, -8.0], [3.0, -8.0], [5.0, -6.0], [5.0, 6.0], [3.0, 8.0], [-3.0, 8.0], [-5.0, 6.0], [-5.0, -6.0]];
    (polygon(&corners), 10.0 * 16.0 - 4.0 * 2.0)
}

fn rectangle_area(width: f64, height: f64, corner: f64) -> f64 {
    width * height - (4.0 - PI) * corner * corner
}

/// 10 x 16 with corners of 3.
fn rounded_rectangle() -> (Vec<Curve>, f64) {
    let arc = |x: f64, y: f64, from: f64| create_arc([x, y, 0.0], 3.0, from, from + 90.0).unwrap();
    let curves = vec![
        line([-2.0, -8.0, 0.0], [2.0, -8.0, 0.0]),
        arc(2.0, -5.0, 270.0),
        line([5.0, -5.0, 0.0], [5.0, 5.0, 0.0]),
        arc(2.0, 5.0, 0.0),
        line([2.0, 8.0, 0.0], [-2.0, 8.0, 0.0]),
        arc(-2.0, 5.0, 90.0),
        line([-5.0, 5.0, 0.0], [-5.0, -5.0, 0.0]),
        arc(-2.0, -5.0, 180.0),
    ];
    (curves, rectangle_area(10.0, 16.0, 3.0))
}

/// The turn of `sweep_degrees` about `center` in the xz plane, from the angle `from` (counted from x
/// towards z), as one rational quadratic curve.
fn bend(center: [f64; 2], radius: f64, from: f64, sweep_degrees: f64) -> Curve {
    let spans = (sweep_degrees.abs() / 90.0).ceil() as usize;
    let half = (sweep_degrees / spans as f64 / 2.0).to_radians();
    let at = |angle: f64, distance: f64| [center[0] + distance * angle.cos(), 0.0, center[1] + distance * angle.sin()];
    let mut points = vec![at(from.to_radians(), radius)];
    let mut weights = vec![1.0];
    for span in 0..spans {
        let middle = from.to_radians() + half * (2 * span + 1) as f64;
        points.extend([at(middle, radius / half.cos()), at(middle + half, radius)]);
        weights.extend([half.cos(), 1.0]);
    }
    let knots: Vec<f64> = (0..=spans).map(|knot| knot as f64).collect();
    let mut multiplicities = vec![2; spans + 1];
    (multiplicities[0], multiplicities[spans]) = (3, 3);
    create_canonical_curve(&points, &knots, &multiplicities, Some(&weights), 2).unwrap()
}

/// Line, quarter bend, line, and the way along it.
fn one_bend() -> (Vec<Curve>, f64) {
    let path = vec![
        line([0.0, 0.0, 0.0], [0.0, 0.0, 16.0]),
        bend([BEND, 16.0], BEND, 180.0, -90.0),
        line([BEND, 0.0, 16.0 + BEND], [50.0, 0.0, 16.0 + BEND]),
    ];
    (path, 16.0 + FRAC_PI_2 * BEND + 36.0)
}

fn swept(profile: &[Curve], path: &[Curve]) -> Brep {
    let body = sweep_along_planar_path(profile, path, true, 3).unwrap();
    assert!(body.is_manifold_solid(), "not a solid");
    body
}

fn assert_volume(body: &Brep, expected: f64) {
    let volume = body.volume(1e-9).unwrap();
    assert!((volume - expected).abs() < 1e-8 * expected, "volume {volume}, expected {expected}");
}

/// No wall is an approximation: its surface has no more points along the path than a straight piece
/// (2) or a turn of up to three quarters (7), where the general sweep's have hundreds.
fn assert_no_approximation(body: &Brep, points_of_the_profile_curve: u32) {
    for face in body.faces() {
        let shape = face.surface().nurbs().unwrap();
        assert!(
            shape.count_u * shape.count_v <= 7 * points_of_the_profile_curve,
            "a wall of {} x {} points",
            shape.count_u,
            shape.count_v
        );
    }
}

/// The faces of a bend, those that reach into it from both of its straight neighbours' sides.
fn bent_faces(body: &Brep) -> Vec<Face<'_>> {
    body.faces()
        .into_iter()
        .filter(|face| face.bounding_box(true).map(|(low, high)| low[2] > 15.9 && high[0] < BEND + 0.1).unwrap())
        .collect()
}

#[test]
fn a_bend_makes_planes_cylinders_and_cones_of_straight_sides() {
    thread::start();
    let (profile, area) = chamfered_rectangle();
    let (path, way) = one_bend();
    let body = swept(&profile, &path);
    assert_volume(&body, area * way);
    assert_no_approximation(&body, 2);

    let (mut planes, mut cylinders, mut cones) = (0, 0, 0);
    for face in bent_faces(&body) {
        match face.surface().analytic() {
            Some(Analytic::Plane(_)) => planes += 1,
            Some(Analytic::Cone { slope, .. }) if slope.abs() < 1e-9 => cylinders += 1,
            Some(Analytic::Cone { .. }) => cones += 1,
            other => panic!("a straight side turned into {other:?}"),
        }
    }
    // the two sides square to the axis go on in the planes of the straight pieces
    assert_eq!((planes, cylinders, cones), (0, 2, 4));
    // both caps, those two sides, and the other six sides along each of the two straight pieces
    assert_eq!(body.faces().iter().filter(|face| face.surface().is_planar()).count(), 2 + 2 + 6 * 2);
    thread::bury();
}

#[test]
fn a_bend_makes_turned_surfaces_of_round_sides() {
    thread::start();
    let (rounded, rounded_area) = rounded_rectangle();
    let spline_through = [[4.0, 0.0, 0.0], [0.0, 5.0, 0.0], [-4.0, 0.0, 0.0], [0.0, -5.0, 0.0], [4.0, 0.0, 0.0]];
    let profiles: [(&str, Vec<Curve>, Option<f64>, u32, usize); 4] = [
        ("arcs", rounded, Some(rounded_area), 3, 6),
        ("circle", vec![create_circle([0.0; 3], 4.0).unwrap()], Some(PI * 16.0), 9, 1),
        ("ellipse", vec![create_ellipse([0.0; 3], 5.0, 3.0).unwrap()], Some(PI * 15.0), 9, 1),
        ("curve through points", vec![create_curve_interp(&spline_through, 0).unwrap()], None, 9, 1),
    ];
    for (name, profile, area, points_of_the_profile_curve, turned) in profiles {
        let (path, way) = one_bend();
        let body = swept(&profile, &path);
        if let Some(area) = area {
            assert_volume(&body, area * way);
        }
        assert_no_approximation(&body, points_of_the_profile_curve);
        // of the rounded rectangle the four arcs and the two sides parallel to the axis
        let revolved = bent_faces(&body).iter().filter(|face| face.surface().kind() == SurfaceKind::Revolution).count();
        assert_eq!(revolved, turned, "{name}");
    }
    thread::bury();
}

#[test]
fn a_sharp_bend_stays_planar() {
    thread::start();
    let (profile, area) = chamfered_rectangle();
    let path = [line([0.0, 0.0, 0.0], [0.0, 0.0, 30.0]), line([0.0, 0.0, 30.0], [50.0, 0.0, 30.0])];
    let body = swept(&profile, &path);
    assert_volume(&body, area * 80.0);
    assert!(body.faces().iter().all(|face| face.surface().is_planar()));
    thread::bury();
}

#[test]
fn bends_that_follow_each_other_are_exact() {
    thread::start();
    let (profile, area) = rounded_rectangle();
    let up = || line([0.0, 0.0, 0.0], [0.0, 0.0, 16.0]);
    let u_turn = [
        up(),
        bend([BEND, 16.0], BEND, 180.0, -90.0),
        bend([BEND, 16.0], BEND, 90.0, -90.0),
        line([28.0, 0.0, 16.0], [28.0, 0.0, 0.0]),
    ];
    let left_then_right = [
        up(),
        bend([BEND, 16.0], BEND, 180.0, -90.0),
        bend([BEND, 44.0], BEND, 270.0, 90.0),
        line([28.0, 0.0, 44.0], [28.0, 0.0, 60.0]),
    ];
    for (path, way) in [(u_turn, 32.0 + PI * BEND), (left_then_right, 32.0 + PI * BEND)] {
        let body = swept(&profile, &path);
        assert_volume(&body, area * way);
        assert_no_approximation(&body, 3);
    }
    thread::bury();
}

#[test]
fn a_closed_path_with_round_corners_is_exact() {
    thread::start();
    let (profile, area) = chamfered_rectangle();
    let flat = |from: [f64; 2], to: [f64; 2]| line([from[0], 0.0, from[1]], [to[0], 0.0, to[1]]);
    let path = [
        flat([0.0, 14.0], [0.0, 26.0]),
        bend([14.0, 26.0], BEND, 180.0, -90.0),
        flat([14.0, 40.0], [46.0, 40.0]),
        bend([46.0, 26.0], BEND, 90.0, -90.0),
        flat([60.0, 26.0], [60.0, 14.0]),
        bend([46.0, 14.0], BEND, 0.0, -90.0),
        flat([46.0, 0.0], [14.0, 0.0]),
        bend([14.0, 14.0], BEND, 270.0, -90.0),
    ];
    let body = swept(&profile, &path);
    assert_volume(&body, area * (2.0 * 12.0 + 2.0 * 32.0 + 2.0 * PI * BEND));
    assert_no_approximation(&body, 2);
    thread::bury();
}

/// A path of one arc alone, also one of more than half a turn.
#[test]
fn a_path_that_is_one_arc_is_exact() {
    thread::start();
    let (profile, area) = rounded_rectangle();
    for turn in [90.0f64, 270.0] {
        let body = swept(&profile, &[bend([BEND, 0.0], BEND, 180.0, -turn)]);
        assert_volume(&body, area * turn.to_radians() * BEND);
        assert_no_approximation(&body, 3);
    }
    thread::bury();
}

/// A quarter circle whose second span is a flatter conic with the same ends and tangents: every point
/// that `IsArc` samples lies on the circle, the path between them does not. The sweep follows the path.
#[test]
fn a_path_that_leaves_its_circle_between_samples_is_not_taken_for_an_arc() {
    thread::start();
    let (profile, _) = rounded_rectangle();
    let on = |degrees: f64, distance: f64| [BEND + distance * degrees.to_radians().cos(), 0.0, distance * degrees.to_radians().sin()];
    let (mut points, mut weights) = (vec![on(180.0, BEND)], vec![1.0]);
    for (from, to, flattening) in [(180.0, 165.0, 1.0), (165.0, 150.0, 0.8), (150.0, 90.0, 1.0)] {
        let half = f64::to_radians(from - to) / 2.0;
        points.extend([on((from + to) / 2.0, BEND / half.cos()), on(to, BEND)]);
        weights.extend([half.cos() * flattening, 1.0]);
    }
    // the knots keep the flatter span clear of the parameters 0, 1/7, 2/7 ... 1, 0.45 and 0.9
    let path = create_canonical_curve(&points, &[0.0, 0.17, 0.27, 1.0], &[3, 2, 2, 3], Some(&weights), 2).unwrap();
    let body = swept(&profile, &[path]);
    let most_points = body
        .faces()
        .iter()
        .map(|face| face.surface().nurbs().unwrap())
        .map(|shape| shape.count_u * shape.count_v)
        .max()
        .unwrap();
    assert!(most_points > 30, "walls of {most_points} points");
    thread::bury();
}

/// A turn of a profile that reaches past the bend's axis would be a body that runs through itself.
#[test]
fn a_bend_tighter_than_the_profile_is_refused() {
    thread::start();
    let (profile, _) = rounded_rectangle();
    let path = [line([0.0, 0.0, 0.0], [0.0, 0.0, 16.0]), bend([3.0, 16.0], 3.0, 180.0, -90.0), line([3.0, 0.0, 19.0], [30.0, 0.0, 19.0])];
    assert!(sweep_along_planar_path(&profile, &path, true, 3).is_err());
    thread::bury();
}

/// The walls of a rounded rectangle led round a bend were approximations, on which this shell failed.
#[test]
fn a_shell_of_a_rounded_profile_led_round_a_bend() {
    thread::start();
    let (profile, area) = rounded_rectangle();
    let (path, way) = one_bend();
    let body = swept(&profile, &path);
    let open: Vec<FaceHandle> = body.faces().iter().filter(|face| face.bounding_box(true).unwrap().0[0] > 49.9).map(|face| face.handle()).collect();
    let hollow = body.shell(-1.0, true, true, true, &open).unwrap();
    assert!(hollow.is_manifold_solid());
    // the room is the profile drawn in by the wall, led from 1 behind the closed end to the open one
    let walls = area * way - rectangle_area(8.0, 14.0, 2.0) * (way - 1.0);
    let volume = hollow.volume(1e-9).unwrap();
    assert!((volume - walls).abs() < 1e-6 * walls, "walls of {volume}, expected {walls}");
    thread::bury();
}
