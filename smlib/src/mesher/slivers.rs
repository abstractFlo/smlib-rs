// SPDX-License-Identifier: Apache-2.0
//! Turned slivers: three points almost on one line across a bend, as beside a side of a free-form face that
//! shrinks to a point. Their triangle stands on the surface, as high as its longest side sags, and rounding
//! alone can turn it against its normals. It and the triangle at that side are joined the other way; in a face
//! with a pole, what that leaves tall is split once, and that is kept where the face gets better by it.

use super::chart::Chart;
use super::faces::{inside_triangles, lands_on_a_corner, leave_out_flaps_at_poles, longest_side, middle_of_side, refine, Cdt, FaceMesh, IndexHasher, FLATTEST_TILTING};
use super::near::{limits_at, Grade};
use super::{trace, Limits};
use crate::analytic::{self, dot};
use crate::{Point, Vector};
use spade::handles::{FixedFaceHandle, FixedVertexHandle, InnerTag};
use spade::Triangulation;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

/// The height of a turned sliver, as a share of the chord, from which it is split.
const TALL_SLIVER: f64 = 0.01;

/// How a triangle lies turned over.
#[derive(Clone, Copy)]
pub(super) enum Turned {
    /// wide enough for its plane to say which way the surface lies under it
    Folded,
    /// narrower than that: it stands on the surface more than it lies on it, and no face is given up for it
    Sliver,
}

/// Whether a triangle's corners go round the other way in space than in the parameters, where the chart's
/// normals follow its parameters; None also where it is lower than the mesh tells points apart, its side only
/// rounding. Judged on the points as the mesh holds them, whose rounding alone can turn a standing triangle.
pub(super) fn turned_over(shape: &Chart, limits: &Limits, spots: [Point; 3], normals: [Vector; 3]) -> Option<Turned> {
    if !shape.normal_follows_parameters() {
        return None;
    }
    let spots = spots.map(|spot| spot.map(|coordinate| f64::from(coordinate as f32)));
    let across = analytic::cross(analytic::subtract(spots[1], spots[0]), analytic::subtract(spots[2], spots[0]));
    let toward = [0, 1, 2].map(|axis| normals[0][axis] + normals[1][axis] + normals[2][axis]);
    if dot(across, toward) >= 0.0 {
        return None;
    }
    let (_, longest) = longest_side(spots);
    if dot(across, across) < limits.shortest_bent.powi(2) * longest {
        return None;
    }
    if dot(across, across) < (FLATTEST_TILTING * longest).powi(2) {
        return Some(Turned::Sliver);
    }
    Some(Turned::Folded)
}

/// What the triangles of a face are judged by.
struct Judge<'mesh, 'body> {
    face_mesh: &'mesh FaceMesh<'body>,
    limits: &'mesh Limits,
    grade: Option<&'mesh Grade>,
    points: &'mesh [Point],
}

impl Judge<'_, '_> {
    fn spots(&self, corners: [usize; 3]) -> [Point; 3] {
        corners.map(|local| self.points[self.face_mesh.globals[local] as usize])
    }

    fn limits_for(&self, corners: [usize; 3]) -> Limits {
        limits_at(self.grade, self.limits, &self.spots(corners))
    }

    fn turned(&self, corners: [usize; 3]) -> Option<Turned> {
        turned_over(&self.face_mesh.chart, &self.limits_for(corners), self.spots(corners), corners.map(|local| self.face_mesh.normals[local]))
    }

    fn is_turned_sliver(&self, corners: [usize; 3]) -> bool {
        matches!(self.turned(corners), Some(Turned::Sliver))
    }

    /// How high a triangle is over its longest side, as a share of the chord there.
    fn height(&self, corners: [usize; 3]) -> f64 {
        let spots = self.spots(corners);
        let across = analytic::cross(analytic::subtract(spots[1], spots[0]), analytic::subtract(spots[2], spots[0]));
        (dot(across, across) / longest_side(spots).1).sqrt() / self.limits_for(corners).chord
    }
}

/// A face's triangles inside its loops by their corners' local indices, the turned slivers among them flipped.
pub(super) struct Mended {
    triangles: Vec<[usize; 3]>,
    /// where in the triangulation the slivers lie that no flip mends
    slivers: Vec<FixedFaceHandle<InnerTag>>,
    /// the highest of them, as a share of the chord
    highest: f64,
}

