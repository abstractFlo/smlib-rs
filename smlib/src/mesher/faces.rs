// SPDX-License-Identifier: Apache-2.0
//! One face meshed in its parameters: its loops as constraints of a Delaunay triangulation, points
//! seeded a step apart inside them, triangles split where they stray from the exact surface or
//! bend too much, and those inside the loops written out turned to the face's outside.

use super::chart::Chart;
use super::edges::{self, EdgeSamples};
use super::loops::{self, Boundary};
use super::memory::{MeshedFace, Recall};
use super::near::{limits_at, Grade};
use super::outline::{Outline, Segment};
use super::repeats::{face_form, Repeats};
use super::{angle_step, trace, FaceNeeds, Limits, MeshArrays};
use crate::analytic::{self, dot, Frame};
use crate::{Edge, Face, Point, Vector};
use spade::handles::{FixedFaceHandle, FixedVertexHandle, InnerTag};
use spade::{ConstrainedDelaunayTriangulation, HasPosition, Point2, Triangulation};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// points one face may be given inside; those on its boundary are there whatever is done to it, as many
/// as its edges ask for
const FACE_POINTS: usize = 200_000;
/// rounds of refinement per face: a face not done by then goes to SMLib; a split that leaves its
/// neighbour to be split next may walk round a face a triangle a round
const REFINE_ROUNDS: usize = 400;
/// halvings of a band's cut, at most
const CUT_DEPTH: u32 = 20;
/// how far a point may be moved in the triangulation: inside the face in steps of its seeds' grid,
/// on the boundary in its room along it
const JITTER: f64 = 1e-6;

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
/// triangulation's plane. The boundary and the seeds are gathered first (`edges` the boundary's
/// sides by local index) and triangulated at once; refinement then inserts point by point.
pub(super) struct FaceMesh<'body> {
    chart: Chart<'body>,
    cdt: Cdt,
    parameters: Vec<[f64; 2]>,
    pub(super) globals: Vec<u32>,
    pub(super) normals: Vec<Vector>,
    scales: [f64; 2],
    /// the boundary's points by position, each placed once
    placed: HashMap<(u64, u64), usize, BuildHasherDefault<IndexHasher>>,
    /// how far each boundary point may be moved in the triangulation, by its local index (`site`)
    along: Vec<[f64; 2]>,
    edges: Vec<[usize; 2]>,
    segments: Vec<Segment>,
}

impl<'body> FaceMesh<'body> {
    fn new(chart: Chart<'body>, scales: [f64; 2]) -> Self {
        FaceMesh {
            chart,
            cdt: ConstrainedDelaunayTriangulation::new(),
            parameters: Vec::new(),
            globals: Vec::new(),
            normals: Vec::new(),
            scales,
            placed: HashMap::default(),
            along: Vec::new(),
            edges: Vec::new(),
            segments: Vec::new(),
        }
    }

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

