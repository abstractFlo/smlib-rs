// SPDX-License-Identifier: Apache-2.0
//! The closest point on an edge to a point from which every point of the edge is equally far, and the
//! parameters of the closest point on a surface.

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

/// The search for the closest point came out at v = -2.5e-32 for a point on the side v = 0, and the
/// surface has no normal outside its domain: SM_ERR_INVALID_INPUT for a point on the body's own edge.
#[test]
fn a_point_on_a_side_of_a_surface_stays_in_its_domain() {
    thread::start();
    #[rustfmt::skip]
    let sections: [[Point; 5]; 4] = [
        [[44.34532052661321, 0.0, 0.0], [43.5844920095323, 3.274979791778968, 0.0], [42.121136842249406, 6.36598720151665, 0.0], [42.365536766951266, 9.696427911586358, 0.0], [41.22352128913702, 12.751929471284106, 0.0]],
        [[39.87495603560714, 12.334769353403324, 20.0], [38.78696935348116, 15.267581937143245, 20.0], [36.99243281488211, 17.869382060709743, 20.0], [36.36024827128037, 21.06058599575276, 20.0], [33.72751323622211, 23.074233258731173, 20.0]],
        [[37.59385446534861, 25.719339607185674, 40.0], [35.972528154698445, 28.793308791699367, 40.0], [33.52867757890073, 31.235197339110112, 40.0], [30.543854492043124, 33.06416662861271, 40.0], [28.394779845634876, 35.78191515800953, 40.0]],
        [[26.274352593122714, 33.109841331038645, 60.0], [23.554683767957584, 34.74227748106639, 60.0], [20.90959589308272, 36.452018645972316, 60.0], [18.69750828033649, 39.12586876716311, 60.0], [15.689553814583213, 40.35591129461838, 60.0]],
    ];
    let curves: Vec<Curve> = sections.iter().map(|points| create_canonical_curve(points, &[0.0, 1.0], &[5, 5], None, 4).unwrap()).collect();
    let body = skin(&[1; 4], &curves, 3, false).unwrap();
    let faces = body.faces();
    let surface = faces[0].surface();
    let (low, high) = surface.uv_domain();
    for edge in body.edges() {
        let (start, end) = edge.parameter_range().unwrap();
        for share in [0.1, 0.25, 0.5, 0.7] {
            let point = edge.point_at(start + share * (end - start)).unwrap();
            let (closest, parameters, distance) = surface.closest_point(point).unwrap();
            let [u, v] = parameters.unwrap();
            assert!(low[0] <= u && u <= high[0] && low[1] <= v && v <= high[1], "{u:e}, {v:e} outside {low:?}..{high:?}");
            assert!(distance < 1e-9, "distance {distance}");
            assert!((0..3).all(|axis| (closest[axis] - point[axis]).abs() < 1e-9), "{closest:?}, {point:?} expected");
            surface.normal(u, v).unwrap();
        }
    }
    drop(body);
    thread::bury();
}

/// A point on a side of a surface's domain came out beyond it by a rounding, and the surface could
/// not be evaluated there (tessellation/README.md).
#[test]
fn a_surface_can_be_evaluated_at_its_closest_point() {
    thread::start();
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/tessellation/wave-side-closest-point.smb");
    let body = Brep::read_from_file(path.to_str().unwrap(), false).unwrap();
    let surface = body.faces()[0].surface();
    let target = [-34.19770184947793, 18.125611147065683, 0.0];
    let (closest, parameters, distance) = surface.closest_point(target).unwrap();
    let [u, v] = parameters.unwrap();
    let (low, high) = surface.uv_domain();
    assert!((low[0]..=high[0]).contains(&u) && (low[1]..=high[1]).contains(&v), "({u:e}, {v:e}) outside {low:?}..{high:?}");
    assert!(distance < 1e-6, "the point lies on the surface, not {distance} off it");
    let evaluated = surface.derivatives(u, v).unwrap().0;
    assert!((0..3).all(|axis| (evaluated[axis] - closest[axis]).abs() < 1e-9), "{evaluated:?} is not {closest:?}");
    drop(body);
    thread::bury();
}