/// None where the face's mesh folds over.
pub(super) fn mend(face_mesh: &FaceMesh, limits: &Limits, grade: Option<&Grade>, points: &[Point]) -> Option<Mended> {
    let mut inside = inside_triangles(&face_mesh.cdt);
    leave_out_flaps_at_poles(face_mesh, &mut inside);
    let judge = Judge { face_mesh, limits, grade, points };
    let has_turned_slivers = unfolded(&judge, &inside)?;
    let inner = || face_mesh.cdt.inner_faces().filter(|triangle| inside[triangle.fix().index()]);
    let triangles: Vec<[usize; 3]> = inner().map(|triangle| triangle.vertices().map(|vertex| vertex.data().local)).collect();
    if !has_turned_slivers {
        return Some(Mended { triangles, slivers: Vec::new(), highest: 0.0 });
    }
    let mut sided = Sided::new(&face_mesh.globals, triangles);
    let left = flip_turned_slivers(&judge, &mut sided);
    let highest = left.iter().map(|&place| judge.height(sided.triangles[place])).fold(0.0, f64::max);
    // a flip leaves no turned triangle, so each of those left lies where it did in the triangulation
    let handles: Vec<FixedFaceHandle<InnerTag>> = inner().map(|triangle| triangle.fix()).collect();
    Some(Mended { triangles: sided.triangles, slivers: left.into_iter().map(|place| handles[place]).collect(), highest })
}

/// None where a triangle lies folded over on the surface: such a mesh is not handed out. Else whether there
/// are turned slivers.
fn unfolded(judge: &Judge, inside: &[bool]) -> Option<bool> {
    let face_mesh = judge.face_mesh;
    let mut has_turned_slivers = false;
    if !face_mesh.chart.normal_follows_parameters() {
        return Some(has_turned_slivers);
    }
    for triangle in face_mesh.cdt.inner_faces().filter(|triangle| inside[triangle.fix().index()]) {
        let locals = triangle.vertices().map(|vertex| vertex.data().local);
        let globals = locals.map(|local| face_mesh.globals[local]);
        if globals[0] == globals[1] || globals[1] == globals[2] || globals[0] == globals[2] {
            continue;
        }
        match judge.turned(locals) {
            Some(Turned::Folded) => return trace("a free-form face's mesh folds over"),
            Some(Turned::Sliver) => has_turned_slivers = true,
            None => {}
        }
    }
    Some(has_turned_slivers)
}

/// A face's triangles as they are flipped, found by their sides.
struct Sided<'mesh> {
    globals: &'mesh [u32],
    triangles: Vec<[usize; 3]>,
    /// from the ends of a side, in the order its triangle goes round them, to that triangle's place
    at_side: HashMap<(u32, u32), usize, BuildHasherDefault<IndexHasher>>,
}

impl<'mesh> Sided<'mesh> {
    fn new(globals: &'mesh [u32], triangles: Vec<[usize; 3]>) -> Self {
        let at_side = HashMap::with_capacity_and_hasher(3 * triangles.len(), BuildHasherDefault::default());
        let mut sided = Sided { globals, triangles, at_side };
        for place in 0..sided.triangles.len() {
            sided.add_sides(place);
        }
        sided
    }

    fn sides(&self, corners: [usize; 3]) -> [(u32, u32); 3] {
        [0, 1, 2].map(|side| (self.globals[corners[side]], self.globals[corners[(side + 1) % 3]]))
    }

    /// A triangle on a pole's line has none: those beside it are each other's neighbours across it.
    fn add_sides(&mut self, place: usize) {
        let sides = self.sides(self.triangles[place]);
        if sides.iter().all(|&(from, to)| from != to) {
            self.at_side.extend(sides.map(|side| (side, place)));
        }
    }

    /// The triangle on the other side of the side `from` to `to`: its place, and its corners from `to`'s point
    /// on, then from `from`'s, then the third. At a pole they can be other corners than `from` and `to`.
    fn across(&self, from: usize, to: usize) -> Option<(usize, [usize; 3])> {
        let side = (self.globals[to], self.globals[from]);
        let &place = self.at_side.get(&side)?;
        let far = self.triangles[place];
        let start = (0..3).find(|&start| self.sides(far)[start] == side)?;
        Some((place, [0, 1, 2].map(|step| far[(start + step) % 3])))
    }

