// SPDX-License-Identifier: Apache-2.0
//! Inputs SMLib once refused to round (see fillets/README.md). Each must give a closed solid.

use serde_json::Value;
use smlib::{boolean_difference, create_cylinder, thread, Brep, CrossSection, EdgeHandle};
use std::path::PathBuf;

fn run_case(name: &str) {
    thread::start();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fillets");
    let body_file = folder.join(format!("{name}.smb"));
    let case: Value = serde_json::from_str(&std::fs::read_to_string(folder.join(format!("{name}.json"))).unwrap()).unwrap();
    let mut body = Brep::read_from_file(body_file.to_str().unwrap(), false).unwrap();
    let faces_before = body.face_count();
    let volume_before = body.volume(1e-6).unwrap();
    let every: Vec<EdgeHandle> = body.edges().iter().map(|edge| edge.handle()).collect();
    let edges: Vec<EdgeHandle> = case["edges"].as_array().unwrap().iter().map(|index| every[index.as_u64().unwrap() as usize]).collect();
    let radius = case["radius"].as_f64().unwrap();
    let outcome = match case["op"].as_str() {
        Some("fillet_rolled") => body.fillet_edges_rolled(&edges, radius, CrossSection::Circular, 1, 1.0),
        _ => body.fillet_edges(&edges, radius, CrossSection::Circular, 1, 1.0),
    };
    assert!(outcome.is_ok(), "{name}: {:?}", outcome.map_err(|error| error.message));
    assert!(body.is_manifold_solid(), "{name}: the rounded body is not a closed solid");
    // the faces the round leaves, where the case gives them (it may swallow some); else one more per edge
    match case["faces"].as_u64() {
        Some(faces) => assert_eq!(body.face_count(), faces as usize, "{name}: faces"),
        None => assert!(body.face_count() >= faces_before + edges.len(), "{name}: {} faces, fewer than one round per edge", body.face_count()),
    }
    // the volume the rounds add, where the case gives it
    if let Some(added) = case["added"].as_f64() {
        let rounded = body.volume(1e-6).unwrap() - volume_before;
        assert!((rounded - added).abs() < 1e-3 * added.abs(), "{name}: the rounds add {rounded} mm³, not {added}");
    }
    drop(body);
    thread::bury();
}

#[test]
fn fillet_guess_past_edge_end() {
    run_case("fillet-guess-past-edge-end");
}

#[test]
fn fillet_rollover_at_closed_edge_vertex() {
    run_case("fillet-rollover-at-closed-edge-vertex");
}

#[test]
fn fillet_rollover_onto_concave_round() {
    run_case("fillet-rollover-onto-concave-round");
}

#[test]
fn fillet_rollover_in_shelled_corner() {
    run_case("fillet-rollover-in-shelled-corner");
}

#[test]
fn fillet_rollover_swallows_a_strip() {
    run_case("fillet-rollover-swallows-a-strip");
}

#[test]
fn fillet_rollover_strip_and_back() {
    run_case("fillet-rollover-strip-and-back");
}

#[test]
fn fillet_arc_of_fillet_radius() {
    run_case("fillet-arc-of-fillet-radius");
}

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

/// The top rim of a cylinder with a notch cut into its side: the rim's arc does not start at angle 0
/// of its circle, and its torus fillet got a span less the arc's start angle (SM_ERR).
#[test]
fn fillet_arc_not_starting_at_angle_zero() {
    thread::start();
    let cylinder = create_cylinder([0.0, 0.0, 0.0], 50.0, 20.0).unwrap();
    let notch = create_cylinder([0.0, 57.0, -1.0], 15.0, 22.0).unwrap();
    let mut body = boolean_difference(cylinder, notch).unwrap();
    let volume_before = body.volume(1e-6).unwrap();
    let faces_before = body.face_count();
    let top = edges_at_height(&body, 20.0);
    let outcome = body.fillet_edges(&top, 5.0, CrossSection::Circular, 1, 1.0);
    assert!(outcome.is_ok(), "{:?}", outcome.map_err(|error| error.message));
    assert!(body.is_manifold_solid());
    assert_eq!(body.face_count(), faces_before + top.len());
    // a 5 mm round takes (1 - π/4)·25 mm² of section, along less than the whole circle's length
    let taken = volume_before - body.volume(1e-6).unwrap();
    assert!(taken > 0.0 && taken < 0.25 * 25.0 * 2.0 * std::f64::consts::PI * 50.0, "the round takes {taken} mm³");
    drop(body);
    thread::bury();
}
