// SPDX-License-Identifier: Apache-2.0
//! One face meshed in its parameters: its loops as constraints of a Delaunay triangulation, points
//! seeded a step apart inside them, triangles split where they stray from the exact surface or
//! bend too much, and those inside the loops written out turned to the face's outside.

use super::chart::Chart;
use super::edges::{self, EdgeSamples};
use super::loops::{self, Boundary};
use super::outline::{Outline, Segment};
use super::{trace, FaceNeeds, Limits, MeshArrays};
use crate::analytic::{self, dot};
use crate::{Edge, Face, Point, Vector};
use spade::handles::{FixedFaceHandle, FixedVertexHandle, InnerTag};
use spade::{ConstrainedDelaunayTriangulation, HasPosition, Point2, Triangulation};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// points one face may take
const FACE_POINTS: usize = 200_000;
/// rounds of refinement per face: a face not done by then goes to SMLib; a split that leaves its
/// neighbour to be split next may walk round a face a triangle a round
const REFINE_ROUNDS: usize = 400;
/// halvings of a band's cut, at most
const CUT_DEPTH: u32 = 20;

/// A point of a face's triangulation: where it lies in the face's scaled parameters, and its index
/// into the face's own lists.
#[derive(Clone, Copy)]
struct Site {
    position: Point2<f64>,
    local: usize,
}

impl HasPosition for Site {
    type Scalar = f64;
    fn position(&self) -> Point2<f64> {
        self.position
    }
}

/// A face's triangulation as it is built: its chart, its points' parameters, their indices into the
/// mesh's points and the surface's normals there, and the scales that lay the parameters out in the
/// triangulation's plane.
struct FaceMesh<'body> {
    chart: Chart<'body>,
    cdt: ConstrainedDelaunayTriangulation<Site>,
    parameters: Vec<[f64; 2]>,
    globals: Vec<u32>,
    normals: Vec<Vector>,
    scales: [f64; 2],
    /// the boundary's points by position, each placed once
    placed: HashMap<(u64, u64), FixedVertexHandle>,
    segments: Vec<Segment>,
}

impl FaceMesh<'_> {
    /// Where parameters lie in the triangulation's plane; a coordinate too small for it there 0.
    fn scaled(&self, parameters: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|axis| {
            let coordinate = parameters[axis] * self.scales[axis];
            if coordinate.abs() < 1e-30 {
                0.0
            } else {
                coordinate
            }
        })
    }

    /// A point of the boundary: placed once, the same handle where it comes again with the same index.
    fn place(&mut self, parameters: [f64; 2], global: u32) -> Option<FixedVertexHandle> {
        let [x, y] = self.scaled(parameters);
        let key = (x.to_bits(), y.to_bits());
        if let Some(&handle) = self.placed.get(&key) {
            return (self.globals[self.cdt.vertex(handle).data().local] == global).then_some(handle);
        }
        let normal = self.chart.normal(parameters[0], parameters[1]);
        let handle = self.insert(parameters, global, normal)?;
        self.placed.insert(key, handle);
        Some(handle)
    }

    fn insert(&mut self, parameters: [f64; 2], global: u32, normal: Vector) -> Option<FixedVertexHandle> {
        if !normal.iter().all(|coordinate| coordinate.is_finite()) {
            return None;
        }
        let [x, y] = self.scaled(parameters);
        let before = self.cdt.num_vertices();
        let handle = self.cdt.insert(Site { position: Point2::new(x, y), local: self.parameters.len() }).ok()?;
        if self.cdt.num_vertices() == before || self.parameters.len() >= FACE_POINTS {
            return None;
        }
        self.parameters.push(parameters);
        self.globals.push(global);
        self.normals.push(normal);
        Some(handle)
    }

    /// A point inside the face, on the surface, with the surface's normal there.
    fn add_inside(&mut self, parameters: [f64; 2], (point, normal): (Point, Vector), points: &mut Vec<Point>) -> Option<FixedVertexHandle> {
        if !point.iter().all(|coordinate| coordinate.is_finite()) {
            return None;
        }
        let handle = self.insert(parameters, points.len() as u32, normal)?;
        points.push(point);
        Some(handle)
    }

    /// A line of the boundary through these points, each kept as a constraint.
    fn constrain(&mut self, line: &[([f64; 2], u32)]) -> Option<()> {
        let mut previous: Option<FixedVertexHandle> = None;
        for &(parameters, global) in line {
            let handle = self.place(parameters, global)?;
            if let Some(from) = previous.filter(|&from| from != handle) {
                if !self.cdt.can_add_constraint(from, handle) {
                    return None;
                }
                self.cdt.add_constraint(from, handle);
            }
            previous = Some(handle);
        }
        for pair in line.windows(2) {
            self.segments.push([self.scaled(pair[0].0), self.scaled(pair[1].0)]);
        }
        Some(())
    }
}

