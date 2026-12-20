// SPDX-License-Identifier: Apache-2.0
//! Inputs SMLib once refused to round (see fillets/README.md). Each must give a closed solid.

use serde_json::Value;
use smlib::{boolean_difference, boolean_union, create_box, create_cylinder, thread, Brep, CrossSection, EdgeHandle, FaceHandle, Mesh, Tessellation};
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

// Edges made by an earlier round (usd-brep issue #29): a box 30 × 20 × 10 whose vertical edges
// are rounded at 3 mm, then edges along its top rim.

/// The section a round of radius r takes from a right-angled edge
fn section(r: f64) -> f64 {
    (1.0 - std::f64::consts::FRAC_PI_4) * r * r
}

/// What a round of radius r takes along a quarter arc of radius 3 mm, convex or concave in plan
/// (Pappus: the section's centroid lies r·(10 - 3π)/(12 - 3π) from the edge on either face)
fn along_arc(r: f64, convex: bool) -> f64 {
    let inset = r * (10.0 - 3.0 * std::f64::consts::PI) / (12.0 - 3.0 * std::f64::consts::PI);
    section(r) * std::f64::consts::FRAC_PI_2 * if convex { 3.0 - inset } else { 3.0 + inset }
}

fn edges_where(body: &Brep, keep: impl Fn([f64; 3], [f64; 3]) -> bool) -> Vec<EdgeHandle> {
    body.edges()
        .iter()
        .filter(|edge| {
            let (low, high) = edge.bounding_box(false).unwrap();
            keep(low, high)
        })
        .map(|edge| edge.handle())
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The top rim of a box whose vertical edges are rounded: all its edges, and its arcs
fn top_rim(body: &Brep) -> (Vec<EdgeHandle>, Vec<EdgeHandle>) {
    let rim = edges_where(body, |low, high| near(low[2], 10.0) && near(high[2], 10.0));
    let arcs = edges_where(body, |low, high| near(low[2], 10.0) && near(high[2], 10.0) && !near(low[0], high[0]) && !near(low[1], high[1]));
    (rim, arcs)
}

/// The box with the vertical edges at (x, y) where `which` holds rounded at 3 mm
fn box_with_rounded_verticals(which: impl Fn(f64, f64) -> bool) -> Brep {
    let mut body = create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0).unwrap();
    let verticals = edges_where(&body, |low, high| near(low[2], 0.0) && near(high[2], 10.0) && near(low[0], high[0]) && near(low[1], high[1]) && which(low[0], low[1]));
    body.fillet_edges(&verticals, 3.0, CrossSection::Circular, 1, 1.0).unwrap();
    body
}

/// The body is a closed solid of `faces` faces with a closed tessellation, and the rounds took
/// `taken` mm³ from it
fn assert_rounded(name: &str, body: &Brep, faces: usize, volume_before: f64, taken: f64) {
    assert!(body.is_manifold_solid(), "{name}: the rounded body is not a closed solid");
    assert_eq!(body.face_count(), faces, "{name}: faces");
    let rounded = volume_before - body.volume(1e-6).unwrap();
    assert!((rounded - taken).abs() < 1e-3 * taken, "{name}: the rounds take {rounded} mm³, not {taken}");
    let mesh = body.tessellate(&Tessellation { chord: 0.01, curve_angle_deg: 10.0, surface_angle_deg: 10.0, ..Default::default() }).unwrap();
    assert_eq!(mesh.failed_faces, 0, "{name}: faces left untessellated");
    assert_eq!(open_mesh_edges(&mesh), 0, "{name}: the tessellation is open");
}

/// The directed edges of the mesh's polygons that no polygon runs back along
fn open_mesh_edges(mesh: &Mesh) -> usize {
    let stream = mesh.stream();
    let mut edges = std::collections::HashSet::new();
    let mut at = 0;
    while at < stream.len() {
        let corners = &stream[at + 1..at + 1 + stream[at] as usize];
        for k in 0..corners.len() {
            edges.insert((corners[k], corners[(k + 1) % corners.len()]));
        }
        at += 1 + corners.len();
    }
    edges.iter().filter(|(a, b)| !edges.contains(&(*b, *a))).count()
}

