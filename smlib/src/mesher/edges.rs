// SPDX-License-Identifier: Apache-2.0
//! The samples along each edge, taken once for both of its faces: fine enough for the curve's
//! chord and angle, and for the steps each face's mesh takes across it.

use super::chart::{Chart, Side};
use super::memory::Recall;
use super::near::{limits_at, Grade};
use super::repeats::{Between, Repeats};
use super::{FaceNeeds, Limits};
use crate::analytic::{cross, dot, length, subtract};
use crate::{Edge, Face, Point, Vector, Vertex};
use std::cell::RefCell;
use std::collections::HashMap;

/// samples one edge may take
const EDGE_SAMPLES: usize = 20_000;
/// halvings of one stretch of an edge, at most
const DEPTH: u32 = 30;

/// where between the ends of a stretch, beside its middle, the curve is held against the chord
const OFF_MIDDLE: [f64; 4] = [0.25, 1.0 / 3.0, 2.0 / 3.0, 0.75];

/// An edge's samples in the order of its parameter: indices into the mesh's points, and their
/// parameters in those of its faces that have the edge for a side of their domain.
pub(super) struct EdgeSamples<'body> {
    pub(super) indices: Vec<u32>,
    pub(super) parameters: Vec<(Face<'body>, Vec<[f64; 2]>)>,
}

/// Whether a stretch of a curve is too short for its angle to count. At a cusp the curve turns round
/// however short the stretch, and so does the normal of a face that runs out to a tip there: halved
/// for that on and on, the stretch would give samples that fall together.
fn is_too_short_to_bend(start: Point, middle: Point, end: Point, limits: &Limits) -> bool {
    length(subtract(middle, start)) + length(subtract(end, middle)) < limits.shortest_bent
}

/// How far a point lies off the chord from `start` to `end`.
fn distance_from_chord(point: Point, start: Point, end: Point) -> f64 {
    let chord = subtract(end, start);
    let (span, to_point) = (length(chord), subtract(point, start));
    if span > 0.0 { length(cross(to_point, chord)) / span } else { length(to_point) }
}

/// Whether the curve from `start` over `middle` to `end` needs a sample between them: for its chord
/// and angle, or for a face along it whose parameters it crosses in larger steps than that face's
/// mesh takes.
pub(super) fn needs_split(start: Point, middle: Point, end: Point, limits: &Limits, around: &[FaceNeeds]) -> bool {
    if is_too_short_to_bend(start, middle, end, limits) {
        return false;
    }
    if distance_from_chord(middle, start, end) > limits.chord {
        return true;
    }
    // the curve turns about twice the angle between its two half chords
    let (to_middle, after) = (subtract(middle, start), subtract(end, middle));
    let (first, second) = (length(to_middle), length(after));
    if first > 0.0 && second > 0.0 && 2.0 * (dot(to_middle, after) / (first * second)).clamp(-1.0, 1.0).acos() > limits.curve_angle {
        return true;
    }
    around.iter().any(|needs| {
        // where the chord follows from the place, the face's steps follow from that of this stretch
        let steps = if needs.grade.is_some() { needs.chart.steps(limits, needs.heights[0], needs.heights[1]) } else { needs.steps };
        needs.chart.too_far_apart(start, end, steps, limits.chord)
    })
}

/// Where a sample of an edge lies in each of its faces: the parameters there and the surface's unit
/// normal, for each free-form face (None for the others).
type FaceSpots = Vec<Option<([f64; 2], Vector)>>;

/// One edge being sampled, with the parameters and normals of its free-form faces at its samples
/// so far, by the sample's parameter.
struct EdgeWalk<'walk, 'body> {
    edge: &'walk Edge<'body>,
    range: (f64, f64),
    limits: &'walk Limits,
    grade: Option<&'walk Grade>,
    around: &'walk [FaceNeeds<'body>],
    /// the side of each face's domain that the edge runs along
    sides: Vec<Option<Side>>,
    free_normals: RefCell<HashMap<u64, FaceSpots>>,
}

impl EdgeWalk<'_, '_> {
    /// The limits for a stretch of the edge.
    fn limits_for(&self, start: Point, middle: Point, end: Point) -> Limits {
        limits_at(self.grade, self.limits, &[start, middle, end])
    }

    fn needs_split(&self, start: Point, middle: Point, end: Point) -> bool {
        needs_split(start, middle, end, &self.limits_for(start, middle, end), self.around)
    }