/// The face's triangles added to the mesh, or None where this mesher does not cover the face.
pub(super) fn mesh_face(face: &Face, face_id: i32, needs: &FaceNeeds, samples: &HashMap<Edge, EdgeSamples>, limits: &Limits, points: &mut Vec<Point>, mesh: &mut MeshArrays) -> Option<()> {
    let shape = &needs.chart;
    let boundary = loops::boundary(face, needs, samples, limits, points)?;
    let (low, high) = (boundary.low, boundary.high);
    let steps = shape.steps(limits, low[1], high[1]);
    let scales = if let Some(lengths) = shape.lengths() {
        match steps {
            // a free-form surface that bends both ways: one step across in each direction, so the
            // seeds' grid is square in the triangulation and its triangles join near points
            [Some(step_u), Some(step_v)] => [1.0 / step_u, 1.0 / step_v],
            // otherwise its parameters stretched to about their lengths in space
            _ => lengths,
        }
    } else {
        match steps {
            // a plane: its own lengths, for even triangles
            [None, None] => [1.0, 1.0],
            // the straight direction of a cone or cylinder squeezed, so that triangles join each point
            // to those across from it in the curved direction (its rulings) rather than along it
            [Some(step), None] => [1.0 / step, 0.25 / (high[1] - low[1]).max(1e-9)],
            [None, Some(step)] => [0.25 / (high[0] - low[0]).max(1e-9), 1.0 / step],
            // one step across in each direction
            [Some(step_u), Some(step_v)] => [1.0 / step_u, 1.0 / step_v],
        }
    };
    if !scales.iter().all(|scale| scale.is_finite() && *scale > 0.0) {
        return None;
    }
    let mut face_mesh = FaceMesh {
        chart: *shape,
        cdt: ConstrainedDelaunayTriangulation::new(),
        parameters: Vec::new(),
        globals: Vec::new(),
        normals: Vec::new(),
        scales,
        placed: HashMap::new(),
        segments: Vec::new(),
    };
    constrain_boundary(&mut face_mesh, shape, limits, &boundary, points)?;
    seed(&mut face_mesh, shape, steps, low, high, limits, points)?;
    refine(&mut face_mesh, shape, limits, points)?;
    unfolded(&face_mesh, shape, points)?;
    let sense = sense(face, shape)?;
    write_out(&face_mesh, sense, face_id, mesh);
    Some(())
}

/// The loops as constraints, and a band's cut twice, a turn apart, its points shared.
fn constrain_boundary(face_mesh: &mut FaceMesh, shape: &Chart, limits: &Limits, boundary: &Boundary, points: &mut Vec<Point>) -> Option<()> {
    for layout in &boundary.layouts {
        face_mesh.constrain(&layout.polyline())?;
    }
    if let Some(cut) = &boundary.cut {
        let mut along = Vec::new();
        sample_cut(shape, limits, cut.start, cut.end, 0, &mut along);
        let mut line = vec![(cut.start, cut.start_global)];
        for at in along {
            line.push((at, points.len() as u32));
            points.push(shape.point(at[0], at[1]));
        }
        line.push((cut.end, cut.end_global));
        face_mesh.constrain(&line)?;
        let turned: Vec<([f64; 2], u32)> = line.iter().map(|&(at, global)| ([at[0] + cut.turn, at[1]], global)).collect();
        face_mesh.constrain(&turned)?;
    }
    Some(())
}

