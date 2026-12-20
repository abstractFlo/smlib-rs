// SPDX-License-Identifier: Apache-2.0
//! Inputs on which SMLib once crashed (see crashes/README.md). Each must end with a result or a
//! clean error; a crash fails the test run.

use serde_json::Value;
use smlib::{boolean_union, create_box, create_cylinder, thread, Brep, CrossSection, EdgeHandle, Error, FaceHandle, Point, SurfaceKind};
use std::f64::consts::PI;
use std::path::PathBuf;

fn case_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/crashes")
}

fn run_case(name: &str) {
    thread::start();
    let folder = case_folder();
    let body_file = folder.join(format!("{name}.txt"));
    let case: Value = serde_json::from_str(&std::fs::read_to_string(folder.join(format!("{name}.json"))).unwrap()).unwrap();
    let mut body = Brep::read_from_file_rebuilding(body_file.to_str().unwrap(), true, true).unwrap();
    let numbers = |key: &str| -> Vec<f64> { case[key].as_array().unwrap().iter().map(|value| value.as_f64().unwrap()).collect() };
    let edges: Vec<EdgeHandle> = {
        let every: Vec<EdgeHandle> = body.edges().iter().map(|edge| edge.handle()).collect();
        case["edges"].as_array().map(|indices| indices.iter().map(|index| every[index.as_u64().unwrap() as usize]).collect()).unwrap_or_default()
    };
    match case["op"].as_str().unwrap() {
        "fillet" => {
            let outcome = body.fillet_edges(&edges, case["radius"].as_f64().unwrap(), CrossSection::Circular, 1, 1.0);
            println!("{name}: {:?}", outcome.map_err(|error| error.message));
        }
        "fillet_per_edge" => {
            // the case files keep SMLib's SmFilletSurfaceGeneratorType: linear 1, circular 2, blend 3
            let sections: Vec<CrossSection> = numbers("xsects")
                .iter()
                .map(|&value| match value as i64 {
                    1 => CrossSection::Linear,
                    2 => CrossSection::Circular,
                    _ => CrossSection::Blend,
                })
                .collect();
            let outcome = body.fillet_edges_per_edge(&edges, &numbers("radii"), &sections, 1, 1.0);
            println!("{name}: {:?}", outcome.map_err(|error| error.message));
        }
        "chamfer" => {
            // both faces set back by the same distance, so which of the two is the first is all the same
            let faces: Vec<FaceHandle> = {
                let every = body.edges();
                case["edges"].as_array().unwrap().iter().map(|index| every[index.as_u64().unwrap() as usize].faces()[0].handle()).collect()
            };
            let distances = vec![case["distance"].as_f64().unwrap(); edges.len()];
            let outcome = body.chamfer_two_distances(&edges, &faces, &distances, &distances);
            println!("{name}: {:?}", outcome.map_err(|error| error.message));
        }
        "volume" => {
            let volume = body.volume(1e-6).unwrap();
            let expected = case["expect"].as_f64().unwrap();
            assert!((volume - expected).abs() <= case["tolerance"].as_f64().unwrap(), "{name}: volume {volume}, expected {expected}");
        }
        other => panic!("{name}: unknown op {other}"),
    }
    drop(body);
    thread::bury();
}

#[test]
fn fillet_cube_top_and_corners() {
    run_case("fillet-cube-top-and-corners");
}

#[test]
fn fillet_flange() {
    run_case("fillet-flange");
}

#[test]
fn fillet_round_errors() {
    run_case("fillet-round-errors");
}

#[test]
fn fillet_seams_edge_in_one_face() {
    run_case("fillet-seams-edge-in-one-face");
}

#[test]
fn fillet_seams_stale_vertex_mate() {
    run_case("fillet-seams-stale-vertex-mate");
}

#[test]
fn unclamped_spline_prism() {
    run_case("unclamped-spline-prism");
}

#[test]
fn chamfer_corner_edge_without_curve() {
    run_case("chamfer-corner-edge-without-curve");
}

#[test]
fn chamfer_corner_given_up() {
    run_case("chamfer-corner-given-up");
}

#[test]
fn chamfer_rail_over_a_missing_face() {
    run_case("chamfer-rail-over-a-missing-face");
}

#[test]
fn chamfer_rail_without_uv_curve() {
    run_case("chamfer-rail-without-uv-curve");
}

/// A plate with a post through it, or standing on or below it.
fn plate_with_post(plate: [f64; 3], post_base: Point, radius: f64, height: f64) -> Brep {
    let plate = create_box([0.0; 3], plate[0], plate[1], plate[2]).unwrap();
    boolean_union(plate, create_cylinder(post_base, radius, height).unwrap()).unwrap()
}

fn edges_at(body: &Brep, places: &[Point]) -> Vec<EdgeHandle> {
    let is_at = |edge: &smlib::Edge, place: Point| edge.closest_point(place).unwrap().2 < 1e-4;
    places
        .iter()
        .map(|&place| body.edges().into_iter().find(|edge| is_at(edge, place)).expect("an edge there").handle())
        .collect()
}

/// An error is as good as the right body: closed, and of a volume in `expected`.
fn check_unless_refused(name: &str, outcome: Result<(), Error>, body: &Brep, expected: std::ops::Range<f64>) {
    if let Err(error) = outcome {
        println!("{name}: {}", error.message);
        return;
    }
    assert!(body.is_manifold_solid(), "{name}: open, and no error");
    let volume = body.volume(1e-9).unwrap();
    assert!(expected.contains(&volume), "{name}: volume {volume}, expected {expected:?}");
}

