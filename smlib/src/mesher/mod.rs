// SPDX-License-Identifier: Apache-2.0
//! A mesher of this crate's own: planes, cones and cylinders, spheres and tori from their exact
//! shapes, other surfaces through SMLib's evaluation of them. Each edge is sampled once for both of
//! its faces, so the mesh is closed (edges.rs); each face's loops are laid out in a chart of its
//! surface (chart.rs, loops.rs) and triangulated there, constrained Delaunay, then refined where a
//! triangle strays further from the surface than the chord or bends more than the angle
//! (faces.rs). A body it does not cover (a whole sphere, loops that do not bound a face as
//! expected, triangles bounded in length or shape) gives None and goes to SMLib's tessellator.

mod chart;
mod edges;
mod faces;
mod loops;
mod outline;

use crate::{Brep, Edge, Face, Point, Tessellation, Vertex};
use chart::Chart;
use std::collections::HashMap;
use std::f64::consts::PI;

/// A tessellation as the shim's CsMesh holds one.
pub(crate) struct MeshArrays {
    pub points: Vec<f32>,
    pub normals: Vec<f32>,
    pub stream: Vec<i32>,
    pub face_ids: Vec<i32>,
}

/// The tolerances asked for, angles in radians.
struct Limits {
    chord: f64,
    curve_angle: f64,
    surface_angle: f64,
}

/// A face's shape as the mesher lays it out, and the largest steps in its parameters its mesh may
/// take (None along a straight direction): the samples along its edges keep to them too.
#[derive(Clone, Copy)]
struct FaceNeeds<'body> {
    chart: Chart<'body>,
    steps: [Option<f64>; 2],
}

/// None, and with SMLIB_MESHER_TRACE set why on stderr: for finding what the mesher does not cover yet.
fn trace<T>(why: &str) -> Option<T> {
    if std::env::var_os("SMLIB_MESHER_TRACE").is_some() {
        eprintln!("smlib mesher: {why}");
    }
    None
}

/// The mesh of the body, or None where this mesher does not cover it.
pub(crate) fn tessellate(body: &Brep, quality: &Tessellation) -> Option<MeshArrays> {
    // triangles of a bounded length or shape (textures) stay SMLib's, whose they have been
    if !(quality.chord > 0.0 && quality.curve_angle_deg > 0.0 && quality.surface_angle_deg > 0.0) || quality.max_aspect != 0.0 || quality.max_edge != 0.0 {
        return None;
    }
    let limits = Limits { chord: quality.chord, curve_angle: quality.curve_angle_deg.to_radians(), surface_angle: quality.surface_angle_deg.to_radians() };
    let faces = body.faces();
    let mut needs: HashMap<Face, FaceNeeds> = HashMap::with_capacity(faces.len());
    for face in &faces {
        needs.insert(*face, face_needs(face, &limits)?);
    }
    let mut points: Vec<Point> = Vec::new();
    let mut vertex_indices: HashMap<Vertex, u32> = HashMap::new();
    let mut samples: HashMap<Edge, edges::EdgeSamples> = HashMap::new();
    for edge in body.edges() {
        let around: Vec<FaceNeeds> = edge.faces().iter().filter_map(|face| needs.get(face).copied()).collect();
        let sampled = edges::sample_edge(&edge, &limits, &around, &mut points, &mut vertex_indices)?;
        samples.insert(edge, sampled);
    }
    let mut mesh = MeshArrays { points: Vec::new(), normals: Vec::new(), stream: Vec::new(), face_ids: Vec::new() };
    for (face_id, face) in faces.iter().enumerate() {
        let face_needs = &needs[face];
        faces::mesh_face(face, face_id as i32, face_needs, &samples, &limits, &mut points, &mut mesh).or_else(|| trace(&format!("face {face_id} ({:?}) did not mesh", face_needs.chart)))?;
    }
    mesh.points = points.iter().flat_map(|point| point.map(|coordinate| coordinate as f32)).collect();
    Some(mesh)
}

/// A face's chart and its steps, its v range told by its corners.
fn face_needs<'body>(face: &Face<'body>, limits: &Limits) -> Option<FaceNeeds<'body>> {
    let chart = Chart::for_face(face, limits)?;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for vertex in face.vertices() {
        if let Some([_, v]) = chart.parameters(vertex.point().ok()?) {
            low = low.min(v);
            high = high.max(v);
        }
    }
    if low > high {
        (low, high) = (0.0, 0.0);
    }
    Some(FaceNeeds { chart, steps: chart.steps(limits, low, high) })
}

/// The step in angle along a circle of `radius` that keeps the chord and the angle.
fn angle_step(radius: f64, limits: &Limits) -> f64 {
    let by_chord = if limits.chord < radius { 2.0 * (1.0 - limits.chord / radius).acos() } else { PI / 2.0 };
    by_chord.min(limits.surface_angle)
}