    /// Where a point goes in the triangulation, moved by a few millionths of the room round it: a
    /// point inside the face any way, a point of the boundary along it. Then no four points of a
    /// grid, or of two loops sampled alike, lie exactly on one circle, which costs Delaunay's test
    /// exact arithmetic and leaves either diagonal as good; the boundary keeps its straight runs.
    fn site(&self, local: usize, parameters: [f64; 2]) -> Point2<f64> {
        let [x, y] = self.scaled(parameters);
        let mut hash = (local as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
        hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let share = |bits: u64| (bits & 0xffff) as f64 / 65536.0 - 0.5;
        match self.along.get(local) {
            Some(along) => {
                let by = share(hash);
                Point2::new(x + by * along[0], y + by * along[1])
            }
            None => Point2::new(x + JITTER * share(hash), y + JITTER * share(hash >> 16)),
        }
    }

    /// A point of the boundary: placed once, the same local index where it comes again with the same
    /// global one; `along` how far it may be moved in the triangulation, along the boundary.
    fn place(&mut self, parameters: [f64; 2], global: u32, along: [f64; 2]) -> Option<usize> {
        let [x, y] = self.scaled(parameters);
        let key = (x.to_bits(), y.to_bits());
        if let Some(&local) = self.placed.get(&key) {
            return (self.globals[local] == global).then_some(local);
        }
        let normal = self.chart.normal(parameters[0], parameters[1]);
        let local = self.gather(parameters, global, normal)?;
        self.placed.insert(key, local);
        self.along.push(along);
        Some(local)
    }

    /// Whether the face has been given all the points inside that it may take.
    fn is_full(&self) -> bool {
        self.parameters.len() - self.along.len() >= FACE_POINTS
    }

    /// A point kept for the triangulation to come: its local index.
    fn gather(&mut self, parameters: [f64; 2], global: u32, normal: Vector) -> Option<usize> {
        if !normal.iter().all(|coordinate| coordinate.is_finite()) || self.is_full() {
            return None;
        }
        self.parameters.push(parameters);
        self.globals.push(global);
        self.normals.push(normal);
        Some(self.parameters.len() - 1)
    }

    /// The points and the boundary's sides gathered so far, triangulated; None where two sides cross
    /// or two points fall together.
    fn triangulate(&mut self) -> Option<()> {
        let sites: Vec<Site> = (0..self.parameters.len()).map(|local| Site { position: self.site(local, self.parameters[local]), local }).collect();
        let count = sites.len();
        let mut crossing = false;
        self.cdt = ConstrainedDelaunayTriangulation::try_bulk_load_cdt(sites, std::mem::take(&mut self.edges), |_| crossing = true).ok()?;
        (!crossing && self.cdt.num_vertices() == count).then_some(())
    }

    /// A point inserted into the triangulation, found from `near`, a corner of the triangle it splits.
    fn insert(&mut self, parameters: [f64; 2], global: u32, normal: Vector, near: FixedVertexHandle) -> Option<FixedVertexHandle> {
        if !normal.iter().all(|coordinate| coordinate.is_finite()) {
            return None;
        }
        let local = self.parameters.len();
        let before = self.cdt.num_vertices();
        let handle = self.cdt.insert_with_hint(Site { position: self.site(local, parameters), local }, near).ok()?;
        if self.cdt.num_vertices() == before || self.is_full() {
            return None;
        }
        self.parameters.push(parameters);
        self.globals.push(global);
        self.normals.push(normal);
        Some(handle)
    }

    /// A point inside the face, on the surface, with the surface's normal there, inserted into the
    /// triangulation.
    fn add_inside(&mut self, parameters: [f64; 2], (point, normal): (Point, Vector), near: FixedVertexHandle, points: &mut Vec<Point>) -> Option<FixedVertexHandle> {
        if !point.iter().all(|coordinate| coordinate.is_finite()) {
            return None;
        }
        let handle = self.insert(parameters, points.len() as u32, normal, near)?;
        points.push(point);
        Some(handle)
    }

    /// A seed inside the face, on the surface, kept for the triangulation to come.
    fn seed_inside(&mut self, parameters: [f64; 2], (point, normal): (Point, Vector), points: &mut Vec<Point>) -> Option<()> {
        if !point.iter().all(|coordinate| coordinate.is_finite()) {
            return None;
        }
        self.gather(parameters, points.len() as u32, normal)?;
        points.push(point);
        Some(())
    }

    /// A line of the boundary through these points, each side kept as a constraint.
    fn constrain(&mut self, line: &[([f64; 2], u32)]) -> Option<()> {
        let mut previous: Option<usize> = None;
        for (index, &(parameters, global)) in line.iter().enumerate() {
            let (before, after) = (self.scaled(line[index.saturating_sub(1)].0), self.scaled(line[(index + 1).min(line.len() - 1)].0));
            let local = self.place(parameters, global, [JITTER * (after[0] - before[0]), JITTER * (after[1] - before[1])])?;
            if let Some(from) = previous.filter(|&from| from != local) {
                self.edges.push([from, local]);
            }
            previous = Some(local);
        }
        for pair in line.windows(2) {
            self.segments.push([self.scaled(pair[0].0), self.scaled(pair[1].0)]);
        }
        Some(())
    }
}

/// The face's triangles added to the mesh, or None where this mesher does not cover the face. `asked`: how many points
/// the face is found to need, as far as it came.
#[allow(clippy::too_many_arguments)]
pub(super) fn mesh_face<'body>(
    face: &Face<'body>,
    face_id: i32,
    needs: &FaceNeeds<'body>,
    samples: &HashMap<Edge, EdgeSamples>,
    limits: &Limits,
    repeats: &mut Repeats,
    recall: &mut Recall<'body, '_>,
    points: &mut Vec<Point>,
    mesh: &mut MeshArrays,
    asked: &mut usize,
) -> Option<()> {
    let shape = &needs.chart;
    if shape.is_whole_sphere() {
        return mesh_whole_sphere(face, face_id, needs, samples, limits, points, mesh, asked);
    }
    let sense = sense(face, shape)?;
    let loops = loops::points_around(face, samples)?;
    let around: Vec<u32> = loops.iter().flatten().map(|&(global, _)| global).collect();
    *asked = around.len();
    // equal faces are meshed alike only where the chord is one for all of each
    let form = if needs.grade.is_some_and(|grade| !grade.is_even()) { None } else { face_form(shape, limits.chord, &loops, &around, points) };
    if let Some((known, place)) = form.as_ref().and_then(|(form, place)| Some((repeats.find_face(form)?, place))) {
        let (globals, normals, triangles) = known.put_at(place, &around, points);
        write_out(&globals, &normals, triangles, sense, face_id, mesh);
        return Some(());
    }
    let key = recall.face_key(needs, &loops, points);
    if let Some(known) = key.as_ref().and_then(|key| recall.find_face(key)) {
        let globals = known.add_points(&around, points);
        write_out(&globals, &known.normals, &known.triangles, sense, face_id, mesh);
        // for the faces of this body that are equal to this one, as if it had been triangulated here
        if let Some((form, place)) = form {
            repeats.keep_face(form, &place, &around, &globals, &known.normals, known.triangles.clone(), points);
        }
        return Some(());
    }
    let first_inside = points.len();
    // where the chord follows from the place, the seeds are laid out for the widest one, and refinement does the
    // rest near the places
    let seeding = needs.grade.map_or(*limits, |grade| grade.widest(limits));
    let seeded = FaceNeeds { steps: shape.steps(&seeding, needs.heights[0], needs.heights[1]), ..*needs };
    let boundary = loops::boundary(&seeded, &loops, limits, points)?;
    let (low, high) = (boundary.low, boundary.high);
    let steps = shape.steps(&seeding, low[1], high[1]);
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
    let mut face_mesh = FaceMesh::new(*shape, scales);
    constrain_boundary(&mut face_mesh, shape, limits, needs.grade, &boundary, points)?;
    let triangles = finish(&mut face_mesh, steps, low, high, &seeding, limits, needs.grade, points, asked)?;
    write_out(&face_mesh.globals, &face_mesh.normals, &triangles, sense, face_id, mesh);
    if let Some(key) = key {
        recall.keep_face(key, MeshedFace::new(&around, first_inside, points, &face_mesh.globals, &face_mesh.normals, &triangles));
    }
    if let Some((form, place)) = form {
        repeats.keep_face(form, &place, &around, &face_mesh.globals, &face_mesh.normals, triangles, points);
    }
    Some(())
}

