// SPDX-License-Identifier: Apache-2.0
//! The samples along each edge, taken once for both of its faces: fine enough for the curve's
//! chord and angle, and for the steps each face's mesh takes across it.

use super::{FaceNeeds, Limits};
use crate::analytic::{cross, dot, length, subtract};
use crate::{Edge, Point, Vector, Vertex};
use std::cell::RefCell;
use std::collections::HashMap;

/// samples one edge may take
const EDGE_SAMPLES: usize = 20_000;
/// halvings of one stretch of an edge, at most
const DEPTH: u32 = 30;

/// An edge's samples in the order of its parameter: indices into the mesh's points.
pub(super) struct EdgeSamples {
    pub(super) indices: Vec<u32>,
}

/// Whether the curve from `start` over `middle` to `end` needs a sample between them: for its chord
/// and angle, or for a face along it whose parameters it crosses in larger steps than that face's
/// mesh takes.
pub(super) fn needs_split(start: Point, middle: Point, end: Point, limits: &Limits, around: &[FaceNeeds]) -> bool {
    let chord = subtract(end, start);
    let span = length(chord);
    let to_middle = subtract(middle, start);
    let off = if span > 0.0 { length(cross(to_middle, chord)) / span } else { length(to_middle) };
    if off > limits.chord {
        return true;
    }
    // the curve turns about twice the angle between its two half chords
    let after = subtract(end, middle);
    let (first, second) = (length(to_middle), length(after));
    if first > 0.0 && second > 0.0 && 2.0 * (dot(to_middle, after) / (first * second)).clamp(-1.0, 1.0).acos() > limits.curve_angle {
        return true;
    }
    around.iter().any(|needs| needs.chart.too_far_apart(start, end, needs.steps, limits.chord))
}

/// Where a sample of an edge lies in each of its faces: the parameters there and the surface's unit
/// normal, for each free-form face (None for the others).
type FaceSpots = Vec<Option<([f64; 2], Vector)>>;

/// One edge being sampled, with the parameters and normals of its free-form faces at its samples
/// so far, by the sample's parameter.
struct EdgeWalk<'walk, 'body> {
    edge: &'walk Edge<'body>,
    limits: &'walk Limits,
    around: &'walk [FaceNeeds<'body>],
    free_normals: RefCell<HashMap<u64, FaceSpots>>,
}

impl EdgeWalk<'_, '_> {
    /// The parameters and normals of the edge's free-form faces at a sample (None for its other
    /// faces), found from those at `near`, a sample next to it, where there are any.
    fn free_normals_at(&self, sample: (f64, Point), near: Option<&FaceSpots>) -> FaceSpots {
        let key = sample.0.to_bits();
        if let Some(normals) = self.free_normals.borrow().get(&key) {
            return normals.clone();
        }
        let normals: FaceSpots = self
            .around
            .iter()
            .enumerate()
            .map(|(index, needs)| {
                let guess = near.and_then(|near| near[index]).map(|(at, _)| at);
                needs.chart.free_normal_at(sample.1, guess, self.limits.chord)
            })
            .collect();
        self.free_normals.borrow_mut().insert(key, normals.clone());
        normals
    }

    /// Whether a free-form face's normal turns by more than the surface angle from `start` over
    /// `middle` to `end`: its triangles along the edge could not keep to the angle.
    fn free_face_turns(&self, start: (f64, Point), middle: (f64, Point), end: (f64, Point)) -> bool {
        if !self.around.iter().any(|needs| needs.chart.normal_follows_parameters()) {
            return false;
        }
        let turns = |first: &FaceSpots, second: &FaceSpots| {
            first.iter().zip(second).any(|pair| match pair {
                (Some((_, first)), Some((_, second))) => dot(*first, *second).clamp(-1.0, 1.0).acos() > self.limits.surface_angle,
                _ => false,
            })
        };
        // a normal that swings away and back between the ends shows it only in the middle
        let from = self.free_normals_at(start, None);
        let between = self.free_normals_at(middle, Some(&from));
        let to = self.free_normals_at(end, Some(&between));
        turns(&from, &between) || turns(&between, &to)
    }

