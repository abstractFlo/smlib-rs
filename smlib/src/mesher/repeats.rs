// SPDX-License-Identifier: Apache-2.0
//! What a body has at several places, such as the walls and rims of many equal holes, is worked out
//! once: the surfaces' measures, the samples along the edges, and the triangles of the faces.
//!
//! Two things are taken for one where every number that the result follows from is the same, seen from a
//! place of their own: a surface from its first control point, an edge from its curve's, a face from
//! where its boundary begins on it. What is taken over is moved by that place. The points of a face's
//! boundary are never taken over by the face: they are its own edges', which the faces beside it have too.
//! So the mesh is as closed and lies as close to the body as if each had been worked out by itself.

use super::chart::{Chart, FreeForm};
use super::faces::IndexHasher;
use super::loops::LoopPoint;
use super::FaceNeeds;
use crate::analytic::{combine, cross, dot, length, normalized, subtract, Analytic, Frame};
use crate::{CurveKind, CurveLike, Edge, Face, NurbsSurface, Point, Vector};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

/// In units of length, radians or a knot's: how far two numbers may lie apart that are the same but for
/// the rounding of the place they were moved to. Far less than a mesh's points, which are f32, can tell.
const SAME: f64 = 1e-9;

/// Forms are sorted into groups by a few of their numbers rounded to this, away from where a number a
/// person writes would be rounded up or down by chance. One missed for that is worked out once more.
const ROUNDED_TO: f64 = 1e-5;
const ROUNDED_FROM: f64 = 0.318e-5;

/// A radius below this gives no direction to turn a face to.
const SHORTEST_ARM: f64 = 1e-6;

/// Where an arc is looked at, as shares of its parameter range.
const ALONG_AN_ARC: [f64; 4] = [0.0, 0.21, 0.5, 1.0];

/// All numbers that something follows from: those that have to be equal, and those that may differ by
/// `SAME`.
#[derive(Default)]
pub(super) struct Form {
    counts: Vec<usize>,
    values: Vec<f64>,
}

impl Form {
    fn add_vector(&mut self, vector: Vector) {
        self.values.extend(vector);
    }

    fn group(&self) -> u64 {
        const LOOKED_AT: usize = 8;
        let mut hasher = DefaultHasher::new();
        self.counts.hash(&mut hasher);
        self.values.len().hash(&mut hasher);
        for value in self.values.iter().step_by(self.values.len() / LOOKED_AT + 1) {
            (((value + ROUNDED_FROM) / ROUNDED_TO).round() as i64).hash(&mut hasher);
        }
        hasher.finish()
    }

    fn is_same(&self, other: &Form) -> bool {
        self.counts == other.counts && self.values.len() == other.values.len() && self.values.iter().zip(&other.values).all(|(first, second)| (first - second).abs() <= SAME)
    }
}

/// What was worked out, by the form that it follows from.
struct Known<Result>(HashMap<u64, Vec<(Form, Result)>, BuildHasherDefault<IndexHasher>>);

impl<Result> Known<Result> {
    fn find(&self, form: &Form) -> Option<&Result> {
        let group = self.0.get(&form.group())?;
        group.iter().find(|(known, _)| known.is_same(form)).map(|(_, result)| result)
    }

    fn keep(&mut self, form: Form, result: Result) {
        self.0.entry(form.group()).or_default().push((form, result));
    }
}

/// A place in space that something is seen from.
type Placement = Frame;

fn at(origin: Point) -> Placement {
    Frame { origin, x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] }
}

fn seen_from(place: &Placement, vector: Vector) -> Vector {
    [dot(vector, place.x), dot(vector, place.y), dot(vector, place.z)]
}

fn put_to(place: &Placement, origin: Point, [x, y, z]: Vector) -> Vector {
    combine(origin, &[(x, place.x), (y, place.y), (z, place.z)])
}

/// The samples along an edge between its ends, and the parameters of all of its samples in those faces
/// that have the edge for a side of their domain, these by their place among the faces beside it.
#[derive(Clone)]
pub(super) struct Between {
    pub(super) points: Vec<Point>,
    pub(super) parameters: Vec<(usize, Vec<[f64; 2]>)>,
}