/// The face meshed from its boundary on: seeded, triangulated and refined. Gives its triangles inside
/// its loops by their corners' local indices, going round as the parameters do. `seeding`: the limits the
/// seeds are laid out for; `limits` with `grade`: those the triangles keep to.
#[allow(clippy::too_many_arguments)]
fn finish(
    face_mesh: &mut FaceMesh,
    steps: [Option<f64>; 2],
    low: [f64; 2],
    high: [f64; 2],
    seeding: &Limits,
    limits: &Limits,
    grade: Option<&Grade>,
    points: &mut Vec<Point>,
    asked: &mut usize,
) -> Option<Vec<[usize; 3]>> {
    let shape = face_mesh.chart;
    seed(face_mesh, &shape, steps, low, high, seeding, points, asked)?;
    face_mesh.triangulate()?;
    refine(face_mesh, &shape, limits, grade, points)?;
    let mut inside = inside_triangles(&face_mesh.cdt);
    leave_out_flaps_at_poles(face_mesh, &mut inside);
    unfolded(face_mesh, &inside, &shape, limits, grade, points)?;
    let triangles = face_mesh.cdt.inner_faces().filter(|triangle| inside[triangle.fix().index()]);
    Some(triangles.map(|triangle| triangle.vertices().map(|vertex| vertex.data().local)).collect())
}