/// Points along a straight line in parameters from `start` to `end`, the ends left out, as many as
/// the chord and the angle ask for.
fn sample_cut(shape: &Chart, limits: &Limits, start: [f64; 2], end: [f64; 2], depth: u32, samples: &mut Vec<[f64; 2]>) {
    let middle = [0.5 * (start[0] + end[0]), 0.5 * (start[1] + end[1])];
    let (first, centre, last) = (shape.point(start[0], start[1]), shape.point(middle[0], middle[1]), shape.point(end[0], end[1]));
    let normals_part = dot(shape.normal(start[0], start[1]), shape.normal(end[0], end[1])).clamp(-1.0, 1.0).acos() > limits.surface_angle;
    if depth < CUT_DEPTH && (edges::needs_split(first, centre, last, limits, &[]) || normals_part) {
        sample_cut(shape, limits, start, middle, depth + 1, samples);
        samples.push(middle);
        sample_cut(shape, limits, middle, end, depth + 1, samples);
    }
}

/// Points inside the face a step apart, so refinement starts near done: where the face bends both
/// ways, on a grid in its parameters (tori) or in rings round the middle of its chart (spheres).
fn seed(face_mesh: &mut FaceMesh, shape: &Chart, steps: [Option<f64>; 2], low: [f64; 2], high: [f64; 2], limits: &Limits, points: &mut Vec<Point>) -> Option<()> {
    let [Some(step_u), Some(step_v)] = steps else {
        return Some(());
    };
    let outline = Outline::new(std::mem::take(&mut face_mesh.segments));
    let reach = [low, high, [low[0], high[1]], [high[0], low[1]]].iter().map(|corner| corner[0].hypot(corner[1])).fold(0.0, f64::max);
    if let Some(seeds) = shape.sphere_seeds(step_u, reach) {
        if seeds.len() > FACE_POINTS {
            return None;
        }
        for (parameters, room) in seeds {
            let at = face_mesh.scaled(parameters);
            if outline.inside(at) && outline.clear_of(at, 0.4 * room * face_mesh.scales[0]) {
                face_mesh.add_inside(parameters, shape.point_and_normal(parameters[0], parameters[1]), points)?;
            }
        }
        return Some(());
    }
    let columns = shape.seed_lines(0, step_u, low, high, limits);
    let rows = shape.seed_lines(1, step_v, low, high, limits);
    if columns.len() * rows.len() > FACE_POINTS {
        return None;
    }
    let (column_rooms, row_rooms) = (rooms(&columns, low[0], high[0]), rooms(&rows, low[1], high[1]));
    for (&v, row_room) in rows.iter().zip(&row_rooms) {
        for (&u, column_room) in columns.iter().zip(&column_rooms) {
            let parameters = [u, v];
            let at = face_mesh.scaled(parameters);
            let keep_off = 0.4 * (column_room * face_mesh.scales[0]).min(row_room * face_mesh.scales[1]);
            if outline.inside(at) && outline.clear_of(at, keep_off) {
                face_mesh.add_inside(parameters, shape.point_and_normal(parameters[0], parameters[1]), points)?;
            }
        }
    }
    Some(())
}

/// The room round each of the grid's lines: the nearer of its neighbours, the ends counted as such.
fn rooms(lines: &[f64], low: f64, high: f64) -> Vec<f64> {
    (0..lines.len())
        .map(|index| {
            let before = if index == 0 { low } else { lines[index - 1] };
            let after = lines.get(index + 1).copied().unwrap_or(high);
            (lines[index] - before).min(after - lines[index])
        })
        .collect()
}

