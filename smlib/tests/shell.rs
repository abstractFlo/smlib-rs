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

/// Of a disc of the radius, what lies below a line at the distance above its centre.
fn disc_below(radius: f64, distance: f64) -> f64 {
    let beyond = radius * radius * (distance / radius).acos() - distance * (radius * radius - distance * distance).sqrt();
    PI * radius * radius - beyond
}

/// What a round takes off the rim of a hole, as far as that lies below a line at the distance above the hole's centre.
fn round_of_rim(hole: f64, round: f64, distance: f64) -> f64 {
    let steps = 100_000;
    let width = round / f64::from(steps);
    let rings = (0..steps).map(|step| {
        let from_wall = (f64::from(step) + 0.5) * width;
        let depth = round - (round * round - (round - from_wall).powi(2)).sqrt();
        let radius = hole + from_wall;
        let turn = 2.0 * PI - 2.0 * (distance / radius).min(1.0).acos();
        radius * turn * depth * width
    });
    rings.sum()
}

/// The plate of tests/shell/README.md without its disc, or the room in it: each face moved inwards by the wall, but for
/// the open one below. A wall thicker than the round of 0.8 leaves a sharp rim.
fn plate_moved_in(wall: f64) -> f64 {
    let (holes, notch) = ([1.9 + wall, 2.5 + wall], 1.9 + wall);
    let area = (60.0 - 2.0 * wall) * (40.0 - 2.0 * wall)
        - holes.map(|radius| PI * radius * radius).iter().sum::<f64>()
        - disc_below(notch, 1.0 - wall);
    let round = (0.8 - wall).max(0.0);
    area * (5.0 - wall) - round_of_rim(notch, round, 1.0 - wall) + PI * (2.5 - wall).powi(2) * 3.0
}

fn hollow_plate(wall: f64) -> smlib::Result<Brep> {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/shell/plate-with-a-post-and-a-notch.smb");
    let plate = Brep::read_from_file(file, false).unwrap();
    plate.shell(-wall, true, true, true, &faces_at(&plate, 0.0))
}

fn assert_plate_hollowed(hollowed: &Brep, wall: f64) {
    assert!(hollowed.is_manifold_solid(), "{wall}");
    let disc = PI * (2.5 * 2.5 * 2.0 - (2.5 - wall).powi(2) * (2.0 - 2.0 * wall));
    let expected = plate_moved_in(0.0) - plate_moved_in(wall) + disc;
    assert_close(hollowed.volume(1e-9).unwrap(), expected, &format!("a wall of {wall}"));
}

#[test]
fn a_plate_whose_walls_meet_on_a_curve_found_before() {
    thread::start();
    for wall in [0.44, 0.45, 0.46] {
        assert_plate_hollowed(&hollow_plate(wall).unwrap(), wall);
    }
}

#[test]
fn a_plate_whose_moved_edge_ends_on_the_seam_of_a_round_wall() {
    thread::start();
    for wall in [0.25, 0.3, 0.38, 0.55, 0.6, 0.67, 0.78] {
        assert_plate_hollowed(&hollow_plate(wall).unwrap(), wall);
    }
}

#[test]
fn a_plate_with_walls_thicker_than_its_round_is_hollowed_or_refused() {
    thread::start();
    for wall in [1.4, 1.41, 1.42, 1.43, 1.44, 1.45, 1.46] {
        if let Ok(hollowed) = hollow_plate(wall) {
            assert_plate_hollowed(&hollowed, wall);
        }
    }
}