/// A whole sphere, its one face bounded only by its seam from pole to pole: two halves, each seen
/// from the middle of the other, split along the great circle through the seam, the seam's samples
/// on one half of it and points as far apart on the other.
#[allow(clippy::too_many_arguments)]
fn mesh_whole_sphere(face: &Face, face_id: i32, needs: &FaceNeeds, samples: &HashMap<Edge, EdgeSamples>, limits: &Limits, points: &mut Vec<Point>, mesh: &mut MeshArrays, asked: &mut usize) -> Option<()> {
    let Chart::Stereographic { frame, radius, .. } = needs.chart else {
        return None;
    };
    let seeding = needs.grade.map_or(*limits, |grade| grade.widest(limits));
    let steps = needs.chart.steps(&seeding, needs.heights[0], needs.heights[1]);
    let step = steps[0]?;
    let centre = frame.origin;
    let mut seams = face.edges().into_iter().filter_map(|edge| samples.get(&edge)).filter(|sampled| sampled.indices.first() != sampled.indices.last());
    let (Some(seam), None) = (seams.next(), seams.next()) else {
        return trace("a whole sphere without one seam");
    };
    let seam = &seam.indices;
    let direction = |global: u32| analytic::normalized(analytic::subtract(points[global as usize], centre));
    let first = direction(seam[0]);
    if dot(first, direction(*seam.last()?)) > -1.0 + 1e-9 {
        return trace("a whole sphere's seam does not run from pole to pole");
    }
    // the seam's plane through the poles, by the sample furthest from their axis
    let across = seam.iter().map(|&global| {
        let along = direction(global);
        analytic::subtract(along, first.map(|coordinate| coordinate * dot(along, first)))
    });
    let across = analytic::normalized(across.fold([0.0; 3], |widest, candidate| if dot(candidate, candidate) > dot(widest, widest) { candidate } else { widest }));
    let normal = analytic::cross(first, across);
    let on_circle = |global: u32| {
        let offset = analytic::subtract(points[global as usize], centre);
        dot(offset, normal).abs() <= 1e-3 * limits.chord && (analytic::length(offset) - radius).abs() <= 1e-3 * limits.chord && dot(offset, across) >= -1e-3 * limits.chord
    };
    if !seam.iter().all(|&global| on_circle(global)) {
        return trace("a whole sphere's seam is no half of a great circle");
    }
    let pieces = ((std::f64::consts::PI / step).ceil() as usize).max(2);
    let angle_of = |piece: usize| std::f64::consts::PI * (1.0 + piece as f64 / pieces as f64);
    let point_at = |angle: f64| {
        let (sine, cosine) = angle.sin_cos();
        analytic::combine(centre, &[(radius * cosine, first), (radius * sine, across)])
    };
    // the cut between the halves is boundary to both, which refinement leaves as it is: near a place it takes
    // its points here
    let mut angles = Vec::new();
    for piece in 0..pieces {
        if let Some(grade) = needs.grade.filter(|grade| !grade.is_even()) {
            sample_arc(&point_at, radius, grade, limits, [angle_of(piece), angle_of(piece + 1)], 0, &mut angles);
        }
        angles.push(angle_of(piece + 1));
    }
    // the last is the seam's first point
    angles.pop();
    let mut circle = seam.clone();
    for angle in angles {
        circle.push(points.len() as u32);
        points.push(point_at(angle));
    }
    circle.push(seam[0]);
    for side in [1.0, -1.0] {
        let middle = normal.map(|coordinate| side * coordinate);
        let chart = Chart::Stereographic { frame: Frame { origin: centre, x: first, y: analytic::cross(middle, first), z: middle }, radius, whole: false };
        let mut face_mesh = FaceMesh::new(chart, [1.0 / step; 2]);
        let line: Vec<([f64; 2], u32)> = circle.iter().map(|&global| chart.parameters(points[global as usize]).map(|at| (at, global))).collect::<Option<_>>()?;
        face_mesh.constrain(&line)?;
        let sense = sense(face, &chart)?;
        let triangles = finish(&mut face_mesh, steps, [-1.0; 2], [1.0; 2], &seeding, limits, needs.grade, points, asked)?;
        write_out(&face_mesh.globals, &face_mesh.normals, &triangles, sense, face_id, mesh);
    }
    Some(())
}