/// The triangles inside the face's loops, by face index: a step across a loop's segment goes in or out.
fn inside_triangles(cdt: &ConstrainedDelaunayTriangulation<Site>) -> Vec<bool> {
    let mut state: Vec<Option<bool>> = vec![None; cdt.num_all_faces()];
    let mut stack = Vec::new();
    for edge in cdt.convex_hull() {
        let inner = if edge.face().is_outer() { edge.rev().face() } else { edge.face() };
        if let Some(inner) = inner.as_inner() {
            let index = inner.fix().index();
            if state[index].is_none() {
                state[index] = Some(edge.as_undirected().data().is_constraint_edge());
                stack.push(inner.fix());
            }
        }
    }
    while let Some(fixed) = stack.pop() {
        let inside = state[fixed.index()].unwrap_or(false);
        for edge in cdt.face(fixed).adjacent_edges() {
            let Some(neighbour) = edge.rev().face().as_inner() else {
                continue;
            };
            let index = neighbour.fix().index();
            if state[index].is_none() {
                state[index] = Some(inside != edge.as_undirected().data().is_constraint_edge());
                stack.push(neighbour.fix());
            }
        }
    }
    state.into_iter().map(|inside| inside.unwrap_or(false)).collect()
}

/// Below this share of the chord a triangle's tilt is no longer checked.
const SMALLEST_TILTING: f64 = 1e-3;
/// Twice a triangle's area over its longest side squared below which it counts as a line (its
/// smallest angle under about half a degree): its normal says little, its chord bounds it.
const FLATTEST_TILTING: f64 = 1e-2;

/// Whether a triangle's corners lie on one line in the parameters but for rounding: points split
/// off along one line of the triangulation. Such a triangle fills only the sliver between that
/// line's chords on the surface; the chord bounds it, and a point put in for its tilt would only
/// make more of them.
fn flat_in_parameters(corners: [[f64; 2]; 3]) -> bool {
    let sides = [0, 1, 2].map(|side| [corners[(side + 1) % 3][0] - corners[side][0], corners[(side + 1) % 3][1] - corners[side][1]]);
    let longest = sides.iter().map(|side| side[0] * side[0] + side[1] * side[1]).fold(0.0, f64::max);
    (sides[0][0] * sides[1][1] - sides[0][1] * sides[1][0]).abs() <= FLAT_IN_PARAMETERS * longest
}

/// Twice a triangle's area in the parameters over its longest side squared below which its
/// corners count as on one line.
const FLAT_IN_PARAMETERS: f64 = 1e-9;

