// SPDX-License-Identifier: Apache-2.0
//! A mesher of this crate's own: planes, cones and cylinders, spheres and tori from their exact
//! shapes, other surfaces through SMLib's evaluation of them. Each edge is sampled once for both of
//! its faces, so the mesh is closed (edges.rs); each face's loops are laid out in a chart of its
//! surface (chart.rs, loops.rs) and triangulated there, constrained Delaunay, then refined where a
//! triangle strays further from the surface than the chord or bends more than the angle
//! (faces.rs), and turned slivers are mended (slivers.rs). What the body has at several places is worked
//! out once (repeats.rs), and what a caller's memory has from bodies before is not worked out again
//! (memory.rs). The chord can be one for the body, one for each face, or follow from where each piece
//! lies (near.rs). A body it does not cover (loops that do not bound a face as expected, triangles bounded
//! in length or shape) gives None and goes to SMLib's tessellator.

mod chart;
mod edges;
mod faces;
mod loops;
mod memory;
mod near;
mod outline;
mod repeats;
mod slivers;

use crate::{Bounds, Brep, Edge, Error, Face, Point, Result, Tessellation, Vertex};
use chart::Chart;
pub use memory::MeshMemory;
use memory::Recall;
use near::Grade;
pub use near::Nearness;
use repeats::Repeats;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::hash::BuildHasherDefault;

/// A face that needs more points than this is not left to SMLib's tessellator, which takes 13 KB of memory and
/// more for each of them.
const MOST_POINTS_FOR_SMLIB: usize = 300_000;

/// A tessellation as the shim's CsMesh holds one.
pub(crate) struct MeshArrays {
    pub points: Vec<f32>,
    pub normals: Vec<f32>,
    pub stream: Vec<i32>,
    pub face_ids: Vec<i32>,
    /// how many faces took over the triangles of an equal one
    pub repeated_faces: usize,
    /// how many faces were taken from the memory
    pub remembered_faces: usize,
}

/// Which chord the mesh keeps to where.
pub(crate) enum Chords<'a> {
    /// the quality's everywhere
    Same,
    /// one for each face, none finer than the quality's
    ByFace(&'a [f64]),
    /// by the place of each piece
    Near(&'a Nearness),
}

/// The tolerances asked for, angles in radians. The chord of a face can be a wider one of its own.
#[derive(Clone, Copy)]
struct Limits {
    chord: f64,
    curve_angle: f64,
    surface_angle: f64,
    /// an edge's stretch or a triangle shorter than this is no longer split for how much it bends:
    /// at a cusp, or at the tip of a face, that stays the same however small the piece
    shortest_bent: f64,
    /// samples closer than this would be one point of the mesh, which holds them as f32
    told_apart: f64,
}

impl Limits {
    fn new(body: &Brep, quality: &Tessellation) -> Option<Limits> {
        let mut furthest: f64 = 0.0;
        for vertex in body.vertices() {
            furthest = vertex.point().ok()?.iter().fold(furthest, |most, coordinate| most.max(coordinate.abs()));
        }
        let told_apart = 4.0 * f64::from(f32::EPSILON) * furthest;
        Some(Limits {
            chord: quality.chord,
            curve_angle: quality.curve_angle_deg.to_radians(),
            surface_angle: quality.surface_angle_deg.to_radians(),
            shortest_bent: told_apart.max(1e-3 * quality.chord),
            told_apart,
        })
    }

    /// The limits for another chord, where that changes what counts as short too.
    fn with_chord(&self, chord: f64) -> Limits {
        Limits { chord, shortest_bent: self.told_apart.max(1e-3 * chord), ..*self }
    }
}

/// A face's shape as the mesher lays it out, and the largest steps in its parameters its mesh may
/// take (None along a straight direction): the samples along its edges keep to them too.
#[derive(Clone, Copy)]
struct FaceNeeds<'body> {
    face: Face<'body>,
    chart: Chart<'body>,
    steps: [Option<f64>; 2],
    /// the v range of its corners, which the steps follow from
    heights: [f64; 2],
    /// its finest, where the chord follows from the place
    limits: Limits,
    grade: Option<&'body Grade>,
}