#[test]
fn fillet_arc_of_an_earlier_round() {
    thread::start();
    for r in [0.5, 1.0] {
        let mut body = box_with_rounded_verticals(|x, y| near(x, 30.0) && near(y, 20.0));
        let volume_before = body.volume(1e-6).unwrap();
        let (_, arcs) = top_rim(&body);
        assert_eq!(arcs.len(), 1);
        let outcome = body.fillet_edges(&arcs, r, CrossSection::Circular, 1, 1.0);
        assert!(outcome.is_ok(), "r {r}: {:?}", outcome.map_err(|error| error.message));
        // the round, and a cap at either end where it stops at its cross section
        assert_rounded(&format!("arc r {r}"), &body, 7 + 3, volume_before, along_arc(r, true));
    }
    thread::bury();
}

#[test]
fn fillet_line_between_earlier_rounds() {
    thread::start();
    let mut body = box_with_rounded_verticals(|_, _| true);
    let volume_before = body.volume(1e-6).unwrap();
    let line = edges_where(&body, |low, high| near(low[2], 10.0) && near(high[2], 10.0) && near(low[1], 20.0) && near(high[1], 20.0));
    assert_eq!(line.len(), 1);
    let outcome = body.fillet_edges(&line, 1.0, CrossSection::Circular, 1, 1.0);
    assert!(outcome.is_ok(), "{:?}", outcome.map_err(|error| error.message));
    assert_rounded("line", &body, 10 + 3, volume_before, section(1.0) * 24.0);
    drop(body);
    thread::bury();
}

#[test]
fn fillet_rim_of_earlier_rounds() {
    thread::start();
    // one radius all round, other than the vertical rounds'
    let mut body = box_with_rounded_verticals(|_, _| true);
    let volume_before = body.volume(1e-6).unwrap();
    let (rim, _) = top_rim(&body);
    assert_eq!(rim.len(), 8);
    let outcome = body.fillet_edges(&rim, 1.0, CrossSection::Circular, 1, 1.0);
    assert!(outcome.is_ok(), "{:?}", outcome.map_err(|error| error.message));
    assert_rounded("rim r 1", &body, 10 + 8, volume_before, section(1.0) * 76.0 + 4.0 * along_arc(1.0, true));
    drop(body);
    // the straight edges and the arcs at different radii: a cap closes each step between them
    for (lines, arcs) in [(1.0, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 1.0)] {
        let mut body = box_with_rounded_verticals(|_, _| true);
        let volume_before = body.volume(1e-6).unwrap();
        let (rim, arc_edges) = top_rim(&body);
        let radii: Vec<f64> = rim.iter().map(|edge| if arc_edges.contains(edge) { arcs } else { lines }).collect();
        let sections = vec![CrossSection::Circular; rim.len()];
        let outcome = body.fillet_edges_per_edge(&rim, &radii, &sections, 1, 1.0);
        assert!(outcome.is_ok(), "lines {lines} arcs {arcs}: {:?}", outcome.map_err(|error| error.message));
        let taken = section(lines) * 76.0 + 4.0 * along_arc(arcs, true);
        assert_rounded(&format!("rim lines {lines} arcs {arcs}"), &body, 10 + 8 + 8, volume_before, taken);
    }
    thread::bury();
}

#[test]
fn fillet_rim_steps_too_thin_to_cap() {
    thread::start();
    // radii this close leave a step thinner at its ends than the fillets' tolerance: refused, or
    // a closed solid, never a broken body
    let mut body = box_with_rounded_verticals(|_, _| true);
    let volume_before = body.volume(1e-6).unwrap();
    let (rim, arc_edges) = top_rim(&body);
    let radii: Vec<f64> = rim.iter().map(|edge| if arc_edges.contains(edge) { 1.01 } else { 1.0 }).collect();
    let sections = vec![CrossSection::Circular; rim.len()];
    if body.fillet_edges_per_edge(&rim, &radii, &sections, 1, 1.0).is_ok() {
        assert_rounded("rim lines 1 arcs 1.01", &body, 10 + 8 + 8, volume_before, section(1.0) * 76.0 + 4.0 * along_arc(1.01, true));
    }
    drop(body);
    thread::bury();
}