/// Where to put a point into a triangle that strays from the surface by more than the chord or
/// bends more than the angle; None when it fits. `constrained[i]` tells whether the side from
/// corner i to corner i + 1 lies on the boundary, which keeps its points.
fn split_point(shape: &Chart, limits: &Limits, triangle: &Triangle, sides: &mut SideDeviations) -> Option<[f64; 2]> {
    let Triangle { locals, corners, spots, normals, constrained } = *triangle;
    let mut worst: Option<(f64, [f64; 2])> = None;
    // the longest side in space (squared), its middle in the parameters, whether it is the boundary
    let mut longest: Option<(f64, [f64; 2], bool)> = None;
    for (side, &on_boundary) in constrained.iter().enumerate() {
        let (first, second) = (side, (side + 1) % 3);
        let middle = [0.5 * (corners[first][0] + corners[second][0]), 0.5 * (corners[first][1] + corners[second][1])];
        let along = analytic::subtract(spots[second], spots[first]);
        let span = dot(along, along);
        if longest.is_none_or(|(largest, _, _)| span > largest) {
            longest = Some((span, middle, on_boundary));
        }
        if on_boundary {
            continue;
        }
        let key = (locals[first].min(locals[second]), locals[first].max(locals[second]));
        let off = *sides.entry(key).or_insert_with(|| shape.deviation(middle, [0, 1, 2].map(|axis| 0.5 * (spots[first][axis] + spots[second][axis]))));
        if off > limits.chord && worst.is_none_or(|(largest, _)| off > largest) {
            worst = Some((off, middle));
        }
    }
    let centre = [(corners[0][0] + corners[1][0] + corners[2][0]) / 3.0, (corners[0][1] + corners[1][1] + corners[2][1]) / 3.0];
    let off = shape.deviation(centre, [0, 1, 2].map(|axis| (spots[0][axis] + spots[1][axis] + spots[2][axis]) / 3.0));
    if off > limits.chord && worst.is_none_or(|(largest, _)| off > largest) {
        worst = Some((off, centre));
    }
    if let Some((_, at)) = worst {
        return Some(at);
    }
    // the triangle's own normal against the surface's at its corners: how far the flat triangle
    // tilts away from the surface; a triangle far below the chord or nearly a line has no normal
    // worth the name, only rounding
    let (longest_side, middle, on_boundary) = longest?;
    if longest_side < (SMALLEST_TILTING * limits.chord).powi(2) || flat_in_parameters(corners) {
        return None;
    }
    let across = analytic::cross(analytic::subtract(spots[1], spots[0]), analytic::subtract(spots[2], spots[0]));
    let toward = [0, 1, 2].map(|axis| normals[0][axis] + normals[1][axis] + normals[2][axis]);
    if dot(across, across) < (FLATTEST_TILTING * longest_side).powi(2) {
        return None;
    }
    let facet = analytic::normalized(across);
    let facet = if dot(facet, toward) < 0.0 { facet.map(|coordinate| -coordinate) } else { facet };
    let limit = limits.surface_angle.cos();
    // where the surface's normals at the corners agree within the angle, a tilt comes from the
    // triangle's shape (thin across a bend), which a point on its longest side does not mend
    let corners_part = (0..3).any(|corner| dot(normals[corner], normals[(corner + 1) % 3]) < limit);
    if corners_part && normals.iter().any(|&normal| dot(facet, normal) < limit) {
        // split across its longest side; where that is the boundary (sampled for the chord and
        // the angle already), a point inside would only make a flatter triangle that tilts more
        return (!on_boundary).then_some(middle);
    }
    None
}

/// A triangle being looked at: its corners' indices into the face's lists, their parameters, their
/// points, the surface's normals there, and which of its sides (from corner i to i + 1) are boundary.
struct Triangle {
    locals: [usize; 3],
    corners: [[f64; 2]; 3],
    spots: [Point; 3],
    normals: [Vector; 3],
    constrained: [bool; 3],
}

/// How far the middle of each side looked at lies from the surface, by its corners' indices: a
/// side shared by two triangles is measured once.
type SideDeviations = HashMap<(usize, usize), f64, BuildHasherDefault<IndexHasher>>;

/// A hasher for small indices: multiply and rotate, no defence against chosen keys needed here.
#[derive(Default)]
struct IndexHasher(u64);

impl Hasher for IndexHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

/// Whether a new point lies within a small share of the chord of a triangle's corner.
fn lands_on_a_corner(point: Point, spots: [Point; 3], limits: &Limits) -> bool {
    let near = (SMALLEST_TILTING * limits.chord).powi(2);
    spots.iter().any(|&spot| {
        let apart = analytic::subtract(point, spot);
        dot(apart, apart) < near
    })
}

