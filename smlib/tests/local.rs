// SPDX-License-Identifier: Apache-2.0
//! Faces given new surfaces, their neighbours following (`Brep::replace_faces`, SmBrep::LocalOperation):
//! the direct edits of a CAD program, a face pushed or pulled, a hole made wider or moved.

use smlib::*;

const PI: f64 = std::f64::consts::PI;

fn volume(body: &Brep) -> f64 {
    body.volume(1e-6).unwrap()
}

/// The face whose outward normal at the middle of its domain is nearest `direction`, among the
/// flat ones (`flat`) or the curved ones.
fn face_facing(body: &Brep, direction: Vector, flat: bool) -> FaceHandle {
    if !flat {
        return body.faces().into_iter().find(|face| !face.surface().is_planar()).expect("a curved face").handle();
    }
    let mut best = None;
    for face in body.faces() {
        if face.surface().is_planar() != flat {
            continue;
        }
        let (u, v) = face.uv_domain();
        let normal = face.outward_normal_at_uv((u[0] + u[1]) / 2.0, (v[0] + v[1]) / 2.0).unwrap();
        let along = normal[0] * direction[0] + normal[1] * direction[1] + normal[2] * direction[2];
        if best.as_ref().is_none_or(|(score, _)| along > *score) {
            best = Some((along, face.handle()));
        }
    }
    best.expect("a face").1
}

fn plate_with_hole(radius: f64) -> Brep {
    let plate = create_box([0.0, 0.0, 0.0], 40.0, 40.0, 10.0).unwrap();
    let pin = create_cylinder([20.0, 20.0, -1.0], radius, 12.0).unwrap();
    boolean_difference(plate, pin).unwrap()
}

#[test]
fn a_top_face_pulled_out() {
    thread::start();
    let mut body = create_box([0.0, 0.0, 0.0], 20.0, 20.0, 20.0).unwrap();
    let top = face_facing(&body, [0.0, 0.0, 1.0], true);
    body.replace_faces(&[top], 5.0, [0.0; 3]).unwrap();
    assert!(body.is_manifold_solid());
    assert!((volume(&body) - 10_000.0).abs() < 1e-3);
    assert_eq!(body.faces().len(), 6);
}

#[test]
fn a_side_face_pushed_in() {
    thread::start();
    let mut body = create_box([0.0, 0.0, 0.0], 20.0, 20.0, 20.0).unwrap();
    let side = face_facing(&body, [1.0, 0.0, 0.0], true);
    body.replace_faces(&[side], -4.0, [0.0; 3]).unwrap();
    assert!((volume(&body) - 6_400.0).abs() < 1e-3);
}

#[test]
fn a_hole_made_wider() {
    thread::start();
    let mut body = plate_with_hole(3.0);
    let hole = face_facing(&body, [0.0, 0.0, 1.0], false);
    // out of the body is into the hole: a negative distance widens it
    body.replace_faces(&[hole], -1.0, [0.0; 3]).unwrap();
    let expected = 40.0 * 40.0 * 10.0 - PI * 16.0 * 10.0;
    assert!(body.is_manifold_solid());
    assert!((volume(&body) - expected).abs() < 1e-2);
}

#[test]
fn a_hole_moved() {
    thread::start();
    let mut body = plate_with_hole(3.0);
    let hole = face_facing(&body, [0.0, 0.0, 1.0], false);
    body.replace_faces(&[hole], 0.0, [5.0, 0.0, 0.0]).unwrap();
    let expected = 40.0 * 40.0 * 10.0 - PI * 9.0 * 10.0;
    assert!((volume(&body) - expected).abs() < 1e-2);
    let moved = body.faces().into_iter().find(|face| !face.surface().is_planar()).unwrap();
    let (low, high) = moved.bounding_box(true).unwrap();
    assert!(((low[0] + high[0]) / 2.0 - 25.0).abs() < 1e-3, "the hole's middle is at x {}", (low[0] + high[0]) / 2.0);
}

#[test]
fn a_round_body_made_thicker() {
    thread::start();
    let mut body = create_cylinder([0.0, 0.0, 0.0], 10.0, 20.0).unwrap();
    let side = face_facing(&body, [1.0, 0.0, 0.0], false);
    body.replace_faces(&[side], 2.0, [0.0; 3]).unwrap();
    let expected = PI * 144.0 * 20.0;
    assert!((volume(&body) - expected).abs() < 1e-2);
}

#[test]
fn a_face_beside_a_round_pulled_out() {
    thread::start();
    let mut body = create_box([0.0, 0.0, 0.0], 20.0, 20.0, 20.0).unwrap();
    let top_edges: Vec<EdgeHandle> = body
        .edges()
        .into_iter()
        .filter(|edge| {
            let (low, high) = edge.bounding_box(true).unwrap();
            low[2] > 19.9 && high[2] > 19.9
        })
        .map(|edge| edge.handle())
        .collect();
    body.fillet_edges(&top_edges, 2.0, CrossSection::Circular, 1, 0.5).unwrap();
    let side = face_facing(&body, [1.0, 0.0, 0.0], true);
    // the rounds beside the face would have to change their radius to follow it: SMLib answers
    // success and leaves a body that is not closed, which only a check afterwards shows
    body.replace_faces(&[side], 3.0, [0.0; 3]).unwrap();
    assert!(!body.is_manifold_solid());
}