#[test]
fn fillet_edges_of_an_earlier_concave_round() {
    thread::start();
    // an L-shaped block whose inner vertical edge is rounded at 3 mm
    let block = create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0).unwrap();
    let cut = create_box([15.0, 10.0, -1.0], 16.0, 11.0, 12.0).unwrap();
    let mut shape = boolean_difference(block, cut).unwrap();
    let inner = edges_where(&shape, |low, high| near(low[0], 15.0) && near(high[0], 15.0) && near(low[1], 10.0) && near(high[1], 10.0));
    shape.fillet_edges(&inner, 3.0, CrossSection::Circular, 1, 1.0).unwrap();
    let volume_before = shape.volume(1e-6).unwrap();
    let faces_before = shape.face_count();
    // the round's arc along the top
    let mut body = shape.copy().unwrap();
    let arc = edges_where(&body, |low, high| near(low[2], 10.0) && near(high[2], 10.0) && !near(low[0], high[0]) && !near(low[1], high[1]) && low[0] > 14.0 && low[1] > 9.0);
    assert_eq!(arc.len(), 1);
    let outcome = body.fillet_edges(&arc, 1.0, CrossSection::Circular, 1, 1.0);
    assert!(outcome.is_ok(), "arc: {:?}", outcome.map_err(|error| error.message));
    assert_rounded("concave arc", &body, faces_before + 3, volume_before, along_arc(1.0, false));
    drop(body);
    // the straight edge running on, tangent, into it
    let mut body = shape.copy().unwrap();
    let line = edges_where(&body, |low, high| near(low[2], 10.0) && near(high[2], 10.0) && near(low[1], 10.0) && near(high[1], 10.0));
    assert_eq!(line.len(), 1);
    let outcome = body.fillet_edges(&line, 1.0, CrossSection::Circular, 1, 1.0);
    assert!(outcome.is_ok(), "line: {:?}", outcome.map_err(|error| error.message));
    assert_rounded("line beside the concave round", &body, faces_before + 2, volume_before, section(1.0) * 12.0);
    drop(body);
    drop(shape);
    thread::bury();
}

/// What a chamfer setting the top back `across` and the side down `down` takes along a rim of
/// `length` that turns once round (Pappus: its triangle's centroid lies a third of `across` in)
fn chamfer_round_rim(across: f64, down: f64, length: f64) -> f64 {
    across * down / 2.0 * (length - 2.0 * std::f64::consts::PI * across / 3.0)
}

#[test]
fn chamfer_two_distances_round_a_rim_with_a_concave_round() {
    thread::start();
    // an L-shaped block, every vertical edge rounded at 3 mm, the inner one too: its top rim is a
    // closed chain of lines and arcs, tangent at every vertex. At the concave arc the edge's blend
    // edgeuse lies on the side, not on the top, so its solver holds the two distances the other way
    // round from its neighbours'; compared by index they looked like a step between radii, and the
    // fillets were capped against each other (SM_ERR).
    let block = create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0).unwrap();
    let cut = create_box([15.0, 10.0, -1.0], 16.0, 11.0, 12.0).unwrap();
    let mut shape = boolean_difference(block, cut).unwrap();
    let verticals = edges_where(&shape, |low, high| near(low[2], 0.0) && near(high[2], 10.0) && near(low[0], high[0]) && near(low[1], high[1]));
    assert_eq!(verticals.len(), 6);
    shape.fillet_edges(&verticals, 3.0, CrossSection::Circular, 1, 1.0).unwrap();
    let volume_before = shape.volume(1e-6).unwrap();
    let faces_before = shape.face_count();
    // the L's outline is 100 long, each round of 3 takes 6 of it and puts back a quarter circle
    let rim_length = 100.0 - 6.0 * (6.0 - 1.5 * std::f64::consts::PI);
    for (first, second) in [(2.0, 1.5), (1.5, 2.0)] {
        let mut body = shape.copy().unwrap();
        let rim = edges_where(&body, |low, high| near(low[2], 10.0) && near(high[2], 10.0));
        assert_eq!(rim.len(), 12);
        // the only face whose centroid lies at the top
        let top = body.faces().into_iter().find(|face| face.centroid(1e-8).map(|centroid| (centroid[2] - 10.0).abs() < 1e-6).unwrap_or(false)).unwrap().handle();
        let outcome = body.chamfer_two_distances(&rim, &vec![top; rim.len()], &vec![first; rim.len()], &vec![second; rim.len()]);
        assert!(outcome.is_ok(), "top {first} side {second}: {:?}", outcome.map_err(|error| error.message));
        assert_rounded(&format!("rim top {first} side {second}"), &body, faces_before + 12, volume_before, chamfer_round_rim(first, second, rim_length));
    }
    drop(shape);
    thread::bury();
}

