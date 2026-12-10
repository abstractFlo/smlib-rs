// SPDX-License-Identifier: Apache-2.0
//! Where three rounds meet at a corner, the corner's face runs on into them without a kink, also
//! at an oblique corner: the angle between the faces' normals along every edge between two faces
//! the rounds made.

use smlib::{boolean_difference, create_box, create_line_segment, linear_sweep, thread, Brep, CrossSection, Edge};

/// Faces meeting at no more than this somewhere along their edge are meant to run on smoothly.
const MEANT_SMOOTH_DEGREES: f64 = 0.5;

fn dot(first: [f64; 3], second: [f64; 3]) -> f64 {
    first[0] * second[0] + first[1] * second[1] + first[2] * second[2]
}

fn unit(vector: [f64; 3]) -> [f64; 3] {
    let length = dot(vector, vector).sqrt();
    [vector[0] / length, vector[1] / length, vector[2] / length]
}

/// The angles in degrees between the outward normals of the edge's two faces along it, at the
/// points where both faces have a normal (a corner patch has none at its point side).
fn normal_angles(edge: &Edge) -> Vec<f64> {
    let faces = edge.faces();
    let (start, end) = edge.parameter_range().unwrap();
    (0..=20)
        .filter_map(|step| {
            let point = edge.point_at(start + (end - start) * (0.02 + 0.96 * step as f64 / 20.0)).unwrap();
            let normals: Vec<[f64; 3]> = faces
                .iter()
                .map(|face| {
                    let uv = face.surface().closest_point(point).ok()?.1?;
                    face.outward_normal_at_uv(uv[0], uv[1]).ok().map(unit)
                })
                .collect::<Option<_>>()?;
            Some(dot(normals[0], normals[1]).clamp(-1.0, 1.0).acos().to_degrees())
        })
        .collect()
}

/// The largest kink along an edge between two faces the round made that are meant to run on
/// smoothly; the body's faces before the round are tagged.
fn largest_kink(body: &Brep) -> f64 {
    body.edges()
        .iter()
        .filter(|edge| edge.faces().len() == 2 && edge.faces().iter().all(|face| face.tag().is_none()))
        .map(normal_angles)
        .filter(|angles| angles.iter().cloned().fold(f64::INFINITY, f64::min) <= MEANT_SMOOTH_DEGREES)
        .map(|angles| angles.iter().cloned().fold(0.0, f64::max))
        .fold(0.0, f64::max)
}

/// An oblique prism cut by a slanted plane: four corners where three planes meet at oblique angles.
fn oblique_prism() -> Brep {
    let corners = [[0.0, 0.0, 0.0], [40.0, 5.0, 0.0], [50.0, 35.0, 0.0], [8.0, 30.0, 0.0]];
    let sides: Vec<_> = (0..4).map(|index| create_line_segment(corners[index], corners[(index + 1) % 4]).unwrap()).collect();
    let prism = linear_sweep(&sides, [0.0, 0.0, 1.0], 60.0, true).unwrap();
    let mut cutter = create_box([-100.0, -100.0, 0.0], 200.0, 200.0, 100.0).unwrap();
    cutter.rotate([0.0; 3], [1.0, 0.0, 0.0], 18.0).unwrap();
    cutter.rotate([0.0; 3], [0.0, 1.0, 0.0], -12.0).unwrap();
    cutter.translate([25.0, 17.0, 30.0]).unwrap();
    boolean_difference(prism, cutter).unwrap()
}

/// The largest kink between the faces the round made on all edges but the bottom ones.
fn kink_of_rounded(build: fn() -> Brep, radius: f64, continuity: u32) -> f64 {
    thread::start();
    let mut body = build();
    for face in body.faces() {
        face.set_tag(1).unwrap();
    }
    let edges: Vec<_> = body.edges().iter().filter(|edge| edge.bounding_box(true).unwrap().1[2] > 1e-6).map(|edge| edge.handle()).collect();
    let section = if continuity > 1 { CrossSection::Blend } else { CrossSection::Circular };
    body.fillet_edges(&edges, radius, section, continuity, 1.0).unwrap();
    let kink = largest_kink(&body);
    drop(body);
    thread::bury();
    kink
}

#[test]
fn g1_corner_at_an_oblique_corner_is_tangent_to_the_rounds() {
    // the sphere fitted to one corner's arcs once missed a round's tangent by 3.4°
    let kink = kink_of_rounded(oblique_prism, 2.0, 1);
    assert!(kink < MEANT_SMOOTH_DEGREES, "the rounds' faces kink by {kink:.3}°");
}

#[test]
fn g2_corner_patch_at_an_oblique_corner_is_tangent_to_the_rounds() {
    // the patch's cross tangents, approximated to a distance, once kinked by 14° towards its point side
    let kink = kink_of_rounded(oblique_prism, 2.0, 2);
    assert!(kink < MEANT_SMOOTH_DEGREES, "the rounds' faces kink by {kink:.3}°");
}

#[test]
fn g2_corner_patches_of_a_box_are_tangent_to_the_rounds() {
    let kink = kink_of_rounded(|| create_box([0.0; 3], 40.0, 30.0, 20.0).unwrap(), 3.0, 2);
    assert!(kink < 0.05, "the rounds' faces kink by {kink:.3}°");
}