/// None, and with SMLIB_MESHER_TRACE set why on stderr: for finding what the mesher does not cover yet.
fn trace<T>(why: &str) -> Option<T> {
    if std::env::var_os("SMLIB_MESHER_TRACE").is_some() {
        eprintln!("smlib mesher: {why}");
    }
    None
}

/// The mesh of the body, or None where this mesher does not cover it. `chords`: how far the mesh may stray from
/// it where. An error where SMLib would not cover it either, for want of memory. `memory`: what was worked out for
/// bodies before, to take from and add to.
pub(crate) fn tessellate(body: &Brep, quality: &Tessellation, chords: Chords, memory: Option<&mut MeshMemory>) -> Result<Option<MeshArrays>> {
    let mut asked = 0;
    let mesh = mesh_faces(body, quality, chords, memory, &mut asked);
    if mesh.is_none() && asked > MOST_POINTS_FOR_SMLIB {
        return Err(Error::new(format!("a face needs {asked} points to be meshed as finely as this")));
    }
    Ok(mesh)
}

/// `asked`: how many points the last face that was looked at needs.
fn mesh_faces(body: &Brep, quality: &Tessellation, chords: Chords, memory: Option<&mut MeshMemory>, asked: &mut usize) -> Option<MeshArrays> {
    // triangles of a bounded length or shape (textures) stay SMLib's, whose they have been
    if !(quality.chord > 0.0 && quality.curve_angle_deg > 0.0 && quality.surface_angle_deg > 0.0) || quality.max_aspect != 0.0 || quality.max_edge != 0.0 {
        return None;
    }
    let limits = Limits::new(body, quality)?;
    let faces = body.faces();
    // by place only: each face's box, and how the chord changes over it
    let mut grades: Vec<(Grade, Bounds)> = Vec::new();
    if let Chords::Near(nearness) = chords {
        for face in &faces {
            let bounds = face.bounding_box(false).ok()?;
            grades.push((Grade::new(nearness, &bounds), bounds));
        }
    }
    let mut repeats = Repeats::new();
    let mut recall = Recall::new(memory);
    let mut needs: HashMap<Face, FaceNeeds> = HashMap::with_capacity(faces.len());
    for (index, face) in faces.iter().enumerate() {
        let (face_limits, grade) = match chords {
            Chords::Same => (limits, None),
            Chords::ByFace(chords) => (Limits { chord: chords[index].max(limits.chord), ..limits }, None),
            Chords::Near(_) => {
                let (grade, (low, high)) = &grades[index];
                (near::limits_at(Some(grade), &limits, &[*low, *high]), Some(grade))
            }
        };
        needs.insert(*face, face_needs(face, &face_limits, grade, &mut repeats, &mut recall)?);
    }
    let mut points: Vec<Point> = Vec::new();
    let mut vertex_indices: HashMap<Vertex, u32> = HashMap::new();
    let mut samples: HashMap<Edge, edges::EdgeSamples> = HashMap::new();
    for edge in body.edges() {
        let around: Vec<FaceNeeds> = edge.faces().iter().filter_map(|face| needs.get(face).copied()).collect();
        let (finest, grade) = match chords {
            Chords::Near(nearness) => {
                let (low, high) = edge.bounding_box(false).ok()?;
                let grade = Grade::new(nearness, &(low, high));
                (near::limits_at(Some(&grade), &limits, &[low, high]), Some(grade))
            }
            // both faces have its samples, so they are as fine as the finer one asks for
            _ => (around.iter().map(|needs| needs.limits).min_by(|first, second| first.chord.total_cmp(&second.chord)).unwrap_or(limits), None),
        };
        let sampled = edges::sample_edge(&edge, &finest, grade.as_ref(), &around, &mut repeats, &mut recall, &mut points, &mut vertex_indices)?;
        samples.insert(edge, sampled);
    }
    let boundary_points = points.len();
    let mut mesh = MeshArrays { points: Vec::new(), normals: Vec::new(), stream: Vec::new(), face_ids: Vec::new(), repeated_faces: 0, remembered_faces: 0 };
    for (face_id, face) in faces.iter().enumerate() {
        let face_needs = &needs[face];
        *asked = 0;
        faces::mesh_face(face, face_id as i32, face_needs, &samples, &face_needs.limits, &mut repeats, &mut recall, &mut points, &mut mesh, asked)
            .or_else(|| trace(&format!("face {face_id} ({:?}) did not mesh", face_needs.chart)))?;
    }
    mesh.repeated_faces = repeats.taken_over;
    // free-form faces run out to such tips; a body of planes and rounds can have a great many triangles
    if needs.values().any(|face_needs| matches!(face_needs.chart, Chart::Free(_))) {
        cancel_opposites(&mut mesh, boundary_points);
    }
    mesh.points = points.iter().flat_map(|point| point.map(|coordinate| coordinate as f32)).collect();
    mesh.remembered_faces = recall.finish();
    Some(mesh)
}