/// Two chamfers that meet at an inner corner of the face they share end on a flat triangle there. It
/// was made as a patch tangent to the chamfers, which bulged out to 1400 mm on a block of 30, in a
/// body that still counted as a solid.
#[test]
fn chamfers_meeting_at_an_inner_corner() {
    thread::start();
    // an L-shaped block's two top edges of 20 mm at its inner corner
    let block = create_box([0.0, 0.0, 0.0], 30.0, 30.0, 10.0).unwrap();
    let corner = create_box([10.0, 10.0, -1.0], 21.0, 21.0, 12.0).unwrap();
    let shape = boolean_difference(block, corner).unwrap();
    let on_top = |low: [f64; 3], high: [f64; 3]| near(low[2], 10.0) && near(high[2], 10.0);
    for (across, down) in [(0.01, 0.01), (1.0, 1.0), (2.0, 1.0), (1.0, 2.0)] {
        let mut body = shape.copy().unwrap();
        let edges = edges_where(&body, |low, high| on_top(low, high) && near(high[0], 10.0) != near(high[1], 10.0) && near(low[0].min(low[1]), 10.0));
        assert_eq!(edges.len(), 2);
        let top = body.faces().into_iter().find(|face| near(face.centroid(1e-8).unwrap()[2], 10.0)).unwrap().handle();
        body.chamfer_two_distances(&edges, &[top; 2], &[across; 2], &[down; 2]).unwrap();
        // a prism along each edge, and behind the triangle a pyramid on the inner corner
        let taken = 2.0 * 20.0 * across * down / 2.0 + across * across * down / 6.0;
        let volume = body.volume(1e-9).unwrap();
        assert!((volume - (5000.0 - taken)).abs() < 1e-5, "{across} x {down}: {volume} against {}", 5000.0 - taken);
        assert_eq!(body.face_count(), 11);
        assert!(body.is_manifold_solid());
    }
    // the rim of a square pocket, inner corners only
    let plate = create_box([0.0, 0.0, 0.0], 40.0, 40.0, 10.0).unwrap();
    let pocket = create_box([10.0, 10.0, 5.0], 20.0, 20.0, 10.0).unwrap();
    let mut body = boolean_difference(plate, pocket).unwrap();
    let rim = edges_where(&body, |low, high| on_top(low, high) && low[0] > 5.0 && low[1] > 5.0 && high[0] < 35.0 && high[1] < 35.0);
    assert_eq!(rim.len(), 4);
    body.fillet_edges(&rim, 1.0, CrossSection::Linear, 1, 1.0).unwrap();
    let exact = 16000.0 - 2000.0 - 80.0 / 2.0 - 4.0 / 6.0;
    let volume = body.volume(1e-9).unwrap();
    assert!((volume - exact).abs() < 1e-5, "pocket: {volume} against {exact}");
    assert!(body.is_manifold_solid());
    drop(body);
    drop(shape);
    thread::bury();
}

/// A cylinder with 48 grooves cut into its side that stop short of both ends, its 96 groove edges
/// rounded: each round ends inside the side face, and each end's corner splits that face. A split
/// classified every corner on the face against all of its trim curves, so 96 edges took 10 s.
#[test]
fn fillet_many_edges_ending_inside_one_face() {
    thread::start();
    let mut body = create_cylinder([0.0, 0.0, 0.0], 20.0, 22.0).unwrap();
    for index in 0..48 {
        let mut groove = create_cylinder([20.0, 0.0, 2.0], 1.1, 18.0).unwrap();
        groove.rotate([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], f64::from(index) * 7.5).unwrap();
        body = boolean_difference(body, groove).unwrap();
    }
    let volume_before = body.volume(1e-6).unwrap();
    let edges = edges_where(&body, |low, high| near(low[0], high[0]) && near(low[1], high[1]) && near(low[2], 2.0) && near(high[2], 20.0));
    assert_eq!(edges.len(), 96);
    let outcome = body.fillet_edges(&edges, 0.2, CrossSection::Circular, 1, 1.0);
    assert!(outcome.is_ok(), "{:?}", outcome.map_err(|error| error.message));
    assert_rounded("96 groove edges", &body, 243, volume_before, 12.4245);
    thread::bury();
}

