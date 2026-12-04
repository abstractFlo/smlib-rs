// SPDX-License-Identifier: Apache-2.0
//! The closest point on an edge to a point from which every point of the edge is equally far.

use smlib::*;

const RADIUS: f64 = 35.0;

/// A face swept 10 up from a cubic b-spline that runs 6° round the z axis at RADIUS, the way a
/// body skinned through points carries an arc: not a rational circle, so SMLib does not take it
/// for one.
fn arc_band() -> Brep {
    let (start, end) = (-100f64.to_radians(), -94f64.to_radians());
    let reach = 4.0 / 3.0 * ((end - start) / 4.0).tan() * RADIUS;
    let at = |angle: f64| [RADIUS * angle.cos(), RADIUS * angle.sin(), 0.0];
    let along = |angle: f64| [-angle.sin(), angle.cos(), 0.0];
    let (first, last) = (at(start), at(end));
    let points = [
        first,
        [first[0] + reach * along(start)[0], first[1] + reach * along(start)[1], 0.0],
        [last[0] - reach * along(end)[0], last[1] - reach * along(end)[1], 0.0],
        last,
    ];
    let arc = create_canonical_curve(&points, &[0.0, 1.0], &[4, 4], None, 3).unwrap();
    linear_sweep(&[arc], [0.0, 0.0, 1.0], 10.0, false).unwrap()
}

#[test]
fn every_point_of_an_arc_is_closest_to_a_point_on_its_axis() {
    thread::start();
    let body = arc_band();
    let mut arcs = 0;
    for edge in body.edges() {
        let (start, end) = edge.parameter_range().unwrap();
        let (first, last) = (edge.point_at(start).unwrap(), edge.point_at(end).unwrap());
        if (first[2] - last[2]).abs() > 1e-9 {
            continue;
        }
        arcs += 1;
        let height = first[2];
        for axis_point in [[0.0, 0.0, height], [0.0, 0.0, height - 70.0]] {
            let (closest, parameter, distance) = edge.closest_point(axis_point).unwrap_or_else(|error| panic!("{axis_point:?}: {error:?}"));
            let expected = (RADIUS * RADIUS + (height - axis_point[2]).powi(2)).sqrt();
            assert!((distance - expected).abs() < 1e-6, "distance {distance}, {expected} expected");
            assert!(parameter >= start && parameter <= end, "parameter {parameter} outside {start}..{end}");
            let on_edge = edge.point_at(parameter).unwrap();
            assert!((0..3).all(|axis| (on_edge[axis] - closest[axis]).abs() < 1e-9), "{closest:?} is not the point at {parameter}");
        }
        // a point off the axis still finds the one nearest point
        let (_, _, distance) = edge.closest_point([first[0] * 2.0, first[1] * 2.0, height]).unwrap();
        assert!((distance - RADIUS).abs() < 1e-6, "distance {distance}");
    }
    assert_eq!(arcs, 2, "the band's bottom and top arcs");
    drop(body);
    thread::bury();
}