impl Between {
    fn moved(&self, way: Vector) -> Between {
        Between { points: self.points.iter().map(|&point| combine(point, &[(1.0, way)])).collect(), parameters: self.parameters.clone() }
    }
}

/// A face's triangles, for another face of the same form.
pub(super) struct KnownFace {
    /// The points inside the face, seen from its place.
    inside: Vec<Vector>,
    /// The corners the triangles are made of: a point, by its place among the boundary's and then those
    /// inside, and the normal of the shape there, seen from the face's place.
    corners: Vec<(usize, Vector)>,
    triangles: Vec<[usize; 3]>,
}

pub(super) struct Repeats<'body> {
    surfaces: Known<(usize, FreeForm<'body>)>,
    surface_count: usize,
    edges: Known<(Point, Between)>,
    faces: Known<KnownFace>,
    /// How many faces took over the triangles of another one.
    pub(super) taken_over: usize,
}

impl Repeats<'_> {
    pub(super) fn new() -> Self {
        Repeats { surfaces: Known(HashMap::default()), surface_count: 0, edges: Known(HashMap::default()), faces: Known(HashMap::default()), taken_over: 0 }
    }
}

/// A free-form surface's form among those of the body, and where it lies.
#[derive(Clone, Copy)]
pub(super) struct SurfacePlace {
    form: usize,
    anchor: Point,
}

impl SurfacePlace {
    /// How far this one was moved from the other.
    pub(super) fn way_from(&self, other: &SurfacePlace) -> Vector {
        subtract(self.anchor, other.anchor)
    }
}

fn position([x, y, z, _]: [f64; 4]) -> Point {
    [x, y, z]
}

/// The plane that all control points of a surface lie in, and so the surface, turned as it is; None for
/// any other surface.
pub(super) fn plane_of(surface: &NurbsSurface) -> Option<Analytic> {
    let origin = position(surface.points[0]);
    let offsets = || surface.points.iter().map(|&point| subtract(position(point), origin));
    let longest = |vectors: &mut dyn Iterator<Item = Vector>| vectors.fold([0.0; 3], |longest, vector| if dot(vector, vector) > dot(longest, longest) { vector } else { longest });
    let x = normalized(longest(&mut offsets()));
    let z = normalized(longest(&mut offsets().map(|offset| cross(x, offset))));
    if length(z) == 0.0 || offsets().any(|offset| dot(offset, z).abs() > SAME) {
        return None;
    }
    Some(Analytic::Plane(Frame { origin, x, y: cross(z, x), z }))
}