/// The face of `body` that `point` lies on
fn face_through(body: &Brep, point: [f64; 3]) -> FaceHandle {
    body.faces().into_iter().find(|face| face.closest_point(point).map(|(_, distance)| distance < 1e-6).unwrap_or(false)).unwrap().handle()
}

#[test]
fn fillet_two_distances_along_a_box_edge() {
    thread::start();
    // the top set back by `top` and the front by `front`; G2 sets two planes back by distances of
    // their own where the box's end faces cut the round only for equal ones
    for (top, front, continuities) in [(2.0, 1.0, &[1][..]), (1.0, 2.0, &[1]), (1.5, 1.5, &[1, 2])] {
        for &continuity in continuities {
            let name = format!("top {top} front {front} G{continuity}");
            let mut body = create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0).unwrap();
            let volume_before = body.volume(1e-6).unwrap();
            let edge = edges_where(&body, |low, high| near(low[1], 0.0) && near(high[1], 0.0) && near(low[2], 10.0) && near(high[2], 10.0));
            assert_eq!(edge.len(), 1);
            let top_face = face_through(&body, [15.0, 10.0, 10.0]);
            let outcome = body.fillet_two_distances(&edge, &[top_face], &[top], &[front], continuity, 1.0);
            assert!(outcome.is_ok(), "{name}: {:?}", outcome.map_err(|error| error.message));
            assert!(body.is_manifold_solid(), "{name}: not a closed solid");
            assert_eq!(body.face_count(), 7, "{name}: faces");
            assert_eq!(edges_where(&body, |low, high| near(low[1], top) && near(high[1], top) && near(low[2], 10.0) && near(high[2], 10.0)).len(), 1, "{name}: the rail on the top");
            assert_eq!(edges_where(&body, |low, high| near(low[1], 0.0) && near(high[1], 0.0) && near(low[2], 10.0 - front) && near(high[2], 10.0 - front)).len(), 1, "{name}: the rail on the front");
            // less than the corner triangle between the rails, which a chamfer would take
            let taken = volume_before - body.volume(1e-6).unwrap();
            assert!(taken > 0.0 && taken < top * front / 2.0 * 30.0, "{name}: the round takes {taken} mm³");
            let mesh = body.tessellate(&Tessellation { chord: 0.01, curve_angle_deg: 10.0, surface_angle_deg: 10.0, ..Default::default() }).unwrap();
            assert_eq!(mesh.failed_faces, 0, "{name}: faces left untessellated");
            assert_eq!(open_mesh_edges(&mesh), 0, "{name}: the tessellation is open");
        }
    }
    thread::bury();
}

/// Points along the edges of `body` that lie wholly where `keep` holds
fn points_on_edges(body: &Brep, keep: impl Fn([f64; 3]) -> bool) -> Vec<[f64; 3]> {
    let mut points = Vec::new();
    for edge in body.edges() {
        let (start, end) = edge.parameter_range().unwrap();
        let along: Vec<[f64; 3]> = (0..=100).map(|step| edge.point_at(start + (end - start) * f64::from(step) / 100.0).unwrap()).collect();
        // (not a straight seam running away from the edge)
        let straight = along.iter().all(|point| {
            let (from, to) = (along[0], along[100]);
            let span: Vec<f64> = (0..3).map(|k| to[k] - from[k]).collect();
            let offset: Vec<f64> = (0..3).map(|k| point[k] - from[k]).collect();
            let length = span.iter().map(|v| v * v).sum::<f64>().sqrt();
            let cross = [span[1] * offset[2] - span[2] * offset[1], span[2] * offset[0] - span[0] * offset[2], span[0] * offset[1] - span[1] * offset[0]];
            length > 1e-6 && cross.iter().map(|v| v * v).sum::<f64>().sqrt() < 1e-6 * length
        });
        if !straight && along.iter().all(|point| keep(*point)) {
            points.extend(along);
        }
    }
    points
}