    /// How far along the edge a parameter is, from 0 to 1.
    fn share_of(&self, parameter: f64) -> f64 {
        (parameter - self.range.0) / (self.range.1 - self.range.0)
    }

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
                let known = self.sides[index].map(|side| side.at(self.share_of(sample.0)));
                needs.chart.free_normal_at(sample.1, known, guess, self.limits.chord)
            })
            .collect();
        self.free_normals.borrow_mut().insert(key, normals.clone());
        normals
    }

    /// Whether a free-form face's normal turns by more than the surface angle from `start` over
    /// `middle` to `end`: its triangles along the edge could not keep to the angle.
    fn free_face_turns(&self, start: (f64, Point), middle: (f64, Point), end: (f64, Point)) -> bool {
        let stretch = self.limits_for(start.1, middle.1, end.1);
        if !self.around.iter().any(|needs| needs.chart.normal_follows_parameters()) || is_too_short_to_bend(start.1, middle.1, end.1, &stretch) {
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
        let mut split = self.needs_split(start.1, middle.1, end.1) || self.free_face_turns(start, middle, end);
        if !split && depth == 0 {
            // a curve that swings to both sides of its chord shows it only at its quarters
            let (quarter, three_quarters) = (at(0.25)?, at(0.75)?);
            split = self.needs_split(start.1, quarter.1, middle.1) || self.needs_split(middle.1, three_quarters.1, end.1);
        }
        let is_beside_free_form = || self.around.iter().any(|needs| matches!(needs.chart, Chart::Free(_)));
        let stretch = self.limits_for(start.1, middle.1, end.1);
        if !split && is_beside_free_form() && !is_too_short_to_bend(start.1, middle.1, end.1, &stretch) {
            // where a curve bends more towards one end, it strays most from its chord off its middle;
            // the lines and circles between planes and rounds do not
            for share in OFF_MIDDLE {
                split |= distance_from_chord(at(share)?.1, start.1, end.1) > stretch.chord;
            }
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
#[allow(clippy::too_many_arguments)]
pub(super) fn sample_edge<'body>(
    edge: &Edge<'body>,
    limits: &Limits,
    grade: Option<&Grade>,
    around: &[FaceNeeds<'body>],
    repeats: &mut Repeats,
    recall: &mut Recall<'body, '_>,
    points: &mut Vec<Point>,
    vertex_indices: &mut HashMap<Vertex<'body>, u32>,
) -> Option<EdgeSamples<'body>> {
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
    if start == end {
        // an edge at a pole: nothing between its ends
        let middle = edge.point_at(0.5 * (first + last)).ok()?;
        if length(subtract(middle, first_point)) <= 16.0 * f64::EPSILON * (1.0 + length(first_point)) {
            let index = vertex_index(first_vertex, points, vertex_indices)?;
            return Some(EdgeSamples { indices: vec![index, index], parameters: Vec::new() });
        }
    }
    let ends = [(first, first_point), (last, last_point)];
    let sample = || sample_between(edge, limits, grade, around, ends, start == end);
    // equal edges are sampled alike only where the chord is one for all of each
    let between = if grade.is_some_and(|grade| !grade.is_even()) { sample()? } else { repeats.between_ends(edge, around, || recall.between_ends(edge, limits, around, ends, start == end, sample))? };
    let mut indices = Vec::with_capacity(between.points.len() + 2);
    indices.push(vertex_index(first_vertex, points, vertex_indices)?);
    for point in between.points {
        indices.push(points.len() as u32);
        points.push(point);
    }
    indices.push(vertex_index(last_vertex, points, vertex_indices)?);
    let parameters = between.parameters.into_iter().map(|(index, known)| (around[index].face, known)).collect();
    Some(EdgeSamples { indices, parameters })
}

/// The samples of an edge between its ends, each given with its parameter.
fn sample_between(edge: &Edge, limits: &Limits, grade: Option<&Grade>, around: &[FaceNeeds], [start, end]: [(f64, Point); 2], is_closed: bool) -> Option<Between> {
    let (first, last) = (start.0, end.0);
    let mut corners = vec![start];
    if is_closed {
        // its ends meet, so its chord says nothing
        for piece in 1..4 {
            let parameter = first + (last - first) * piece as f64 / 4.0;
            corners.push((parameter, edge.point_at(parameter).ok()?));
        }
    }
    corners.push(end);
    let sides = around.iter().map(|needs| needs.chart.side_along(edge, limits)).collect();
    let walk = EdgeWalk { edge, range: (first, last), limits, grade, around, sides, free_normals: RefCell::new(HashMap::new()) };
    let mut samples = vec![corners[0]];
    for pair in corners.windows(2) {
        walk.refine(pair[0], pair[1], 0, &mut samples)?;
    }
    let parameters = around.iter().zip(&walk.sides).enumerate().filter_map(|(index, (needs, side))| {
        let known: Vec<[f64; 2]> = samples.iter().map(|&(parameter, _)| side.map(|side| side.at(walk.share_of(parameter)))).collect::<Option<_>>()?;
        let mut placed = known.iter().zip(&samples);
        placed.all(|(&at, &(_, point))| needs.chart.lies_at(at, point, limits)).then_some((index, known))
    });
    let parameters = parameters.collect();
    Some(Between { points: samples[1..samples.len() - 1].iter().map(|&(_, point)| point).collect(), parameters })
}