/// The angles between two on a circle of `radius`, the ends left out, at which it needs points for the chord and
/// the angle at each stretch.
fn sample_arc(point_at: &impl Fn(f64) -> Point, radius: f64, grade: &Grade, limits: &Limits, [from, to]: [f64; 2], depth: u32, angles: &mut Vec<f64>) {
    let middle = 0.5 * (from + to);
    let stretch = limits_at(Some(grade), limits, &[point_at(from), point_at(middle), point_at(to)]);
    if depth < CUT_DEPTH && to - from > angle_step(radius, &stretch) {
        sample_arc(point_at, radius, grade, limits, [from, middle], depth + 1, angles);
        angles.push(middle);
        sample_arc(point_at, radius, grade, limits, [middle, to], depth + 1, angles);
    }
}

/// The loops as constraints, and a band's cut twice, a turn apart, its points shared.
fn constrain_boundary(face_mesh: &mut FaceMesh, shape: &Chart, limits: &Limits, grade: Option<&Grade>, boundary: &Boundary, points: &mut Vec<Point>) -> Option<()> {
    for layout in &boundary.layouts {
        face_mesh.constrain(&layout.polyline())?;
    }
    if let Some(cut) = &boundary.cut {
        let mut along = Vec::new();
        sample_cut(shape, limits, grade, cut.start, cut.end, 0, &mut along);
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
fn sample_cut(shape: &Chart, limits: &Limits, grade: Option<&Grade>, start: [f64; 2], end: [f64; 2], depth: u32, samples: &mut Vec<[f64; 2]>) {
    let middle = [0.5 * (start[0] + end[0]), 0.5 * (start[1] + end[1])];
    let (first, centre, last) = (shape.point(start[0], start[1]), shape.point(middle[0], middle[1]), shape.point(end[0], end[1]));
    let normals_part = dot(shape.normal(start[0], start[1]), shape.normal(end[0], end[1])).clamp(-1.0, 1.0).acos() > limits.surface_angle;
    if depth < CUT_DEPTH && (edges::needs_split(first, centre, last, &limits_at(grade, limits, &[first, centre, last]), &[]) || normals_part) {
        sample_cut(shape, limits, grade, start, middle, depth + 1, samples);
        samples.push(middle);
        sample_cut(shape, limits, grade, middle, end, depth + 1, samples);
    }
}

/// Points inside the face a step apart, so refinement starts near done: where the face bends both
/// ways, on a grid in its parameters (tori) or in rings round the middle of its chart (spheres).
#[allow(clippy::too_many_arguments)]
fn seed(face_mesh: &mut FaceMesh, shape: &Chart, steps: [Option<f64>; 2], low: [f64; 2], high: [f64; 2], limits: &Limits, points: &mut Vec<Point>, asked: &mut usize) -> Option<()> {
    let [Some(step_u), Some(step_v)] = steps else {
        return Some(());
    };
    let outline = Outline::new(std::mem::take(&mut face_mesh.segments));
    let reach = [low, high, [low[0], high[1]], [high[0], low[1]]].iter().map(|corner| corner[0].hypot(corner[1])).fold(0.0, f64::max);
    if let Some(seeds) = shape.sphere_seeds(step_u, reach) {
        *asked += seeds.len();
        if seeds.len() > FACE_POINTS {
            return None;
        }
        for (parameters, room) in seeds {
            let at = face_mesh.scaled(parameters);
            if outline.inside(at) && outline.clear_of(at, 0.4 * room * face_mesh.scales[0]) {
                face_mesh.seed_inside(parameters, shape.point_and_normal(parameters[0], parameters[1]), points)?;
            }
        }
        return Some(());
    }
    let columns = shape.seed_lines(0, step_u, low, high, limits);
    let rows = shape.seed_lines(1, step_v, low, high, limits);
    *asked += columns.len() * rows.len();
    if columns.len() * rows.len() > FACE_POINTS {
        return None;
    }
    let (column_rooms, row_rooms) = (rooms(&columns, low[0], high[0]), rooms(&rows, low[1], high[1]));
    for (&v, row_room) in rows.iter().zip(&row_rooms) {
        let crossings = outline.crossings(face_mesh.scaled([0.0, v])[1]);
        for (&u, column_room) in columns.iter().zip(&column_rooms) {
            let parameters = [u, v];
            let at = face_mesh.scaled(parameters);
            let keep_off = 0.4 * (column_room * face_mesh.scales[0]).min(row_room * face_mesh.scales[1]);
            let inside = (crossings.len() - crossings.partition_point(|&crossing| crossing <= at[0])) % 2 == 1;
            if inside && outline.clear_of(at, keep_off) {
                face_mesh.seed_inside(parameters, shape.point_and_normal(parameters[0], parameters[1]), points)?;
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
fn inside_triangles(cdt: &Cdt) -> Vec<bool> {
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

/// Takes out of `inside` what lies between two sides from one point to a pole. The pole is a line of
/// points in the parameters and one point in space, so both sides are the same there, and triangles
/// between them, where a third point comes nearer to the pole, would stand off the mesh as a flap
/// that closes on itself. Each side keeps to the chord, so nothing of the surface is lost.
fn leave_out_flaps_at_poles(face_mesh: &FaceMesh, inside: &mut [bool]) {
    let v_of = |local: usize| face_mesh.parameters[local][1];
    let mut poles: HashMap<u32, f64> = HashMap::new();
    for local in (0..face_mesh.along.len()).filter(|&local| face_mesh.chart.is_pole(v_of(local))) {
        poles.insert(face_mesh.globals[local], v_of(local));
    }
    if poles.is_empty() {
        return;
    }
    let triangles: Vec<(usize, [usize; 3])> = face_mesh.cdt.inner_faces().map(|triangle| (triangle.fix().index(), triangle.vertices().map(|vertex| vertex.data().local))).collect();
    // from a point and a pole to where the pole lies at the sides between them, the furthest apart
    let mut sides: HashMap<(usize, u32), [f64; 2]> = HashMap::new();
    for (_, corners) in &triangles {
        for (from, to) in [(0, 1), (1, 2), (2, 0), (1, 0), (2, 1), (0, 2)].map(|(from, to)| (corners[from], corners[to])) {
            let pole = face_mesh.globals[to];
            if face_mesh.globals[from] != pole && poles.contains_key(&pole) {
                let u = face_mesh.parameters[to][0];
                let reach = sides.entry((from, pole)).or_insert([u, u]);
                *reach = [reach[0].min(u), reach[1].max(u)];
            }
        }
    }
    let flaps = sides.iter().filter(|(_, reach)| reach[0] < reach[1]).map(|(&(from, pole), reach)| {
        let v = poles[&pole];
        [face_mesh.parameters[from], [reach[0], v], [reach[1], v]]
    });
    let flaps: Vec<[[f64; 2]; 3]> = flaps.collect();
    for (index, corners) in triangles {
        let corners = corners.map(|local| face_mesh.parameters[local]);
        let centre = [0, 1].map(|axis| (corners[0][axis] + corners[1][axis] + corners[2][axis]) / 3.0);
        inside[index] = inside[index] && !flaps.iter().any(|flap| lies_in(centre, flap));
    }
}

/// Whether a point lies in a triangle of the parameters, whichever way its corners go round.
fn lies_in(point: [f64; 2], corners: &[[f64; 2]; 3]) -> bool {
    let turns = [0, 1, 2].map(|side| {
        let (from, to) = (corners[side], corners[(side + 1) % 3]);
        (to[0] - from[0]) * (point[1] - from[1]) - (to[1] - from[1]) * (point[0] - from[0])
    });
    turns.iter().all(|&turn| turn > 0.0) || turns.iter().all(|&turn| turn < 0.0)
}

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
/// corner i to corner i + 1 lies on the boundary, which keeps its points. `finest`: the finest chord of the
/// face, which what a side keeps of its deviation is measured for.
fn split_point(shape: &Chart, limits: &Limits, finest: f64, triangle: &Triangle) -> Option<[f64; 2]> {
    let Triangle { locals, corners, spots, normals, constrained, memos } = *triangle;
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
        let ends = (locals[first].min(locals[second]), locals[first].max(locals[second]));
        let deviation = || shape.deviation(middle, [0, 1, 2].map(|axis| 0.5 * (spots[first][axis] + spots[second][axis])), finest);
        // a free-form surface's deviation takes SMLib's evaluation, an analytic one's less than
        // looking it up
        let off = if matches!(shape, Chart::Free(_)) {
            let known = memos[side].iter().find_map(|memo| memo.0.get().filter(|&(low, high, _)| (low, high) == ends));
            known.map_or_else(
                || {
                    let off = deviation();
                    memos[side][0].0.set(Some((ends.0, ends.1, off)));
                    off
                },
                |(_, _, off)| off,
            )
        } else {
            deviation()
        };
        if off > limits.chord && worst.is_none_or(|(largest, _)| off > largest) {
            worst = Some((off, middle));
        }
    }
    let centre = [(corners[0][0] + corners[1][0] + corners[2][0]) / 3.0, (corners[0][1] + corners[1][1] + corners[2][1]) / 3.0];
    let off = shape.deviation(centre, [0, 1, 2].map(|axis| (spots[0][axis] + spots[1][axis] + spots[2][axis]) / 3.0), limits.chord);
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
    if longest_side < (limits.shortest_bent).powi(2) || flat_in_parameters(corners) {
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
/// points, the surface's normals there, which of its sides (from corner i to i + 1) are boundary,
/// and what is known of how far each side's middle strays.
struct Triangle<'cdt> {
    locals: [usize; 3],
    corners: [[f64; 2]; 3],
    spots: [Point; 3],
    normals: [Vector; 3],
    constrained: [bool; 3],
    memos: [[&'cdt SideMemo; 2]; 3],
}

/// How far the middle of a side lies from the surface, kept on the side (either way along it) with
/// the corners it was measured between: a side shared by two triangles is measured once, and a side
/// the triangulation has since turned to join other corners anew.
#[derive(Default)]
struct SideMemo(Cell<Option<(usize, usize, f64)>>);

/// A face's triangulation, its sides keeping their deviations.
type Cdt = ConstrainedDelaunayTriangulation<Site, SideMemo>;

/// A hasher for small indices: multiply and rotate, no defence against chosen keys needed here.
#[derive(Default)]
pub(super) struct IndexHasher(u64);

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
    let near = (limits.shortest_bent).powi(2);
    spots.iter().any(|&spot| {
        let apart = analytic::subtract(point, spot);
        dot(apart, apart) < near
    })
}

/// Points added where triangles stray or bend too much, round after round, until none do; None
/// where some still do after the last round.
fn refine(face_mesh: &mut FaceMesh, shape: &Chart, limits: &Limits, grade: Option<&Grade>, points: &mut Vec<Point>) -> Option<()> {
    if shape.is_flat() {
        return Some(());
    }
    // the triangles to look at: at first all inside the loops, then only those round the points
    // added in the round before (every triangle a point changes has it for a corner); the others
    // were found close enough to the surface, and stay so while they stand
    let mut fresh: Option<Vec<FixedFaceHandle<InnerTag>>> = None;
    for _ in 0..REFINE_ROUNDS {
        let triangles = fresh.take().unwrap_or_else(|| {
            let inside = inside_triangles(&face_mesh.cdt);
            face_mesh.cdt.inner_faces().map(|triangle| triangle.fix()).filter(|fixed| inside[fixed.index()]).collect()
        });
        let mut wanted: Vec<([f64; 2], (Point, Vector), FixedVertexHandle)> = Vec::new();
        let mut seen: HashSet<(u64, u64), BuildHasherDefault<IndexHasher>> = HashSet::default();
        for fixed in triangles {
            let triangle = face_mesh.cdt.face(fixed);
            let locals = triangle.vertices().map(|vertex| vertex.data().local);
            let corners = locals.map(|local| face_mesh.parameters[local]);
            let spots = locals.map(|local| points[face_mesh.globals[local] as usize]);
            // adjacent_edges()[i] runs from vertices()[i] to vertices()[i + 1]
            let sides = triangle.adjacent_edges();
            let constrained = sides.map(|side| side.as_undirected().data().is_constraint_edge());
            let normals = locals.map(|local| face_mesh.normals[local]);
            let here = limits_at(grade, limits, &spots);
            let split = if folded(shape, &here, spots, normals) {
                // a triangle across a tight bend may lie turned over only for being coarse, and
                // comes right when split; one too small to split lies folded on the surface itself
                let Some(at) = fold_split(corners, spots, constrained, &here) else {
                    return trace("a free-form face's mesh folds over");
                };
                Some(at)
            } else {
                split_point(shape, &here, limits.chord, &Triangle { locals, corners, spots, normals, constrained, memos: sides.map(|side| [side.data(), side.rev().data()]) })
            };
            if let Some(at) = split {
                let key = (at[0].to_bits(), at[1].to_bits());
                if seen.contains(&key) {
                    continue;
                }
                let (point, normal) = shape.point_and_normal(at[0], at[1]);
                // a point that would fall onto a corner in space (on a pole's line, or creeping up
                // on a line of points) cannot bring the triangle closer
                if !lands_on_a_corner(point, spots, &here) {
                    seen.insert(key);
                    wanted.push((at, (point, normal), triangle.vertices()[0].fix()));
                }
            }
        }
        if wanted.is_empty() {
            return Some(());
        }
        let mut added = Vec::with_capacity(wanted.len());
        for (at, surface, near) in wanted {
            added.push(face_mesh.add_inside(at, surface, near, points)?);
        }
        fresh = triangles_round(&face_mesh.cdt, &added);
    }
    trace(&format!("a face still strays from its surface after {REFINE_ROUNDS} rounds of refinement"))
}

/// The triangles with one of these points for a corner, each once; None where one of the points
/// lies on the boundary, so that some of them may lie outside it.
fn triangles_round(cdt: &Cdt, vertices: &[FixedVertexHandle]) -> Option<Vec<FixedFaceHandle<InnerTag>>> {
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
    if span < (limits.shortest_bent).powi(2) {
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
fn folded(shape: &Chart, limits: &Limits, spots: [Point; 3], normals: [Vector; 3]) -> bool {
    if !shape.normal_follows_parameters() {
        return false;
    }
    let across = analytic::cross(analytic::subtract(spots[1], spots[0]), analytic::subtract(spots[2], spots[0]));
    // a triangle that is nearly a line in space has no side worth the name, only rounding: too
    // narrow for its length, or lower than the mesh tells points apart
    let longest = (0..3)
        .map(|side| {
            let along = analytic::subtract(spots[(side + 1) % 3], spots[side]);
            dot(along, along)
        })
        .fold(0.0, f64::max);
    if dot(across, across) < (FLATTEST_TILTING * longest).powi(2) || dot(across, across) < limits.shortest_bent.powi(2) * longest {
        return false;
    }
    let toward = [0, 1, 2].map(|axis| normals[0][axis] + normals[1][axis] + normals[2][axis]);
    dot(across, toward) < 0.0
}

/// None where a triangle lies folded over on the surface, its corners going round the other way
/// in space than in the parameters: such a mesh is not handed out.
fn unfolded(face_mesh: &FaceMesh, inside: &[bool], shape: &Chart, limits: &Limits, grade: Option<&Grade>, points: &[Point]) -> Option<()> {
    if !shape.normal_follows_parameters() {
        return Some(());
    }
    for triangle in face_mesh.cdt.inner_faces().filter(|triangle| inside[triangle.fix().index()]) {
        let locals = triangle.vertices().map(|vertex| vertex.data().local);
        let globals = locals.map(|local| face_mesh.globals[local]);
        if globals[0] == globals[1] || globals[1] == globals[2] || globals[0] == globals[2] {
            continue;
        }
        let spots = globals.map(|global| points[global as usize]);
        if folded(shape, &limits_at(grade, limits, &spots), spots, locals.map(|local| face_mesh.normals[local])) {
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
    let agreement = dot(shape.normal_at_surface_uv(centre, [u, v]), outward);
    (agreement.abs() >= 0.5).then(|| agreement.signum())
}

/// The triangles between these points of the mesh, wound and the shape's normals there turned to the
/// face's outside.
fn write_out(globals: &[u32], normals: &[Vector], triangles: &[[usize; 3]], sense: f64, face_id: i32, mesh: &mut MeshArrays) {
    mesh.stream.reserve(4 * triangles.len());
    mesh.normals.reserve(9 * triangles.len());
    mesh.face_ids.reserve(triangles.len());
    for &triangle in triangles {
        let mut corners = triangle;
        if sense < 0.0 {
            corners.swap(1, 2);
        }
        let ends = corners.map(|local| globals[local]);
        // a triangle on a pole's line is no triangle in space
        if ends[0] == ends[1] || ends[1] == ends[2] || ends[0] == ends[2] {
            continue;
        }
        mesh.stream.push(3);
        for (local, global) in corners.into_iter().zip(ends) {
            mesh.stream.push(global as i32);
            mesh.normals.extend(normals[local].map(|coordinate| (coordinate * sense) as f32));
        }
        mesh.face_ids.push(face_id);
    }
}