/// The volume of a plate with a post of height 1 or 2 that stands half over one of its sides, hollowed.
fn volume_of_hollow([side, _, thickness]: [f64; 3], height: f64, wall: f64) -> f64 {
    let solid = side * side * thickness + PI * height;
    // the post's hollow is open to the plate's where it stands over that, and keeps the wall to its end elsewhere
    let inner = 1.0 - wall;
    let beside = inner * inner * (wall / inner).acos() - wall * (inner * inner - wall * wall).sqrt();
    let in_plate = (side - 2.0 * wall).powi(2) * (thickness - 2.0 * wall);
    solid - in_plate - beside * height - (PI * inner * inner - beside) * (height - 2.0 * wall)
}

/// The end of the edge touches a post's round wall: the corner there has no side edge for the rail.
#[test]
fn chamfer_ending_where_a_post_touches_the_side() {
    thread::start();
    let mut body = plate_with_post([20.0, 15.0, 10.0], [18.0, 9.0, -1.0], 2.0, 12.0);
    let edges = edges_at(&body, &[[20.0, 4.5, 0.0]]);
    let face = body.edges().iter().find(|edge| edge.handle() == edges[0]).unwrap().faces()[0].handle();
    let before = body.volume(1e-9).unwrap();
    let outcome = body.chamfer_two_distances(&edges, &[face], &[0.05], &[0.05]);
    // a strip 9 long, and at its end the sliver between the side and the post
    let removed = 9.0 * 0.05 * 0.05 / 2.0;
    check_unless_refused("chamfer at a touching post", outcome, &body, before - 1.1 * removed..before - 0.9 * removed);
    thread::bury();
}

/// An edge that runs on smoothly into the next one gets a joined curve, and that had no owner.
#[test]
fn fillet_smooth_edges_beside_a_post() {
    thread::start();
    let mut body = plate_with_post([20.0, 20.0, 5.0], [0.0, 10.0, -1.0], 2.0, 7.0);
    let half = 2.0_f64.sqrt();
    let edges = edges_at(&body, &[[0.0, 8.0, 2.5], [half, 10.0 - half, 0.0], [half, 10.0 + half, 0.0], [20.0, 20.0, 2.5]]);
    let before = body.volume(1e-9).unwrap();
    let outcome = body.fillet_edges(&edges, 0.1, CrossSection::Circular, 1, 1.0);
    // the rounds below and beside the post and where they meet, less the one at the plate's corner, by their sections
    let added = 0.01293;
    check_unless_refused("fillet beside a post", outcome, &body, before + 0.99 * added..before + 1.01 * added);
    thread::bury();
}

/// The round rolls over the second cylinder's seam and, on the same stretch, off its end.
#[test]
fn fillet_over_a_seam_and_off_the_end() {
    thread::start();
    let first = create_cylinder([0.0, 0.0, -40.0], 9.0, 80.0).unwrap();
    let mut second = create_cylinder([0.0; 3], 15.0, 50.0).unwrap();
    second.rotate([0.0; 3], [0.0, 0.0, 1.0], 160.0).unwrap();
    second.rotate([0.0; 3], [1.0, 0.0, 0.0], 45.0).unwrap();
    second.translate([5.0, 0.0, 0.0]).unwrap();
    let mut body = boolean_union(first, second).unwrap();
    let edges: Vec<EdgeHandle> = body
        .edges()
        .iter()
        .filter(|edge| {
            let faces = edge.faces();
            let is_round = |face: &smlib::Face| face.surface().kind() != SurfaceKind::Plane;
            faces.len() == 2 && faces[0].handle() != faces[1].handle() && faces.iter().all(is_round)
        })
        .map(|edge| edge.handle())
        .collect();
    assert!(!edges.is_empty());
    let before = body.volume(1e-9).unwrap();
    let outcome = body.fillet_edges(&edges, 3.0, CrossSection::Circular, 1, 1.0);
    check_unless_refused("fillet over a seam", outcome, &body, before..1.1 * before);
    thread::bury();
}

/// Posts that stand half over a plate's side, hollowed: where the hollow's parts are put together, SMLib read an
/// edge it had squeezed out, one it had deleted, and a planned one it had joined with another; and where the boolean
/// inside lost all material, the body left over, closed round nothing, was handed back as a solid of volume 0.
#[test]
fn shell_posts_over_a_side() {
    thread::start();
    let cases = [
        ("edge squeezed out", [10.0, 10.0, 5.0], [0.0, 5.0, 5.0], 1.0, 0.2),
        ("edge deleted", [20.0, 20.0, 5.0], [10.0, 0.0, -2.0], 2.0, 0.5),
        ("planned edge joined", [20.0, 20.0, 5.0], [0.0, 10.0, -1.0], 1.0, 0.5),
        ("all material lost", [40.0, 40.0, 5.0], [0.0, 20.0, -1.0], 1.0, 0.2),
    ];
    for (name, plate, post_base, height, wall) in cases {
        let expected = volume_of_hollow(plate, height, wall);
        match plate_with_post(plate, post_base, 1.0, height).shell(-wall, true, true, true, &[]) {
            Ok(shell) => check_unless_refused(name, Ok(()), &shell, expected - 1e-4..expected + 1e-4),
            Err(error) => println!("{name}: {}", error.message),
        }
    }
    thread::bury();
}