/// Takes out triangles between the same three points of edges that look opposite ways: two faces
/// along an edge that both cut off the same corner of it. They lie on each other and close off
/// nothing, but their sides would be shared by four triangles.
fn cancel_opposites(mesh: &mut MeshArrays, boundary_points: usize) {
    let mut between: HashMap<(u64, u64), usize, BuildHasherDefault<faces::IndexHasher>> = HashMap::default();
    let mut cancelled = vec![false; mesh.face_ids.len()];
    for (index, triangle) in mesh.stream.as_chunks::<4>().0.iter().enumerate() {
        let corners = [triangle[1], triangle[2], triangle[3]];
        if corners.iter().any(|&corner| corner as usize >= boundary_points) {
            continue;
        }
        // started at its lowest point, so that the opposite one has the other two swapped
        let lowest = (0..3).min_by_key(|&corner| corners[corner]).unwrap_or(0);
        let [first, second, third] = [0, 1, 2].map(|step| corners[(lowest + step) % 3] as u64);
        if let Some(opposite) = between.remove(&(first << 32 | third, second)) {
            cancelled[index] = true;
            cancelled[opposite] = true;
        } else {
            between.insert((first << 32 | second, third), index);
        }
    }
    if !cancelled.contains(&true) {
        return;
    }
    let kept = |index: usize| !cancelled[index];
    mesh.stream = mesh.stream.as_chunks::<4>().0.iter().enumerate().filter(|&(index, _)| kept(index)).flat_map(|(_, triangle)| triangle.iter().copied()).collect();
    mesh.normals = mesh.normals.as_chunks::<9>().0.iter().enumerate().filter(|&(index, _)| kept(index)).flat_map(|(_, normals)| normals.iter().copied()).collect();
    mesh.face_ids = mesh.face_ids.iter().enumerate().filter(|&(index, _)| kept(index)).map(|(_, &face)| face).collect();
}

/// A face's chart and its steps, its v range told by its corners.
fn face_needs<'body>(face: &Face<'body>, limits: &Limits, grade: Option<&'body Grade>, repeats: &mut Repeats<'body>, recall: &mut Recall<'body, '_>) -> Option<FaceNeeds<'body>> {
    let chart = Chart::for_face(face, limits, repeats, recall)?;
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
    Some(FaceNeeds { face: *face, chart, steps: chart.steps(limits, low, high), heights: [low, high], limits: *limits, grade })
}

/// The step in angle along a circle of `radius` that keeps the chord and the angle.
fn angle_step(radius: f64, limits: &Limits) -> f64 {
    let by_chord = if limits.chord < radius { 2.0 * (1.0 - limits.chord / radius).acos() } else { PI / 2.0 };
    by_chord.min(limits.surface_angle)
}