impl<'body> Repeats<'body> {
    /// The chart of a face on a b-spline surface that is not flat, its measures those of an equal
    /// surface met before in this body, or as `measure` finds them.
    pub(super) fn free_form(&mut self, face: &Face<'body>, surface: &NurbsSurface, measure: impl FnOnce() -> Option<FreeForm<'body>>) -> Option<FreeForm<'body>> {
        let anchor = position(surface.points[0]);
        let mut form = Form { counts: vec![surface.count_u as usize, surface.count_v as usize, surface.degree_u as usize, surface.degree_v as usize], values: Vec::new() };
        for &point in &surface.points {
            form.add_vector(subtract(position(point), anchor));
            form.values.push(point[3]);
        }
        form.values.extend(surface.knots_u.iter().chain(&surface.knots_v));
        let (low, high) = face.uv_domain();
        form.values.extend(low.iter().chain(&high));
        if let Some((index, known)) = self.surfaces.find(&form) {
            return Some(known.moved_to(face.surface(), SurfacePlace { form: *index, anchor }));
        }
        let place = SurfacePlace { form: self.surface_count, anchor };
        let free = measure()?.placed(place);
        self.surfaces.keep(form, (self.surface_count, free));
        self.surface_count += 1;
        Some(free)
    }

    /// The samples of an edge between its ends, as an equal edge has them or as `sample` finds them.
    pub(super) fn between_ends(&mut self, edge: &Edge, around: &[FaceNeeds], sample: impl FnOnce() -> Option<Between>) -> Option<Between> {
        let Some((form, anchor)) = edge_form(edge, around) else {
            return sample();
        };
        if let Some((from, known)) = self.edges.find(&form) {
            return Some(known.moved(subtract(anchor, *from)));
        }
        let between = sample()?;
        self.edges.keep(form, (anchor, between.clone()));
        Some(between)
    }

    /// The triangles of an equal face, for this one at its place.
    pub(super) fn find_face(&mut self, form: &Form) -> Option<&KnownFace> {
        let known = self.faces.find(form)?;
        self.taken_over += 1;
        Some(known)
    }

    /// Keeps a face's triangles, made of a boundary with these points of the mesh.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn keep_face(&mut self, form: Form, place: &Placement, boundary: &[u32], globals: &[u32], normals: &[Vector], triangles: Vec<[usize; 3]>, points: &[Point]) {
        let mut slots: HashMap<u32, usize, BuildHasherDefault<IndexHasher>> = HashMap::default();
        for (slot, &global) in boundary.iter().enumerate() {
            slots.entry(global).or_insert(slot);
        }
        let mut inside = Vec::new();
        let corners = globals.iter().zip(normals).map(|(&global, &normal)| {
            let slot = *slots.entry(global).or_insert_with(|| {
                inside.push(seen_from(place, subtract(points[global as usize], place.origin)));
                boundary.len() + inside.len() - 1
            });
            (slot, seen_from(place, normal))
        });
        let corners = corners.collect();
        self.faces.keep(form, KnownFace { inside, corners, triangles });
    }
}

impl KnownFace {
    /// The triangles with the face's own boundary and inner points of its own at its place: the mesh's
    /// points and the normals at their corners, and the triangles between these.
    pub(super) fn put_at(&self, place: &Placement, boundary: &[u32], points: &mut Vec<Point>) -> (Vec<u32>, Vec<Vector>, &[[usize; 3]]) {
        let first_inside = points.len();
        points.extend(self.inside.iter().map(|&offset| put_to(place, place.origin, offset)));
        let global = |slot: usize| boundary.get(slot).copied().unwrap_or_else(|| (first_inside + slot - boundary.len()) as u32);
        let globals = self.corners.iter().map(|&(slot, _)| global(slot)).collect();
        let normals = self.corners.iter().map(|&(_, normal)| put_to(place, [0.0; 3], normal)).collect();
        (globals, normals, &self.triangles)
    }
}

/// What the samples along an edge follow from: its curve and the shapes beside it, seen from the first
/// point of the curve, which comes with it. None for a curve or a surface that a few numbers do not tell.
fn edge_form(edge: &Edge, around: &[FaceNeeds]) -> Option<(Form, Point)> {
    let curve = edge.curve()?;
    let mut form = Form::default();
    let (first, last) = edge.parameter_range().ok()?;
    let (start, end) = edge.vertices();
    form.counts.push(usize::from(start == end));
    form.values.extend([first, last]);
    let anchor = match curve.kind() {
        CurveKind::BSpline => {
            let nurbs = curve.nurbs().ok()?;
            let anchor = position(*nurbs.points.first()?);
            form.counts.extend([1, nurbs.degree as usize, nurbs.points.len()]);
            for &point in &nurbs.points {
                form.add_vector(subtract(position(point), anchor));
                form.values.push(point[3]);
            }
            form.values.extend(&nurbs.knots);
            anchor
        }
        CurveKind::Line => {
            let anchor = edge.point_at(first).ok()?;
            form.counts.push(2);
            form.add_vector(subtract(edge.point_at(last).ok()?, anchor));
            anchor
        }
        CurveKind::Circle => {
            let circle = curve.circle_frame().ok()?;
            form.counts.push(3);
            form.add_vector(circle.normal);
            form.values.push(circle.radius);
            // where on the circle a parameter is the frame does not tell: each arc has its own
            for share in ALONG_AN_ARC {
                form.add_vector(subtract(edge.point_at(first + share * (last - first)).ok()?, circle.center));
            }
            circle.center
        }
        _ => return None,
    };
    for needs in around {
        form.values.push(needs.limits.chord);
        match &needs.chart {
            // a plane asks for no samples along its edges
            Chart::Own(Analytic::Plane(_)) => form.counts.push(0),
            Chart::Free(free) => {
                let place = free.place()?;
                form.counts.extend([9, place.form]);
                form.add_vector(subtract(place.anchor, anchor));
            }
            chart => {
                let (kind, sizes, frame) = chart.exact_shape()?;
                form.counts.push(kind);
                form.values.extend(sizes);
                form.add_vector(subtract(frame.origin, anchor));
                for axis in [frame.x, frame.y, frame.z] {
                    form.add_vector(axis);
                }
                form.values.extend(needs.steps.map(|step| step.unwrap_or(-1.0)));
            }
        }
    }
    Some((form, anchor))
}