    fn has_side_between(&self, first: usize, second: usize) -> bool {
        let (first, second) = (self.globals[first], self.globals[second]);
        self.at_side.contains_key(&(first, second)) || self.at_side.contains_key(&(second, first))
    }

    fn replace(&mut self, places: [usize; 2], corners: [[usize; 3]; 2]) {
        for place in places {
            for side in self.sides(self.triangles[place]) {
                self.at_side.remove(&side);
            }
        }
        for (place, corners) in places.into_iter().zip(corners) {
            self.triangles[place] = corners;
            self.add_sides(place);
        }
    }
}

/// Joins turned slivers the other way for as long as that mends any: the places of those that are left.
fn flip_turned_slivers(judge: &Judge, sided: &mut Sided) -> Vec<usize> {
    let mut left: Vec<usize> = (0..sided.triangles.len()).filter(|&place| judge.is_turned_sliver(sided.triangles[place])).collect();
    let mut has_flipped = true;
    while has_flipped {
        has_flipped = false;
        left.retain(|&place| {
            // another sliver's flip may have taken this one along
            if !judge.is_turned_sliver(sided.triangles[place]) {
                return false;
            }
            let is_mended = flip_at(judge, sided, place);
            has_flipped |= is_mended;
            !is_mended
        });
    }
    left
}

/// Joins the sliver at this place and the triangle at its longest side the other way, from its third corner to
/// the one across, where both then fit; whether it did.
fn flip_at(judge: &Judge, sided: &mut Sided, place: usize) -> bool {
    let sliver = sided.triangles[place];
    let (side, _) = longest_side(judge.spots(sliver));
    let [from, to, corner] = [0, 1, 2].map(|step| sliver[(side + step) % 3]);
    let Some((across, [at_end, at_start, opposite])) = sided.across(from, to) else {
        return false;
    };
    if sided.has_side_between(corner, opposite) {
        return false;
    }
    let Some(flipped) = flip(judge, &judge.limits_for(sliver), corner, [at_start, at_end], opposite) else {
        return false;
    };
    sided.replace([place, across], flipped);
    true
}

/// The two triangles that a sliver and the one across its longest side become where they are joined from the
/// sliver's third corner, `corner`, to the other's, `opposite`. `ends` are the other's own corners at that side,
/// in the order the sliver goes along it: at a pole they have other normals. None where the two would not both
/// lie the right way within the chord.
fn flip(judge: &Judge, limits: &Limits, corner: usize, ends: [usize; 2], opposite: usize) -> Option<[[usize; 3]; 2]> {
    let face_mesh = judge.face_mesh;
    // two points of the boundary may be joined by the face beside this one
    let is_on_boundary = corner < face_mesh.along.len() && opposite < face_mesh.along.len();
    if is_on_boundary || face_mesh.globals[corner] == face_mesh.globals[opposite] {
        return None;
    }
    let flipped = [[corner, ends[0], opposite], [corner, opposite, ends[1]]];
    let fits = |corners: [usize; 3]| {
        let spots = judge.spots(corners);
        if turned_over(&face_mesh.chart, limits, spots, corners.map(|local| face_mesh.normals[local])).is_some() {
            return false;
        }
        let parameters = corners.map(|local| face_mesh.parameters[local]);
        let centre = [0, 1].map(|axis| (parameters[0][axis] + parameters[1][axis] + parameters[2][axis]) / 3.0);
        face_mesh.chart.deviation(centre, [0, 1, 2].map(|axis| (spots[0][axis] + spots[1][axis] + spots[2][axis]) / 3.0), limits.chord) <= limits.chord
    };
    flipped.iter().all(|&corners| fits(corners)).then_some(flipped)
}

/// The face's triangles with the tall slivers that no flip mends split, once; as the flips left them where the
/// face has no pole, where the split fails and where it makes the face no better.
pub(super) fn split_where_it_helps(face_mesh: &mut FaceMesh, mended: Mended, limits: &Limits, grade: Option<&Grade>, points: &mut Vec<Point>) -> Vec<[usize; 3]> {
    // without a pole they lie along a side of the domain, where a point only draws more of them
    if mended.slivers.is_empty() || !face_mesh.chart.has_pole() {
        return mended.triangles;
    }
    let (own_points, all_points) = (face_mesh.parameters.len(), points.len());
    match split_and_mend(face_mesh, &mended.slivers, limits, grade, points) {
        Some(split) if split.slivers.len() <= mended.slivers.len() && split.highest <= mended.highest => split.triangles,
        _ => {
            face_mesh.forget_from(own_points);
            points.truncate(all_points);
            mended.triangles
        }
    }
}

