// SPDX-License-Identifier: Apache-2.0
//! Faces taken off, the faces around them extended over them: rounds removed
//! (`Brep::remove_fillet_faces`) and any faces deleted with the body healed over them
//! (`Brep::delete_faces`), the direct edits that undo a round, a chamfer or a boss.

use smlib::*;

fn volume(body: &Brep) -> f64 {
    body.volume(1e-6).unwrap()
}

/// The edges of `body` whose box lies between `low` and `high`.
fn edges_within(body: &Brep, low: Point, high: Point) -> Vec<EdgeHandle> {
    body.edges()
        .into_iter()
        .filter(|edge| {
            let (start, end) = edge.bounding_box(true).unwrap();
            (0..3).all(|axis| start[axis] >= low[axis] - 1e-6 && end[axis] <= high[axis] + 1e-6)
        })
        .map(|edge| edge.handle())
        .collect()
}

/// The faces of `body` that are not planes.
fn curved_faces(body: &Brep) -> Vec<FaceHandle> {
    body.faces().into_iter().filter(|face| !face.surface().is_planar()).map(|face| face.handle()).collect()
}

/// The faces of `body` whose box lies between `low` and `high`.
fn faces_within(body: &Brep, low: Point, high: Point) -> Vec<FaceHandle> {
    body.faces()
        .into_iter()
        .filter(|face| {
            let (start, end) = face.bounding_box(true).unwrap();
            (0..3).all(|axis| start[axis] >= low[axis] - 1e-6 && end[axis] <= high[axis] + 1e-6)
        })
        .map(|face| face.handle())
        .collect()
}

/// A 20 × 20 × 20 box with the edge along X at the top front rounded or chamfered by 3.
fn box_with_one_edge(cross_section: CrossSection) -> Brep {
    let mut body = create_box([0.0, 0.0, 0.0], 20.0, 20.0, 20.0).unwrap();
    let edge = edges_within(&body, [0.0, 0.0, 20.0], [20.0, 0.0, 20.0]);
    assert_eq!(edge.len(), 1);
    body.fillet_edges(&edge, 3.0, cross_section, 1, 1.0).unwrap();
    body
}

#[test]
fn a_round_taken_off_gives_the_sharp_edge_back() {
    thread::start();
    let mut body = box_with_one_edge(CrossSection::Circular);
    assert!(volume(&body) < 8_000.0 - 1.0);
    let round = curved_faces(&body);
    assert_eq!(round.len(), 1);
    let removed = body.remove_fillet_faces(&round).unwrap();
    assert_eq!(removed.len(), 1);
    assert!(body.is_manifold_solid());
    assert!((volume(&body) - 8_000.0).abs() < 1e-3);
    assert_eq!(body.faces().len(), 6);
}

/// Each face with its own number as its tag.
fn tag_faces(body: &Brep) {
    for (tag, face) in (0..).zip(body.faces()) {
        face.set_tag(tag).unwrap();
    }
}

#[test]
fn a_round_is_taken_off_a_body_whose_faces_have_tags() {
    thread::start();
    let mut removed = box_with_one_edge(CrossSection::Circular);
    tag_faces(&removed);
    let mut deleted = removed.copy().unwrap();
    let round = curved_faces(&removed);
    assert_eq!(removed.remove_fillet_faces(&round).unwrap().len(), 1);
    let round = curved_faces(&deleted);
    deleted.delete_faces(&round).unwrap();
    for body in [removed, deleted] {
        assert!(body.is_manifold_solid());
        assert!((volume(&body) - 8_000.0).abs() < 1e-3);
        let mut tags: Vec<_> = body.faces().iter().map(|face| face.tag().unwrap()).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), 6);
    }
}

#[test]
fn a_face_that_is_no_round_is_not_taken_off_as_one() {
    thread::start();
    let mut body = box_with_one_edge(CrossSection::Circular);
    let before = volume(&body);
    let side = faces_within(&body, [20.0, 0.0, 0.0], [20.0, 20.0, 20.0]);
    assert!(body.remove_fillet_faces(&side).is_err());
    assert!((volume(&body) - before).abs() < 1e-9);
}

#[test]
fn a_chamfer_deleted_gives_the_sharp_edge_back() {
    thread::start();
    let mut body = box_with_one_edge(CrossSection::Linear);
    assert!((volume(&body) - (8_000.0 - 4.5 * 20.0)).abs() < 1e-3);
    // the chamfer: the one face that is neither at x = 0 or 20 nor parallel to an axis plane
    let chamfer: Vec<FaceHandle> = body
        .faces()
        .into_iter()
        .filter(|face| {
            let (low, high) = face.bounding_box(true).unwrap();
            (high[1] - low[1]) > 1.0 && (high[2] - low[2]) > 1.0 && (high[0] - low[0]) > 1.0 && high[1] < 3.5
        })
        .map(|face| face.handle())
        .collect();
    assert_eq!(chamfer.len(), 1);
    body.delete_faces(&chamfer).unwrap();
    assert!(body.is_manifold_solid());
    assert!((volume(&body) - 8_000.0).abs() < 1e-3);
    assert_eq!(body.faces().len(), 6);
}

#[test]
fn a_boss_deleted_leaves_the_plate() {
    thread::start();
    let plate = create_box([0.0, 0.0, 0.0], 40.0, 40.0, 5.0).unwrap();
    let boss = create_box([10.0, 10.0, 5.0], 10.0, 10.0, 8.0).unwrap();
    let mut body = boolean_union(plate, boss).unwrap();
    let boss_faces = faces_within(&body, [10.0, 10.0, 5.0], [20.0, 20.0, 13.0]);
    // its four sides and its top; the plate's top is wider
    assert_eq!(boss_faces.len(), 5);
    body.delete_faces(&boss_faces).unwrap();
    assert!(body.is_manifold_solid());
    assert!((volume(&body) - 8_000.0).abs() < 1e-3);
    assert_eq!(body.faces().len(), 6);
}

#[test]
fn a_face_the_others_cannot_close_over_leaves_the_body_as_it_was() {
    thread::start();
    let mut body = create_box([0.0, 0.0, 0.0], 20.0, 20.0, 20.0).unwrap();
    // the top of a box: its sides run on upwards for ever
    let top = faces_within(&body, [0.0, 0.0, 20.0], [20.0, 20.0, 20.0]);
    assert_eq!(top.len(), 1);
    assert!(body.delete_faces(&top).is_err());
    assert!(body.is_manifold_solid());
    assert!((volume(&body) - 8_000.0).abs() < 1e-9);
}