/// What a face's triangles follow from, its shape, its chord and the points of its boundary loop by loop, and
/// the place it is all seen from: on an exact shape turned to the boundary, so that a face lies the same way
/// there however its body is turned. None where the shape is not told by a few numbers.
pub(super) fn face_form(chart: &Chart, chord: f64, loops: &[Vec<LoopPoint>], boundary: &[u32], points: &[Point]) -> Option<(Form, Placement)> {
    let mut form = Form { counts: loops.iter().map(Vec::len).collect(), values: Vec::with_capacity(3 * boundary.len() + 4) };
    form.values.push(chord);
    let first = points[*boundary.first()? as usize];
    let middle = points[boundary[boundary.len() / 2] as usize];
    let place = match chart {
        Chart::Free(free) => {
            let place = free.place()?;
            form.counts.extend([9, place.form]);
            at(place.anchor)
        }
        chart => {
            let (kind, sizes, frame) = chart.exact_shape()?;
            form.counts.push(kind);
            form.values.extend(sizes);
            let handed = dot(cross(frame.x, frame.y), frame.z);
            form.counts.push(usize::from(handed > 0.0));
            turned_to(chart, &frame, first, middle)?
        }
    };
    for &global in boundary {
        form.add_vector(seen_from(&place, subtract(points[global as usize], place.origin)));
    }
    // where the boundary comes to one point twice
    let mut met: HashMap<u32, usize, BuildHasherDefault<IndexHasher>> = HashMap::default();
    for (index, &global) in boundary.iter().enumerate() {
        if let Some(earlier) = met.insert(global, index) {
            form.counts.extend([earlier, index]);
        }
    }
    Some((form, place))
}

/// The place on an exact shape that two points of a face's boundary lead to.
fn turned_to(chart: &Chart, frame: &Frame, first: Point, middle: Point) -> Option<Placement> {
    let square_to = |vector: Vector, axis: Vector| combine(vector, &[(-dot(vector, axis), axis)]);
    let (origin, z, arm) = match chart {
        Chart::Own(Analytic::Plane(_)) => {
            let normal = normalized(cross(frame.x, frame.y));
            (first, normal, square_to(subtract(middle, first), normal))
        }
        Chart::Stereographic { .. } => {
            let z = normalized(subtract(first, frame.origin));
            (frame.origin, z, square_to(subtract(middle, frame.origin), z))
        }
        _ => {
            let along = dot(subtract(first, frame.origin), frame.z);
            let is_cylinder = matches!(chart, Chart::Own(Analytic::Cone { slope, .. }) if *slope == 0.0);
            let origin = if is_cylinder { combine(frame.origin, &[(along, frame.z)]) } else { frame.origin };
            (origin, frame.z, square_to(subtract(first, frame.origin), frame.z))
        }
    };
    if length(arm) < SHORTEST_ARM {
        return None;
    }
    let x = normalized(arm);
    Some(Frame { origin, x, y: cross(z, x), z })
}