/// None where none of the slivers is to be split, or the face fails with the points put in.
fn split_and_mend(face_mesh: &mut FaceMesh, slivers: &[FixedFaceHandle<InnerTag>], limits: &Limits, grade: Option<&Grade>, points: &mut Vec<Point>) -> Option<Mended> {
    let added = split_slivers(face_mesh, slivers, limits, grade, points)?;
    if added.is_empty() {
        return None;
    }
    let shape = face_mesh.chart;
    let around = inside_triangles_round(&face_mesh.cdt, &added);
    refine(face_mesh, &shape, limits, grade, points, Some(around))?;
    mend(face_mesh, limits, grade, points)
}

/// Where to split a turned sliver: across its longest side, which halves that side and quarters its sag. None
/// where it is low enough to be left as it is, and where that side is the boundary, as a point in the centre
/// would only make narrower slivers.
fn sliver_split(corners: [[f64; 2]; 3], spots: [Point; 3], constrained: [bool; 3], limits: &Limits) -> Option<[f64; 2]> {
    let (side, span) = longest_side(spots);
    let across = analytic::cross(analytic::subtract(spots[1], spots[0]), analytic::subtract(spots[2], spots[0]));
    let is_tall = dot(across, across) >= (TALL_SLIVER * limits.chord).powi(2) * span;
    (is_tall && !constrained[side]).then(|| middle_of_side(corners, side))
}

/// Points put on the longest sides of those of the slivers that are tall: the points added. Only once the face
/// is done, as slivers that come and go on the way there would draw points without need.
fn split_slivers(face_mesh: &mut FaceMesh, slivers: &[FixedFaceHandle<InnerTag>], limits: &Limits, grade: Option<&Grade>, points: &mut Vec<Point>) -> Option<Vec<FixedVertexHandle>> {
    let mut wanted: Vec<([f64; 2], (Point, Vector), FixedVertexHandle)> = Vec::new();
    let mut seen: HashSet<(u64, u64), BuildHasherDefault<IndexHasher>> = HashSet::default();
    for &sliver in slivers {
        let triangle = face_mesh.cdt.face(sliver);
        let locals = triangle.vertices().map(|vertex| vertex.data().local);
        let spots = locals.map(|local| points[face_mesh.globals[local] as usize]);
        let constrained = triangle.adjacent_edges().map(|side| side.as_undirected().data().is_constraint_edge());
        let here = limits_at(grade, limits, &spots);
        let Some(at) = sliver_split(locals.map(|local| face_mesh.parameters[local]), spots, constrained, &here) else {
            continue;
        };
        let (point, normal) = face_mesh.chart.point_and_normal(at[0], at[1]);
        if !lands_on_a_corner(point, spots, &here) && seen.insert((at[0].to_bits(), at[1].to_bits())) {
            wanted.push((at, (point, normal), triangle.vertices()[0].fix()));
        }
    }
    let mut added = Vec::with_capacity(wanted.len());
    for (at, surface, near) in wanted {
        // a face with all the points it may take keeps its slivers
        if face_mesh.is_full() {
            break;
        }
        added.push(face_mesh.add_inside(at, surface, near, points)?);
    }
    Some(added)
}

/// The triangles inside the loops with one of these points for a corner, each once.
fn inside_triangles_round(cdt: &Cdt, vertices: &[FixedVertexHandle]) -> Vec<FixedFaceHandle<InnerTag>> {
    let inside = inside_triangles(cdt);
    let around = vertices.iter().flat_map(|&vertex| cdt.vertex(vertex).out_edges().filter_map(|edge| edge.face().as_inner().map(|triangle| triangle.fix())));
    let mut triangles: Vec<_> = around.filter(|triangle| inside[triangle.index()]).collect();
    triangles.sort_unstable_by_key(|triangle| triangle.index());
    triangles.dedup();
    triangles
}