    /// The samples after `start` up to `end`, halving the stretch while it needs it.
    fn refine(&self, start: (f64, Point), end: (f64, Point), depth: u32, samples: &mut Vec<(f64, Point)>) -> Option<()> {
        let at = |share: f64| -> Option<(f64, Point)> {
            let parameter = start.0 + share * (end.0 - start.0);
            Some((parameter, self.edge.point_at(parameter).ok()?))
        };
        let middle = at(0.5)?;
        let mut split = needs_split(start.1, middle.1, end.1, self.limits, self.around) || self.free_face_turns(start, middle, end);
        if !split && depth == 0 {
            // a curve that swings to both sides of its chord shows it only at its quarters
            let (quarter, three_quarters) = (at(0.25)?, at(0.75)?);
            split = needs_split(start.1, quarter.1, middle.1, self.limits, self.around) || needs_split(middle.1, three_quarters.1, end.1, self.limits, self.around);
        }
        if depth < DEPTH && split {
            self.refine(start, middle, depth + 1, samples)?;
            self.refine(middle, end, depth + 1, samples)?;
        } else {
            samples.push(end);
        }
        (samples.len() <= EDGE_SAMPLES).then_some(())
    }
}

/// The index of a vertex's point, added on first sight.
fn vertex_index<'body>(vertex: Vertex<'body>, points: &mut Vec<Point>, vertex_indices: &mut HashMap<Vertex<'body>, u32>) -> Option<u32> {
    if let Some(&index) = vertex_indices.get(&vertex) {
        return Some(index);
    }
    let index = points.len() as u32;
    points.push(vertex.point().ok()?);
    vertex_indices.insert(vertex, index);
    Some(index)
}

/// An edge's samples, its ends its vertices' points, the points between added to `points`.
pub(super) fn sample_edge<'body>(edge: &Edge<'body>, limits: &Limits, around: &[FaceNeeds], points: &mut Vec<Point>, vertex_indices: &mut HashMap<Vertex<'body>, u32>) -> Option<EdgeSamples> {
    let (first, last) = edge.parameter_range().ok()?;
    if first.is_nan() || last.is_nan() || last <= first {
        return None;
    }
    let (Some(start), Some(end)) = edge.vertices() else {
        return None;
    };
    let (first_point, last_point) = (edge.point_at(first).ok()?, edge.point_at(last).ok()?);
    let (start_point, end_point) = (start.point().ok()?, end.point().ok()?);
    let start_first = length(subtract(first_point, start_point)) + length(subtract(last_point, end_point)) <= length(subtract(first_point, end_point)) + length(subtract(last_point, start_point));
    let (first_vertex, last_vertex) = if start_first { (start, end) } else { (end, start) };
    let mut corners = vec![(first, first_point)];
    if start == end {
        // a closed edge: its ends meet, so its chord says nothing; an edge at a pole: nothing between
        let middle = edge.point_at(0.5 * (first + last)).ok()?;
        if length(subtract(middle, first_point)) <= 16.0 * f64::EPSILON * (1.0 + length(first_point)) {
            let index = vertex_index(first_vertex, points, vertex_indices)?;
            return Some(EdgeSamples { indices: vec![index, index] });
        }
        for piece in 1..4 {
            let parameter = first + (last - first) * piece as f64 / 4.0;
            corners.push((parameter, edge.point_at(parameter).ok()?));
        }
    }
    corners.push((last, last_point));
    let walk = EdgeWalk { edge, limits, around, free_normals: RefCell::new(HashMap::new()) };
    let mut samples = vec![corners[0]];
    for pair in corners.windows(2) {
        walk.refine(pair[0], pair[1], 0, &mut samples)?;
    }
    let mut indices = Vec::with_capacity(samples.len());
    indices.push(vertex_index(first_vertex, points, vertex_indices)?);
    for &(_, point) in &samples[1..samples.len() - 1] {
        indices.push(points.len() as u32);
        points.push(point);
    }
    indices.push(vertex_index(last_vertex, points, vertex_indices)?);
    Some(EdgeSamples { indices })
}