/// Points added where triangles stray or bend too much, round after round, until none do; None
/// where some still do after the last round.
fn refine(face_mesh: &mut FaceMesh, shape: &Chart, limits: &Limits, points: &mut Vec<Point>) -> Option<()> {
    if shape.is_flat() {
        return Some(());
    }
    // the triangles to look at: at first all inside the loops, then only those round the points
    // added in the round before (every triangle a point changes has it for a corner); the others
    // were found close enough to the surface, and stay so while they stand
    let mut fresh: Option<Vec<FixedFaceHandle<InnerTag>>> = None;
    let mut sides = SideDeviations::default();
    for _ in 0..REFINE_ROUNDS {
        let triangles = fresh.take().unwrap_or_else(|| {
            let inside = inside_triangles(&face_mesh.cdt);
            face_mesh.cdt.inner_faces().map(|triangle| triangle.fix()).filter(|fixed| inside[fixed.index()]).collect()
        });
        let mut wanted: Vec<([f64; 2], (Point, Vector))> = Vec::new();
        let mut seen: HashSet<(u64, u64)> = HashSet::new();
        for fixed in triangles {
            let triangle = face_mesh.cdt.face(fixed);
            let locals = triangle.vertices().map(|vertex| vertex.data().local);
            let corners = locals.map(|local| face_mesh.parameters[local]);
            let spots = locals.map(|local| points[face_mesh.globals[local] as usize]);
            // adjacent_edges()[i] runs from vertices()[i] to vertices()[i + 1]
            let constrained = triangle.adjacent_edges().map(|edge| edge.as_undirected().data().is_constraint_edge());
            let normals = locals.map(|local| face_mesh.normals[local]);
            let split = if folded(shape, spots, normals) {
                // a triangle across a tight bend may lie turned over only for being coarse, and
                // comes right when split; one too small to split lies folded on the surface itself
                let Some(at) = fold_split(corners, spots, constrained, limits) else {
                    return trace("a free-form face's mesh folds over");
                };
                Some(at)
            } else {
                split_point(shape, limits, &Triangle { locals, corners, spots, normals, constrained }, &mut sides)
            };
            if let Some(at) = split {
                let key = (at[0].to_bits(), at[1].to_bits());
                if seen.contains(&key) {
                    continue;
                }
                let (point, normal) = shape.point_and_normal(at[0], at[1]);
                // a point that would fall onto a corner in space (on a pole's line, or creeping up
                // on a line of points) cannot bring the triangle closer
                if !lands_on_a_corner(point, spots, limits) {
                    seen.insert(key);
                    wanted.push((at, (point, normal)));
                }
            }
        }
        if wanted.is_empty() {
            return Some(());
        }
        let mut added = Vec::with_capacity(wanted.len());
        for (at, surface) in wanted {
            added.push(face_mesh.add_inside(at, surface, points)?);
        }
        fresh = triangles_round(&face_mesh.cdt, &added);
    }
    trace(&format!("a face still strays from its surface after {REFINE_ROUNDS} rounds of refinement"))
}

/// The triangles with one of these points for a corner, each once; None where one of the points
/// lies on the boundary, so that some of them may lie outside it.
fn triangles_round(cdt: &ConstrainedDelaunayTriangulation<Site>, vertices: &[FixedVertexHandle]) -> Option<Vec<FixedFaceHandle<InnerTag>>> {
    let mut triangles = Vec::with_capacity(6 * vertices.len());
    for &vertex in vertices {
        for edge in cdt.vertex(vertex).out_edges() {
            if edge.as_undirected().data().is_constraint_edge() {
                return None;
            }
            if let Some(triangle) = edge.face().as_inner() {
                triangles.push(triangle.fix());
            }
        }
    }
    triangles.sort_unstable_by_key(|triangle| triangle.index());
    triangles.dedup();
    Some(triangles)
}

/// Where to split a triangle that lies turned over: the middle of its longest side in space, or
/// its centre where that side is the boundary; None where the triangle is too small to split.
fn fold_split(corners: [[f64; 2]; 3], spots: [Point; 3], constrained: [bool; 3], limits: &Limits) -> Option<[f64; 2]> {
    let (span, side) = (0..3)
        .map(|side| {
            let along = analytic::subtract(spots[(side + 1) % 3], spots[side]);
            (dot(along, along), side)
        })
        .fold((0.0, 0), |longest, candidate| if candidate.0 > longest.0 { candidate } else { longest });
    if span < (SMALLEST_TILTING * limits.chord).powi(2) {
        return None;
    }
    if constrained[side] {
        return Some([(corners[0][0] + corners[1][0] + corners[2][0]) / 3.0, (corners[0][1] + corners[1][1] + corners[2][1]) / 3.0]);
    }
    let (first, second) = (corners[side], corners[(side + 1) % 3]);
    Some([0.5 * (first[0] + second[0]), 0.5 * (first[1] + second[1])])
}