#[test]
fn fillet_two_distances_where_two_tubes_meet_at_a_slant() {
    thread::start();
    // a tube of radius 10 along x and a branch of radius 6 leaving it at 60 degrees: the edge
    // where they meet is a closed space curve, and the angle between the faces runs from about 60
    // to 150 degrees along it, so the round's radii run from about 1 to 17
    let mut main = create_cylinder([0.0, 0.0, -40.0], 10.0, 80.0).unwrap();
    main.rotate([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 90.0).unwrap();
    let mut branch = create_cylinder([0.0, 0.0, 0.0], 6.0, 40.0).unwrap();
    branch.rotate([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 30.0).unwrap();
    let tee = boolean_union(main, branch).unwrap();
    let volume_before = tee.volume(1e-6).unwrap();
    let off_main = |point: [f64; 3]| (point[1].hypot(point[2]) - 10.0).abs();
    let axis = [0.5, 0.0, 0.75_f64.sqrt()];
    let off_branch = |point: [f64; 3]| {
        let along = point[0] * axis[0] + point[2] * axis[2];
        ((point[0] - along * axis[0]).hypot(point[1]).hypot(point[2] - along * axis[2]) - 6.0).abs()
    };
    // the edge where they meet, as a dense polyline
    let mut meeting: Vec<Vec<[f64; 3]>> = Vec::new();
    for edge in tee.edges() {
        let (start, end) = edge.parameter_range().unwrap();
        let along: Vec<[f64; 3]> = (0..=4000).map(|step| edge.point_at(start + (end - start) * f64::from(step) / 4000.0).unwrap()).collect();
        if along.iter().all(|&point| off_main(point) < 1e-4 && off_branch(point) < 1e-4) {
            meeting.push(along);
        }
    }
    assert!(!meeting.is_empty());
    // a rail point's setback: its distance from the edge
    let setback = |point: [f64; 3]| -> f64 {
        let to_segment = |from: &[f64; 3], to: &[f64; 3]| {
            let span: Vec<f64> = (0..3).map(|k| to[k] - from[k]).collect();
            let length_squared: f64 = span.iter().map(|v| v * v).sum();
            let along = ((0..3).map(|k| (point[k] - from[k]) * span[k]).sum::<f64>() / length_squared).clamp(0.0, 1.0);
            (0..3).map(|k| (point[k] - from[k] - along * span[k]).powi(2)).sum::<f64>().sqrt()
        };
        meeting.iter().flat_map(|line| line.windows(2).map(|pair| to_segment(&pair[0], &pair[1]))).fold(f64::INFINITY, f64::min)
    };
    let setbacks = |rail: &[[f64; 3]]| -> (f64, f64) {
        let each: Vec<f64> = rail.iter().map(|point| setback(*point)).collect();
        (each.iter().copied().fold(f64::INFINITY, f64::min), each.iter().copied().fold(0.0, f64::max))
    };
    for (on_main, on_branch, continuity) in [(3.0, 5.0, 1), (5.0, 3.0, 1), (4.0, 4.0, 1), (2.0, 3.0, 1), (3.0, 5.0, 2), (3.0, 5.0, 3)] {
        let name = format!("{on_main}/{on_branch} G{continuity}");
        let mut body = tee.copy().unwrap();
        let edges = edges_where(&body, |low, high| low[0] > -20.0 && high[0] < 20.0 && high[2] < 11.0 && low[2] > 0.0);
        assert!(!edges.is_empty(), "{name}: no edge where the tubes meet");
        let main_face = face_through(&body, [-30.0, 0.0, -10.0]);
        let count = edges.len();
        let outcome = body.fillet_two_distances(&edges, &vec![main_face; count], &vec![on_main; count], &vec![on_branch; count], continuity, 1.0);
        assert!(outcome.is_ok(), "{name}: {:?}", outcome.map_err(|error| error.message));
        assert!(body.is_manifold_solid(), "{name}: not a closed solid");
        // a concave edge: the round adds material
        let added = body.volume(1e-6).unwrap() - volume_before;
        let near_meeting = |point: [f64; 3]| point[0].abs() < 30.0 && point[2] > 0.0 && point[2] < 25.0;
        let main_rail = points_on_edges(&body, |point| near_meeting(point) && off_main(point) < 1e-4);
        let branch_rail = points_on_edges(&body, |point| near_meeting(point) && off_branch(point) < 1e-4);
        let (main_setback, branch_setback) = (setbacks(&main_rail), setbacks(&branch_rail));
        assert!(added > 0.0, "{name}: the round adds {added} mm³");
        assert_eq!(body.face_count(), 6, "{name}: faces");
        assert!(main_rail.len() > 50 && branch_rail.len() > 50, "{name}: no rails found");
        assert!((main_setback.0 - on_main).abs() < 0.01 && (main_setback.1 - on_main).abs() < 0.01, "{name}: setbacks on the main tube {main_setback:?}");
        assert!((branch_setback.0 - on_branch).abs() < 0.01 && (branch_setback.1 - on_branch).abs() < 0.01, "{name}: setbacks on the branch {branch_setback:?}");
        let mesh = body.tessellate(&Tessellation { chord: 0.01, curve_angle_deg: 10.0, surface_angle_deg: 10.0, ..Default::default() }).unwrap();
        assert_eq!(mesh.failed_faces, 0, "{name}: faces left untessellated");
        assert_eq!(open_mesh_edges(&mesh), 0, "{name}: the tessellation is open");
    }
    thread::bury();
}

/// The volume a round of every edge of a 40 x 30 x 20 box at r 3 takes, its corners set back.
fn box_rounded_set_back(cross_section: CrossSection, continuity: u32, setback: f64) -> smlib::Result<(usize, f64)> {
    let mut body = create_box([0.0, 0.0, 0.0], 40.0, 30.0, 20.0).unwrap();
    let volume_before = body.volume(1e-6).unwrap();
    let edges: Vec<EdgeHandle> = body.edges().iter().map(|edge| edge.handle()).collect();
    body.fillet_edges_setback(&edges, 3.0, cross_section, continuity, 1.0, setback)?;
    assert!(body.is_manifold_solid(), "{cross_section:?} setback {setback}: not a closed solid");
    Ok((body.face_count(), volume_before - body.volume(1e-6).unwrap()))
}

/// Every edge of a box rounded, its eight corners set back: each corner patch starts the setback
/// along its three edges from the vertex, six sides (in six pieces) instead of three, and takes
/// more the further back it starts. The setback was measured from the wrong end of an edge whose
/// curve runs away from the corner, and corners whose setbacks overlap crashed.
#[test]
fn fillet_box_corners_set_back() {
    thread::start();
    for (cross_section, continuity) in [(CrossSection::Circular, 1), (CrossSection::Blend, 2)] {
        let (faces, plain) = box_rounded_set_back(cross_section, continuity, 0.0).unwrap();
        assert_eq!(faces, 26, "{cross_section:?} without a setback");
        let mut taken_before = plain;
        for setback in [3.2, 5.0, 9.0] {
            let (faces, taken) = box_rounded_set_back(cross_section, continuity, setback).unwrap();
            assert_eq!(faces, 6 + 12 + 8 * 6, "{cross_section:?} setback {setback}: faces");
            assert!(taken > taken_before, "{cross_section:?} setback {setback} takes {taken}, not more than {taken_before}");
            taken_before = taken;
        }
        // not past where the rails cross (r at a right angle), and overlapping along the 20 edges
        for setback in [3.0, 10.0, 15.0] {
            assert!(box_rounded_set_back(cross_section, continuity, setback).is_err(), "{cross_section:?} setback {setback}");
        }
    }
    thread::bury();
}

/// A concave corner (an L's inner one) set back too.
#[test]
fn fillet_concave_corner_set_back() {
    thread::start();
    let block = create_box([0.0, 0.0, 0.0], 40.0, 30.0, 20.0).unwrap();
    let cut = create_box([20.0, 15.0, -1.0], 30.0, 30.0, 30.0).unwrap();
    let mut body = boolean_difference(block, cut).unwrap();
    let edges: Vec<EdgeHandle> = body.edges().iter().map(|edge| edge.handle()).collect();
    let outcome = body.fillet_edges_setback(&edges, 2.0, CrossSection::Blend, 2, 1.0, 3.0);
    assert!(outcome.is_ok(), "{:?}", outcome.map_err(|error| error.message));
    assert!(body.is_manifold_solid());
    assert_eq!(body.face_count(), 98);
    thread::bury();
}

/// The largest angle between the two faces' normals along any edge of the body, sampled at 7
/// points of each edge.
fn worst_kink_degrees(body: &Brep) -> f64 {
    let mut worst: f64 = 0.0;
    for edge in body.edges() {
        let faces = edge.faces();
        if faces.len() != 2 {
            continue;
        }
        let (start, end) = edge.parameter_range().unwrap();
        for step in 1..8 {
            let point = edge.point_at(start + (end - start) * f64::from(step) / 8.0).unwrap();
            let normals: Vec<[f64; 3]> = faces
                .iter()
                .filter_map(|face| {
                    let (_, uv, _) = face.surface().closest_point(point).ok()?;
                    let uv = uv?;
                    face.outward_normal_at_uv(uv[0], uv[1]).ok()
                })
                .collect();
            if normals.len() == 2 {
                let cosine = normals[0].iter().zip(normals[1]).map(|(a, b)| a * b).sum::<f64>();
                worst = worst.max(cosine.clamp(-1.0, 1.0).acos().to_degrees());
            }
        }
    }
    worst
}

#[test]
fn fillet_box_corners_set_back_stay_tangent() {
    thread::start();
    for (cross_section, continuity, setback) in [(CrossSection::Circular, 1, 5.0), (CrossSection::Blend, 2, 4.0), (CrossSection::Blend, 2, 5.0)] {
        let mut body = create_box([0.0, 0.0, 0.0], 40.0, 30.0, 20.0).unwrap();
        let edges: Vec<EdgeHandle> = body.edges().iter().map(|edge| edge.handle()).collect();
        body.fillet_edges_setback(&edges, 3.0, cross_section, continuity, 1.0, setback).unwrap();
        let kink = worst_kink_degrees(&body);
        assert!(kink < 0.2, "{cross_section:?} G{continuity} setback {setback}: the corner patches kink by {kink:.3} degrees");
    }
    thread::bury();
}

/// The section a round adds between the line x = 1 and the circle of 3 about the origin: the ball's middle is at
/// x = 1 + radius, 3 + radius from the origin.
fn section_between_side_and_post(radius: f64) -> f64 {
    let (x, reach) = (1.0 + radius, 3.0 + radius);
    let y = (reach * reach - x * x).sqrt();
    let outline = [[1.0, 8.0_f64.sqrt()], [1.0, y], [x, y], [3.0 * x / reach, 3.0 * y / reach]];
    let next = outline.iter().cycle().skip(1);
    let doubled: f64 = outline.iter().zip(next).map(|(from, to)| from[0] * to[1] - from[1] * to[0]).sum();
    let at_ball = (y / reach).asin();
    let on_circle = (x / reach).asin() - (1.0_f64 / 3.0).asin();
    doubled.abs() / 2.0 - 4.5 * (on_circle - on_circle.sin()) - radius * radius * at_ball / 2.0
}

/// The corner between a bar and a post below a plate: the end of the round lies beside the rim of a
/// hole in the plate's lower face. Small rounds left the body open there without an error.
#[test]
fn fillet_small_round_ending_beside_the_rim_of_a_hole() {
    thread::start();
    let plate = create_box([0.0; 3], 60.0, 40.0, 5.0).unwrap();
    let bar = create_box([11.0, 22.0, -1.0], 2.0, 16.0, 1.0).unwrap();
    let post = create_cylinder([12.0, 36.0, -1.0], 3.0, 1.0).unwrap();
    let sharp = boolean_union(boolean_union(plate, bar).unwrap(), post).unwrap();
    let corner = [13.0, 36.0 - 8.0_f64.sqrt(), -0.5];
    for radius in [0.01, 0.05, 0.1, 0.15, 0.7] {
        let mut body = sharp.copy().unwrap();
        let edge = body.edges().into_iter().find(|edge| edge.closest_point(corner).unwrap().2 < 1e-4).unwrap().handle();
        body.fillet_edges(&[edge], radius, CrossSection::Circular, 1, 1.0).unwrap();
        assert!(body.is_manifold_solid(), "radius {radius}: open");
        // the edge is 1 long
        let (added, expected) = (body.volume(1e-9).unwrap() - sharp.volume(1e-9).unwrap(), section_between_side_and_post(radius));
        assert!((added - expected).abs() < 1e-6, "radius {radius}: the round adds {added} mm³, not {expected}");
    }
    thread::bury();
}
