// SPDX-License-Identifier: Apache-2.0
//! Bodies hollowed (`Brep::shell`): where planar faces meet, the extended planes stay planes and
//! meet in lines, and rounds keep their trim curves; the walls come out where the formulas put
//! them.

use smlib::*;

const PI: f64 = std::f64::consts::PI;

/// The faces lying at the height `top`, the ones left open.
fn faces_at(body: &Brep, top: f64) -> Vec<FaceHandle> {
    body.faces()
        .into_iter()
        .filter(|face| {
            let (low, high) = face.bounding_box(false).unwrap();
            (low[2] - top).abs() < 1e-3 && (high[2] - top).abs() < 1e-3
        })
        .map(|face| face.handle())
        .collect()
}

fn assert_close(found: f64, expected: f64, what: &str) {
    assert!((found - expected).abs() < 1e-6 * expected, "{what}: {found}, expected {expected}");
}

#[test]
fn a_box_hollowed_open_at_the_top() {
    thread::start();
    let body = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 30.0).unwrap();
    let open = faces_at(&body, 30.0);
    assert_eq!(open.len(), 1);
    let cup = body.shell(-2.0, true, true, true, &open).unwrap();
    assert!(cup.is_manifold_solid());
    assert_eq!(cup.face_count(), 11);
    assert_eq!(cup.edges().len(), 24);
    assert_close(cup.volume(1e-9).unwrap(), 80.0 * 50.0 * 30.0 - 76.0 * 46.0 * 28.0, "volume");
}

#[test]
fn a_box_with_rounded_upright_edges_hollowed() {
    thread::start();
    let mut body = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 30.0).unwrap();
    let upright: Vec<EdgeHandle> = body
        .edges()
        .iter()
        .filter(|edge| {
            let start = edge.start_vertex().and_then(|vertex| vertex.point().ok()).unwrap();
            let end = edge.end_vertex().and_then(|vertex| vertex.point().ok()).unwrap();
            (start[0] - end[0]).abs() < 1e-9 && (start[1] - end[1]).abs() < 1e-9
        })
        .map(|edge| edge.handle())
        .collect();
    body.fillet_edges(&upright, 8.0, CrossSection::Circular, 1, 1.0).unwrap();
    let cup = body.shell(-2.0, true, true, true, &faces_at(&body, 30.0)).unwrap();
    assert!(cup.is_manifold_solid());
    assert_eq!(cup.face_count(), 19);
    // the wall follows the rounds: radius 8 outside, 6 inside
    let rounded_rectangle = |width: f64, depth: f64, radius: f64| width * depth - (4.0 - PI) * radius * radius;
    let expected = rounded_rectangle(80.0, 50.0, 8.0) * 30.0 - rounded_rectangle(76.0, 46.0, 6.0) * 28.0;
    assert_close(cup.volume(1e-9).unwrap(), expected, "volume");
}

#[test]
fn a_box_rounded_on_every_edge_hollowed() {
    thread::start();
    let mut body = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 30.0).unwrap();
    let all: Vec<EdgeHandle> = body.edges().iter().map(|edge| edge.handle()).collect();
    body.fillet_edges(&all, 5.0, CrossSection::Circular, 1, 1.0).unwrap();
    let solid = body.volume(1e-9).unwrap();
    let cup = body.shell(-2.0, true, true, true, &faces_at(&body, 30.0)).unwrap();
    assert!(cup.is_manifold_solid());
    assert_eq!(cup.face_count(), 54);
    assert_eq!(cup.edges().len(), 100);
    assert!(cup.faces().iter().all(|face| face.surface().analytic().is_some()));
    let volume = cup.volume(1e-9).unwrap();
    assert!(volume > 0.0 && volume < solid, "volume {volume} of a cup cut from {solid}");
}

#[test]
fn a_cylinder_hollowed_open_at_the_top() {
    thread::start();
    let body = create_cylinder([0.0, 0.0, 0.0], 20.0, 40.0).unwrap();
    let cup = body.shell(-2.0, true, true, true, &faces_at(&body, 40.0)).unwrap();
    assert!(cup.is_manifold_solid());
    assert_eq!(cup.face_count(), 5);
    assert_eq!(cup.edges().len(), 6);
    assert_close(cup.volume(1e-9).unwrap(), PI * (20.0 * 20.0 * 40.0 - 18.0 * 18.0 * 38.0), "volume");
}