/// Whether a triangle's corners go round the other way in space than in the parameters, where the
/// chart's normals follow its parameters.
fn folded(shape: &Chart, spots: [Point; 3], normals: [Vector; 3]) -> bool {
    if !shape.normal_follows_parameters() {
        return false;
    }
    let across = analytic::cross(analytic::subtract(spots[1], spots[0]), analytic::subtract(spots[2], spots[0]));
    // a triangle that is nearly a line in space has no side worth the name, only rounding
    let longest = (0..3)
        .map(|side| {
            let along = analytic::subtract(spots[(side + 1) % 3], spots[side]);
            dot(along, along)
        })
        .fold(0.0, f64::max);
    if dot(across, across) < (FLATTEST_TILTING * longest).powi(2) {
        return false;
    }
    let toward = [0, 1, 2].map(|axis| normals[0][axis] + normals[1][axis] + normals[2][axis]);
    dot(across, toward) < 0.0
}

/// None where a triangle lies folded over on the surface, its corners going round the other way
/// in space than in the parameters: such a mesh is not handed out.
fn unfolded(face_mesh: &FaceMesh, shape: &Chart, points: &[Point]) -> Option<()> {
    if !shape.normal_follows_parameters() {
        return Some(());
    }
    let inside = inside_triangles(&face_mesh.cdt);
    for triangle in face_mesh.cdt.inner_faces().filter(|triangle| inside[triangle.fix().index()]) {
        let locals = triangle.vertices().map(|vertex| vertex.data().local);
        let globals = locals.map(|local| face_mesh.globals[local]);
        if globals[0] == globals[1] || globals[1] == globals[2] || globals[0] == globals[2] {
            continue;
        }
        if folded(shape, globals.map(|global| points[global as usize]), locals.map(|local| face_mesh.normals[local])) {
            return trace("a free-form face's mesh folds over");
        }
    }
    Some(())
}

/// 1 where the shape's own normal points out of the body on this face, -1 where it points in;
/// None where SMLib's face does not say clearly.
fn sense(face: &Face, shape: &Chart) -> Option<f64> {
    let (low, high) = face.uv_domain();
    let (u, v) = (0.5 * (low[0] + high[0]), 0.5 * (low[1] + high[1]));
    let centre = face.point_at_uv(u, v).ok()?;
    let outward = analytic::normalized(face.outward_normal_at_uv(u, v).ok()?);
    let own = shape.parameters_of_surface_uv(centre, [u, v])?;
    let agreement = dot(shape.normal(own[0], own[1]), outward);
    (agreement.abs() >= 0.5).then(|| agreement.signum())
}

/// The triangles inside the loops, wound and their normals turned to the face's outside.
fn write_out(face_mesh: &FaceMesh, sense: f64, face_id: i32, mesh: &mut MeshArrays) {
    let inside = inside_triangles(&face_mesh.cdt);
    for triangle in face_mesh.cdt.inner_faces().filter(|triangle| inside[triangle.fix().index()]) {
        let mut corners = triangle.vertices().map(|vertex| vertex.data().local);
        if sense < 0.0 {
            corners.swap(1, 2);
        }
        let globals = corners.map(|local| face_mesh.globals[local]);
        // a triangle on a pole's line is no triangle in space
        if globals[0] == globals[1] || globals[1] == globals[2] || globals[0] == globals[2] {
            continue;
        }
        mesh.stream.push(3);
        for (&local, &global) in corners.iter().zip(&globals) {
            mesh.stream.push(global as i32);
            mesh.normals.extend(face_mesh.normals[local].map(|coordinate| (coordinate * sense) as f32));
        }
        mesh.face_ids.push(face_id);
    }
}
