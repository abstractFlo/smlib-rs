// SPDX-License-Identifier: Apache-2.0
//! How a face's surface is laid out in the plane the mesher triangulates in: a plane, cone or torus
//! in its own parameters; a sphere seen from a point of it outside the face (stereographically),
//! which has no poles and no seam, keeps angles, and takes circles on the sphere to circles in the
//! plane, so that a Delaunay triangulation there is one on the sphere; any other surface in the
//! parameters SMLib gives it, evaluated by SMLib.

use super::loops::unwrapped;
use super::memory::Recall;
use super::repeats::{plane_of, Repeats, SurfacePlace};
use super::{angle_step, trace, Limits};
use crate::analytic::{combine, cross, dot, length, normalized, subtract, Analytic, Frame};
use crate::{Edge, Face, Point, Surface, SurfaceKind, Vector, Vertex};
use std::f64::consts::PI;

#[derive(Clone, Copy)]
pub(super) enum Chart<'body> {
    /// the shape's own parameters
    Own(Analytic),
    /// (x, y) / (radius + z) of the sphere's points in a frame at its centre: the frame's z axis
    /// the middle of the face, the point the sphere is seen from at -z, outside the face; for a
    /// whole sphere (`whole`) the sphere's own frame, the face meshed in two halves
    Stereographic { frame: Frame, radius: f64, whole: bool },
    /// a free-form surface in SMLib's parameters
    Free(FreeForm<'body>),
}

/// The directions from a sphere's centre to a few points along an edge of its face.
fn directions_along(edge: &Edge, centre: Point) -> Option<[Vector; 5]> {
    let (first, last) = edge.parameter_range().ok()?;
    let mut directions = [[0.0; 3]; 5];
    for (step, direction) in directions.iter_mut().enumerate() {
        *direction = normalized(subtract(edge.point_at(first + (last - first) * step as f64 / 4.0).ok()?, centre));
    }
    Some(directions)
}

/// The directions from a sphere's centre to the middle of each hole of its face: of the edges that share vertices,
/// the seam left out, which has the face on both sides and runs from one hole to another.
fn hole_middles(face: &Face, centre: Point) -> Vec<Vector> {
    let mut holes: Vec<(Vec<Vertex>, Vector)> = Vec::new();
    for edge in face.edges() {
        if edge.faces().iter().all(|other| other == face) {
            continue;
        }
        let (start, end) = edge.vertices();
        let mut vertices: Vec<Vertex> = start.into_iter().chain(end).collect();
        let mut sum = directions_along(&edge, centre).into_iter().flatten().fold([0.0; 3], |sum, direction| combine(sum, &[(1.0, direction)]));
        holes.retain(|(others, other_sum)| {
            let is_of_the_same_hole = others.iter().any(|vertex| vertices.contains(vertex));
            if is_of_the_same_hole {
                vertices.extend_from_slice(others);
                sum = combine(sum, &[(1.0, *other_sum)]);
            }
            !is_of_the_same_hole
        });
        holes.push((vertices, sum));
    }
    holes.into_iter().map(|(_, sum)| normalized(sum)).collect()
}

/// A free-form surface as the mesher lays it out: SMLib's parameters, u and v swapped where only v
/// goes round (the mesher winds round u) or where a line of u shrinks to a point (the mesher's poles
/// lie where v ends), its domain and periods (0 where it does not go round), about how long a unit
/// of each parameter is in space across the face, at most how far, in angle, its normal turns
/// along a unit of each, and the points the lines at the low and the high end of v shrink to.
#[derive(Clone, Copy)]
pub(super) struct FreeForm<'body> {
    surface: Surface<'body>,
    swapped: bool,
    low: [f64; 2],
    high: [f64; 2],
    periods: [f64; 2],
    lengths: [f64; 2],
    turning: [f64; 2],
    poles: [Option<Point>; 2],
    /// None for a surface that is not compared with others
    place: Option<SurfacePlace>,
}

impl std::fmt::Debug for Chart<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chart::Own(shape) => write!(formatter, "{shape:?}"),
            Chart::Stereographic { frame, radius, .. } => write!(formatter, "sphere at {:?} of radius {radius}", frame.origin),
            Chart::Free(free) => write!(formatter, "free-form {:?} over {:?} to {:?}", free.surface.kind(), free.low, free.high),
        }
    }
}

/// What `FreeForm` measures of a surface, without the surface itself: what a memory can keep.
#[derive(Clone, Copy)]
pub(super) struct Measures {
    pub(super) swapped: bool,
    pub(super) low: [f64; 2],
    pub(super) high: [f64; 2],
    pub(super) periods: [f64; 2],
    pub(super) lengths: [f64; 2],
    pub(super) turning: [f64; 2],
    pub(super) poles: [Option<Point>; 2],
}

/// An edge along a side of a free-form surface's domain, at the side's own pace: how far along the
/// edge a sample is tells its parameters. Searched for from the sample's point they can be missed
/// where the surface runs out to a tip and turns back on itself within a fraction of the chord.
#[derive(Clone, Copy)]
pub(super) struct Side {
    start: [f64; 2],
    end: [f64; 2],
}

impl Side {
    /// The parameters at this share of the edge's way.
    pub(super) fn at(&self, share: f64) -> [f64; 2] {
        [0, 1].map(|axis| if share >= 1.0 { self.end[axis] } else { self.start[axis] + share * (self.end[axis] - self.start[axis]) })
    }
}

/// How far an edge may run off a side of the domain and still count as running along it, as a share
/// of the chord.
const ON_THE_SIDE: f64 = 1e-3;

/// Below this share of its length a free-form surface's line counts as shrunk to a point.
const SHRUNK: f64 = 1e-6;

/// Newton steps that bring a point's parameters onto it, at most
const NEWTON_STEPS: usize = 12;
/// Newton steps toward the point of a surface nearest to a triangle's, at most: from the parameters in the
/// middle of the triangle it can lie well off to the side, where the surface's points lie unevenly
const NEAREST_STEPS: usize = 5;
/// a step that leaves more than this share of the distance does not lead on
const HARDLY_NEARER: f64 = 0.999;

impl<'body> FreeForm<'body> {
    pub(super) fn place(&self) -> Option<SurfacePlace> {
        self.place
    }

    pub(super) fn placed(self, place: SurfacePlace) -> Self {
        FreeForm { place: Some(place), ..self }
    }

    pub(super) fn measures(&self) -> Measures {
        let FreeForm { swapped, low, high, periods, lengths, turning, poles, .. } = *self;
        Measures { swapped, low, high, periods, lengths, turning, poles }
    }

    /// The layout of a surface measured before, not yet compared with others.
    pub(super) fn with_measures(surface: Surface<'body>, measures: Measures) -> FreeForm<'body> {
        let Measures { swapped, low, high, periods, lengths, turning, poles } = measures;
        FreeForm { surface, swapped, low, high, periods, lengths, turning, poles, place: None }
    }

    /// The layout of an equal surface at another place.
    pub(super) fn moved_to<'other>(&self, surface: Surface<'other>, place: SurfacePlace) -> FreeForm<'other> {
        let way = self.place.map_or([0.0; 3], |own| place.way_from(&own));
        let poles = self.poles.map(|pole| pole.map(|pole| combine(pole, &[(1.0, way)])));
        FreeForm { surface, poles, place: Some(place), ..*self }
    }

    pub(super) fn new(face: &Face<'body>) -> Option<FreeForm<'body>> {
        let (in_u, in_v) = face.surface().is_periodic();
        let free = FreeForm::laid_out(face, in_v && !in_u)?;
        // a side that shrinks to a point (a pole: a surface turned round an axis it touches, a patch
        // with three corners) is laid out as a line of u, the mesher's poles lying where v ends
        let shrunk = |free: &FreeForm, axis: usize| [free.shrinks_to(axis, free.low[axis]), free.shrinks_to(axis, free.high[axis])];
        let mut free = if shrunk(&free, 0).contains(&true) && free.periods == [0.0; 2] { FreeForm::laid_out(face, !free.swapped)? } else { free };
        if shrunk(&free, 0).contains(&true) {
            return trace("a free-form face with sides across both parameters that shrink to points");
        }
        let middle = 0.5 * (free.low[0] + free.high[0]);
        let ends = shrunk(&free, 1);
        free.poles = [0, 1].map(|end| ends[end].then(|| free.point([middle, [free.low[1], free.high[1]][end]])));
        Some(free)
    }

    /// The surface laid out in SMLib's parameters or, `swapped`, in v and u.
    fn laid_out(face: &Face<'body>, swapped: bool) -> Option<FreeForm<'body>> {
        let surface = face.surface();
        let (low, high) = surface.uv_domain();
        let (in_u, in_v) = surface.is_periodic();
        let order = |pair: [f64; 2]| if swapped { [pair[1], pair[0]] } else { pair };
        let periods = order([if in_u { high[0] - low[0] } else { 0.0 }, if in_v { high[1] - low[1] } else { 0.0 }]);
        let (low, high) = (order(low), order(high));
        let mut free = FreeForm { surface, swapped, low, high, periods, lengths: [1.0, 1.0], turning: [0.0, 0.0], poles: [None; 2], place: None };
        // over a grid on the face's part of the domain: the mean length of a unit of u and of v, and
        // the most its normal turns per unit of each
        let (face_low, face_high) = face.uv_domain();
        let (face_low, face_high) = (order(face_low), order(face_high));
        const ACROSS: usize = 7;
        let spacing = [0, 1].map(|axis| (face_high[axis] - face_low[axis]) / (ACROSS - 1) as f64);
        let mut sums = [0.0; 2];
        let mut normals = Vec::with_capacity(ACROSS * ACROSS);
        for column in 0..ACROSS {
            for row in 0..ACROSS {
                let at = [face_low[0] + column as f64 * spacing[0], face_low[1] + row as f64 * spacing[1]];
                let (_, along_u, along_v) = free.derivatives(at)?;
                sums[0] += length(along_u);
                sums[1] += length(along_v);
                normals.push(normalized(cross(along_u, along_v)));
            }
        }
        free.lengths = sums.map(|sum| sum / (ACROSS * ACROSS) as f64);
        let angle = |first: Vector, second: Vector| if length(first) > 0.0 && length(second) > 0.0 { dot(first, second).clamp(-1.0, 1.0).acos() } else { 0.0 };
        for column in 0..ACROSS {
            for row in 0..ACROSS {
                let normal = normals[column * ACROSS + row];
                if column + 1 < ACROSS && spacing[0] > 0.0 {
                    free.turning[0] = free.turning[0].max(angle(normal, normals[(column + 1) * ACROSS + row]) / spacing[0]);
                }
                if row + 1 < ACROSS && spacing[1] > 0.0 {
                    free.turning[1] = free.turning[1].max(angle(normal, normals[column * ACROSS + row + 1]) / spacing[1]);
                }
            }
        }
        if !free.lengths.iter().all(|length| length.is_finite() && *length > 0.0) {
            return trace("a free-form face without extent in one of its parameters");
        }
        Some(free)
    }

    /// The unit normal from the derivatives at `at`; at a pole the one it nears along the line of
    /// constant u there.
    fn unit_normal(&self, at: [f64; 2], along_u: Vector, along_v: Vector) -> Vector {
        let normal = cross(along_u, along_v);
        // a side that shrinks to a point may do so only nearly (SMLib's corner patches of a fillet): the derivative
        // along it is then small but not 0, and the cross product points anywhere
        let on_pole = (0..2).any(|end| self.poles[end].is_some() && at[1] == [self.low[1], self.high[1]][end]);
        if self.poles == [None; 2] || (!on_pole && length(normal) > 1e-12 * self.lengths[0] * self.lengths[1]) {
            return normalized(normal);
        }
        let inward = 1e-6 * (self.high[1] - self.low[1]);
        let v = if at[1] - self.low[1] < self.high[1] - at[1] { at[1] + inward } else { at[1] - inward };
        self.derivatives([at[0], v]).map_or([f64::NAN; 3], |(_, along_u, along_v)| normalized(cross(along_u, along_v)))
    }

    /// Which end of v's pole a point lies on, within `margin`.
    fn pole_at(&self, point: Point, margin: f64) -> Option<usize> {
        (0..2).find(|&end| self.poles[end].is_some_and(|pole| length(subtract(point, pole)) <= margin))
    }

    /// The side of the domain that an edge runs along at its pace, seen at a few of its points; None
    /// where it runs along none, or where several sides lie on each other.
    fn side_along(&self, edge: &Edge, near: f64) -> Option<Side> {
        const SHARES: [f64; 5] = [0.0, 1.0, 0.5, 0.21, 0.83];
        let (first, last) = edge.parameter_range().ok()?;
        let points: Vec<Point> = SHARES.iter().map(|share| edge.point_at(first + share * (last - first)).ok()).collect::<Option<_>>()?;
        let (low, high) = (self.low, self.high);
        let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
        let mut found = None;
        for corner in 0..4 {
            let (start, end) = (corners[corner], corners[(corner + 1) % 4]);
            for side in [Side { start, end }, Side { start: end, end: start }] {
                let runs_along = SHARES.iter().zip(&points).all(|(&share, &point)| length(subtract(self.point(side.at(share)), point)) <= near);
                if runs_along && found.replace(side).is_some() {
                    return None;
                }
            }
        }
        found
    }

    /// How many grid lines a unit of parameter `axis` needs, piece by piece of the stretch from `low`
    /// to `high`: where the normal turns along it, a line a step apart by the chord and the angle,
    /// the most any line across the face needs there. Along each line the normal is looked at in
    /// wide steps first; where it turns by more than the angle between two of them, the turning is
    /// summed over a few samples within each piece, so that a bend that turns back within it still
    /// counts.
    fn densities(&self, axis: usize, low: [f64; 2], high: [f64; 2], limits: &Limits) -> Vec<f64> {
        const PIECES: usize = 32;
        const WITHIN: usize = 2;
        const WIDE: usize = 2 * WITHIN;
        const ACROSS: usize = 9;
        let other = 1 - axis;
        let samples = PIECES * WITHIN;
        let piece_width = (high[axis] - low[axis]) / PIECES as f64;
        let mut densities = vec![0.0; PIECES];
        for across in 0..ACROSS {
            // the normal at a sample along the line, and how long a unit of the parameter is there
            let look = |sample: usize| -> Option<(Vector, f64)> {
                let mut at = [0.0; 2];
                at[other] = low[other] + (high[other] - low[other]) * across as f64 / (ACROSS - 1) as f64;
                at[axis] = low[axis] + (high[axis] - low[axis]) * sample as f64 / samples as f64;
                let (_, along_u, along_v) = self.derivatives(at)?;
                let normal = cross(along_u, along_v);
                (length(normal) > 0.0).then(|| (normalized(normal), length(if axis == 0 { along_u } else { along_v })))
            };
            let angle = |first: Vector, second: Vector| dot(first, second).clamp(-1.0, 1.0).acos();
            let mut count_piece = |piece: usize, turned: f64, speed: f64| {
                let turning = turned / piece_width;
                if turning > 1e-9 && speed > 0.0 {
                    // at the tip of a face the normal turns over a length of nearly nothing, or is
                    // only rounding where the line across it shrinks to a point
                    let most = speed / limits.shortest_bent;
                    densities[piece] = f64::max(densities[piece], (turning / angle_step(speed / turning, limits)).min(most));
                }
            };
            let mut start = look(0);
            for wide in 0..samples / WIDE {
                let first_sample = wide * WIDE;
                let end = look(first_sample + WIDE);
                let turned = start.zip(end).map(|((first, _), (second, _))| angle(first, second));
                if let (Some(turned), Some((_, first_speed)), Some((_, second_speed))) = (turned.filter(|turned| *turned <= limits.surface_angle), start, end) {
                    for piece in 0..WIDE / WITHIN {
                        count_piece(first_sample / WITHIN + piece, turned * WITHIN as f64 / WIDE as f64, 0.5 * (first_speed + second_speed));
                    }
                } else {
                    let mut previous = start;
                    for piece in 0..WIDE / WITHIN {
                        let (mut turned, mut travelled) = (0.0, 0.0);
                        for step in 1..=WITHIN {
                            let sample = piece * WITHIN + step;
                            let current = if sample == WIDE { end } else { look(first_sample + sample) };
                            if let (Some((first, _)), Some((second, speed))) = (previous, current) {
                                turned += angle(first, second);
                                travelled += speed;
                            }
                            previous = current;
                        }
                        count_piece(first_sample / WITHIN + piece, turned, travelled / WITHIN as f64);
                    }
                }
                start = end;
            }
        }
        densities
    }

    /// Whether the line where parameter `axis` is `value` shrinks to a point.
    fn shrinks_to(&self, axis: usize, value: f64) -> bool {
        let other = 1 - axis;
        let points: Vec<Point> = (0..4)
            .map(|quarter| {
                let mut at = [value; 2];
                at[other] = self.low[other] + 0.25 * quarter as f64 * (self.high[other] - self.low[other]);
                self.point(at)
            })
            .collect();
        let reach = self.lengths[other] * (self.high[other] - self.low[other]);
        let spread = points.iter().map(|point| length(subtract(*point, points[0]))).fold(0.0, f64::max);
        spread.is_finite() && spread <= SHRUNK * reach
    }

    /// The parameters SMLib takes for these: inside the domain, by whole periods where it goes round.
    fn surface_parameters(&self, at: [f64; 2]) -> (f64, f64) {
        let inside =
            [0, 1].map(|axis| if self.periods[axis] > 0.0 { self.low[axis] + (at[axis] - self.low[axis]).rem_euclid(self.periods[axis]) } else { at[axis].clamp(self.low[axis], self.high[axis]) });
        if self.swapped {
            (inside[1], inside[0])
        } else {
            (inside[0], inside[1])
        }
    }

    /// (point, d/du, d/dv) in the chart's u and v
    fn derivatives(&self, at: [f64; 2]) -> Option<(Point, Vector, Vector)> {
        let (u, v) = self.surface_parameters(at);
        let (point, along_u, along_v) = self.surface.derivatives(u, v).ok()?;
        Some(if self.swapped { (point, along_v, along_u) } else { (point, along_u, along_v) })
    }

    fn point(&self, at: [f64; 2]) -> Point {
        let (u, v) = self.surface_parameters(at);
        self.surface.evaluate(u, v).unwrap_or([f64::NAN; 3])
    }

    /// The parameters one Newton step from `at` toward the surface's point nearest `point`, kept in
    /// the domain where it does not go round.
    fn step_toward(&self, point: Point, at: [f64; 2]) -> Option<[f64; 2]> {
        let (on, along_u, along_v) = self.derivatives(at)?;
        let off = subtract(on, point);
        let (uu, uv, vv) = (dot(along_u, along_u), dot(along_u, along_v), dot(along_v, along_v));
        let determinant = uu * vv - uv * uv;
        if determinant.abs() <= f64::EPSILON * uu * vv {
            return None;
        }
        let (right_u, right_v) = (-dot(along_u, off), -dot(along_v, off));
        let step = [(vv * right_u - uv * right_v) / determinant, (uu * right_v - uv * right_u) / determinant];
        Some([0, 1].map(|axis| if self.periods[axis] > 0.0 { at[axis] + step[axis] } else { (at[axis] + step[axis]).clamp(self.low[axis], self.high[axis]) }))
    }

    /// How far `point` lies from the surface, or any distance up to `enough` where it lies no further:
    /// Newton steps from `at`, where the surface is `off` away. Each comes to a point of the surface, so
    /// that none lies nearer than the surface does.
    fn distance(&self, point: Point, at: [f64; 2], off: f64, enough: f64) -> f64 {
        let (mut at, mut nearest) = (at, off);
        for _ in 0..NEAREST_STEPS {
            let Some(closer) = self.step_toward(point, at) else { break };
            let off = length(subtract(self.point(closer), point));
            // hardly nearer: that is the distance, or the step went astray; a NaN is no nearer either
            if off.is_nan() || off >= HARDLY_NEARER * nearest {
                break;
            }
            (at, nearest) = (closer, off);
            if nearest <= enough {
                break;
            }
        }
        nearest
    }

    /// The parameters of a point on the surface near `guess`, and how far the point lies from where
    /// they put it; Newton steps on the distance from `guess`.
    fn project(&self, point: Point, guess: [f64; 2]) -> Option<([f64; 2], f64)> {
        let mut at = guess;
        for _ in 0..NEWTON_STEPS {
            let next = self.step_toward(point, at)?;
            let step = [next[0] - at[0], next[1] - at[1]];
            at = next;
            if (step[0] * self.lengths[0]).hypot(step[1] * self.lengths[1]) <= 1e-12 * (1.0 + length(point)) {
                break;
            }
        }
        // a point on a side of the domain (an edge along it) exactly there, so that the loop runs
        // straight along it and leaves no sliver of a triangle between its points
        let at = [0, 1].map(|axis| {
            let (low, high) = (self.low[axis], self.high[axis]);
            let near = 1e-9 * (high - low);
            let from_low = if self.periods[axis] > 0.0 { unwrapped(at[axis], low, self.periods[axis]) } else { at[axis] };
            if (from_low - low).abs() <= near {
                at[axis] - from_low + low
            } else if self.periods[axis] == 0.0 && (at[axis] - high).abs() <= near {
                high
            } else {
                at[axis]
            }
        });
        let off = length(subtract(self.point(at), point));
        Some((at, off))
    }

    /// The parameters of a point anywhere on the surface: SMLib's closest point, or the nearest of a
    /// grid, brought onto it by Newton steps.
    fn locate(&self, point: Point) -> Option<([f64; 2], f64)> {
        let guess = match self.surface.closest_point(point).ok().and_then(|(_, uv, _)| uv) {
            Some(uv) if self.swapped => [uv[1], uv[0]],
            Some(uv) => uv,
            None => self.nearest_on_grid(point),
        };
        self.project(point, guess)
    }

    /// The parameters of the point nearest `point` on a coarse grid over the domain.
    fn nearest_on_grid(&self, point: Point) -> [f64; 2] {
        const ACROSS: usize = 9;
        let mut nearest = (f64::INFINITY, self.low);
        for column in 0..=ACROSS {
            for row in 0..=ACROSS {
                let at = [0, 1].map(|axis| self.low[axis] + (self.high[axis] - self.low[axis]) * [column, row][axis] as f64 / ACROSS as f64);
                let distance = length(subtract(self.point(at), point));
                if distance < nearest.0 {
                    nearest = (distance, at);
                }
            }
        }
        nearest.1
    }
}

impl<'body> Chart<'body> {
    /// The chart for a face, or None where none covers the face.
    pub(super) fn for_face(face: &Face<'body>, limits: &Limits, repeats: &mut Repeats<'body>, recall: &mut Recall<'body, '_>) -> Option<Chart<'body>> {
        let surface = face.surface();
        let Some(shape) = surface.analytic() else {
            if surface.kind() != SurfaceKind::BSpline {
                return FreeForm::new(face).map(Chart::Free);
            }
            let spline = surface.nurbs().ok()?;
            return match plane_of(&spline) {
                Some(plane) => Some(Chart::Own(plane)),
                None => {
                    recall.note_surface(face, &spline);
                    repeats.free_form(face, &spline, || recall.free_form(face)).map(Chart::Free)
                }
            };
        };
        let Analytic::Sphere { frame, radius } = shape else {
            return Some(Chart::Own(shape));
        };
        let mut around = Vec::new();
        for edge in face.edges() {
            around.extend(directions_along(&edge, frame.origin)?);
        }
        // the point to see the sphere from: as far from the face's edges as one of a few
        // directions comes, and off the face
        let mean = normalized(around.iter().fold([0.0; 3], |sum, direction| [sum[0] + direction[0], sum[1] + direction[1], sum[2] + direction[2]]));
        let (x, y, z) = (frame.x, frame.y, frame.z);
        let mut eyes: Vec<(f64, Vector)> = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 0.0, 1.0],
            [1.0, 0.0, -1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
            [1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ]
        .iter()
        .map(|weights| normalized(combine([0.0; 3], &[(weights[0], x), (weights[1], y), (weights[2], z)])))
        .chain([mean])
        .filter(|direction| length(*direction) > 0.0)
        .flat_map(|direction| [direction, direction.map(|coordinate| -coordinate)])
        // the nearest an edge comes to it, as the cosine of the angle between them
        .map(|eye| (around.iter().map(|&direction| dot(direction, eye)).fold(-1.0, f64::max), eye))
        .collect();
        eyes.sort_by(|first, second| first.0.total_cmp(&second.0));
        let on_face = (1e-3 * limits.chord).max(1e-9);
        // last the middle of each hole, for one too small for any of those to fall into
        let small_holes = std::iter::once_with(|| hole_middles(face, frame.origin)).flatten();
        for eye in eyes.into_iter().map(|(_, eye)| eye).chain(small_holes) {
            if face.closest_point(combine(frame.origin, &[(radius, eye)])).ok()?.1 > on_face {
                let middle = eye.map(|coordinate| -coordinate);
                let helper = if middle[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
                let chart_x = normalized(cross(helper, middle));
                return Some(Chart::Stereographic { frame: Frame { origin: frame.origin, x: chart_x, y: cross(middle, chart_x), z: middle }, radius, whole: false });
            }
        }
        // a face that meets no other (bounded by its seam alone) is the whole sphere, meshed in two
        // halves, each seen from the other's middle
        if face.edges().iter().all(|edge| edge.faces().iter().all(|other| other == face)) {
            return Some(Chart::Stereographic { frame, radius, whole: true });
        }
        trace("a sphere's face covers every point it could be seen from")
    }

    /// The kind of an exact shape, its sizes and where it lies; None for a free-form surface.
    pub(super) fn exact_shape(&self) -> Option<(usize, [f64; 2], Frame)> {
        match *self {
            Chart::Own(Analytic::Plane(frame)) => Some((0, [0.0; 2], frame)),
            Chart::Own(Analytic::Cone { frame, radius, slope }) => Some((1, [radius, slope], frame)),
            Chart::Own(Analytic::Sphere { frame, radius }) | Chart::Stereographic { frame, radius, .. } => Some((2, [radius, 0.0], frame)),
            Chart::Own(Analytic::Torus { frame, major, minor }) => Some((3, [major, minor], frame)),
            Chart::Free(_) => None,
        }
    }

    /// Whether this is a whole sphere's chart, which lays out no loops (`faces::mesh_whole_sphere`).
    pub(super) fn is_whole_sphere(&self) -> bool {
        matches!(self, Chart::Stereographic { whole: true, .. })
    }

    /// The side of a free-form surface's domain that an edge runs along (`Side`), None for other charts.
    pub(super) fn side_along(&self, edge: &Edge, limits: &Limits) -> Option<Side> {
        match self {
            Chart::Free(free) => free.side_along(edge, ON_THE_SIDE * limits.chord),
            _ => None,
        }
    }

    /// Whether a sample of an edge lies where the edge's side says.
    pub(super) fn lies_at(&self, at: [f64; 2], point: Point, limits: &Limits) -> bool {
        length(subtract(self.point(at[0], at[1]), point)) <= ON_THE_SIDE * limits.chord
    }

    /// Whether a line across the face at this v is a point in space: a side of a free-form surface's
    /// domain that shrinks to one.
    pub(super) fn is_pole(&self, v: f64) -> bool {
        match self {
            Chart::Free(free) => (0..2).any(|end| free.poles[end].is_some() && v == [free.low[1], free.high[1]][end]),
            _ => false,
        }
    }

    /// Whether a side of the domain shrinks to a point anywhere on this face.
    pub(super) fn has_pole(&self) -> bool {
        matches!(self, Chart::Free(free) if free.poles.iter().any(Option::is_some))
    }

    /// How far u and v run before they come round again: 0 where they do not.
    pub(super) fn periods(&self) -> [f64; 2] {
        match self {
            Chart::Own(shape) => {
                let periodic = shape.periodic();
                [periodic.0, periodic.1].map(|periodic| if periodic { 2.0 * PI } else { 0.0 })
            }
            Chart::Stereographic { .. } => [0.0; 2],
            Chart::Free(free) => free.periods,
        }
    }

    /// Whether the normal is the one of the parameters' own turn (u across v): a triangle whose
    /// corners go round the other way in them lies folded over on the surface.
    pub(super) fn normal_follows_parameters(&self) -> bool {
        matches!(self, Chart::Free(_))
    }

    pub(super) fn is_flat(&self) -> bool {
        matches!(self, Chart::Own(Analytic::Plane(_)))
    }

    pub(super) fn point(&self, u: f64, v: f64) -> Point {
        match self {
            Chart::Own(shape) => shape.point(u, v),
            Chart::Stereographic { frame, radius, .. } => {
                let squared = u * u + v * v;
                let scale = radius / (1.0 + squared);
                combine(frame.origin, &[(2.0 * u * scale, frame.x), (2.0 * v * scale, frame.y), ((1.0 - squared) * scale, frame.z)])
            }
            Chart::Free(free) => free.point([u, v]),
        }
    }

    /// The point at these parameters and the unit normal there, from one evaluation where the
    /// surface is free-form.
    pub(super) fn point_and_normal(&self, u: f64, v: f64) -> (Point, Vector) {
        match self {
            Chart::Free(free) => free.derivatives([u, v]).map_or(([f64::NAN; 3], [f64::NAN; 3]), |(point, along_u, along_v)| (point, free.unit_normal([u, v], along_u, along_v))),
            _ => (self.point(u, v), self.normal(u, v)),
        }
    }

    /// The shape's unit normal: a sphere's pointing away from its centre.
    pub(super) fn normal(&self, u: f64, v: f64) -> Vector {
        match self {
            Chart::Own(shape) => shape.normal(u, v),
            Chart::Stereographic { frame, .. } => normalized(subtract(self.point(u, v), frame.origin)),
            Chart::Free(free) => free.derivatives([u, v]).map_or([f64::NAN; 3], |(_, along_u, along_v)| free.unit_normal([u, v], along_u, along_v)),
        }
    }

    /// The parameters of a point on an analytic shape; None for a free-form one, whose points are
    /// found from a neighbour's (`loop_parameters`).
    pub(super) fn parameters(&self, point: Point) -> Option<[f64; 2]> {
        match self {
            Chart::Own(shape) => Some(shape.parameters(point)),
            Chart::Stereographic { frame, .. } => {
                let offset = subtract(point, frame.origin);
                let [along_x, along_y, along_z] = [dot(offset, frame.x), dot(offset, frame.y), dot(offset, frame.z)];
                let below = length(offset) + along_z;
                (below > 0.0).then(|| [along_x / below, along_y / below])
            }
            Chart::Free(_) => None,
        }
    }

    /// How far `linear`, a point of a triangle at `at` in the chart, lies from the surface, or any
    /// distance up to `enough` where it lies no further: from the shape where it is analytic; where it
    /// is free-form, from the surface's point at `at` where that is near enough, else from the nearest
    /// one (the point at `at` itself lies off to the side where the parametrization is uneven).
    pub(super) fn deviation(&self, at: [f64; 2], linear: Point, enough: f64) -> f64 {
        match self {
            Chart::Own(shape) => shape.distance(linear),
            Chart::Stereographic { frame, radius, .. } => (length(subtract(linear, frame.origin)) - radius).abs(),
            Chart::Free(free) => {
                let at_parameters = length(subtract(free.point(at), linear));
                if at_parameters <= enough {
                    return at_parameters;
                }
                free.distance(linear, at, at_parameters, enough)
            }
        }
    }

    /// A loop's points in the chart, each with whether it is a pole there, or None where one lies
    /// off the surface by more than half the chord. `known` are the parameters of those that lie on
    /// a side of the domain.
    pub(super) fn loop_parameters(&self, globals: &[u32], known: &[Option<[f64; 2]>], points: &[Point], limits: &Limits) -> Option<Vec<([f64; 2], bool)>> {
        let mut laid_out = Vec::with_capacity(globals.len());
        // a point this close to the axis is a pole (or an apex): its angle about the axis means nothing
        let pole_margin = (1e-3 * limits.chord).max(1e-9);
        if let Chart::Free(free) = self {
            // each point from the one before it, along the loop
            let mut previous: Option<[f64; 2]> = None;
            for (&global, &known) in globals.iter().zip(known) {
                let point = points[global as usize];
                if let Some(end) = free.pole_at(point, pole_margin) {
                    laid_out.push(([free.low[0], [free.low[1], free.high[1]][end]], true));
                    continue;
                }
                let (at, off) = match previous {
                    _ if known.is_some() => (known?, 0.0),
                    Some(guess) => free.project(point, guess).filter(|&(_, off)| off <= 0.5 * limits.chord).or_else(|| free.locate(point))?,
                    None => free.locate(point)?,
                };
                if off > 0.5 * limits.chord {
                    return trace(&format!("a point of a free-form face's loop lies {off} off it"));
                }
                let (_, along_u, along_v) = free.derivatives(at)?;
                if length(cross(along_u, along_v)) <= 1e-12 * free.lengths[0] * free.lengths[1] {
                    return trace("a free-form face's loop touches a point where its parameters degenerate");
                }
                laid_out.push((at, false));
                previous = Some(at);
            }
            return Some(laid_out);
        }
        for &global in globals {
            let point = points[global as usize];
            let at = self.parameters(point)?;
            if self.deviation(at, point, 0.5 * limits.chord) > 0.5 * limits.chord || !(at[0].is_finite() && at[1].is_finite()) {
                return None;
            }
            let pole = match self {
                Chart::Own(shape) => shape.degenerates_at(at[1], pole_margin),
                _ => false,
            };
            laid_out.push((at, pole));
        }
        Some(laid_out)
    }

    /// The shape's unit normal at the face's point at SMLib's `uv`, which is the chart's where the surface is
    /// free-form.
    pub(super) fn normal_at_surface_uv(&self, point: Point, uv: [f64; 2]) -> Vector {
        match self {
            Chart::Own(shape) => {
                let [u, v] = shape.parameters(point);
                shape.normal(u, v)
            }
            // the way from the centre, also at the point the sphere is seen from, which has no parameters
            Chart::Stereographic { frame, .. } => normalized(subtract(point, frame.origin)),
            Chart::Free(free) if free.swapped => self.normal(uv[1], uv[0]),
            Chart::Free(_) => self.normal(uv[0], uv[1]),
        }
    }

    /// How long a unit of u and of v is in space, about, where the chart fixes it (free-form).
    pub(super) fn lengths(&self) -> Option<[f64; 2]> {
        match self {
            Chart::Free(free) => Some(free.lengths),
            _ => None,
        }
    }

    /// The largest steps the mesh may take in u and in v for v between `low` and `high`: None along
    /// a straight direction; on a sphere the angle about its centre.
    pub(super) fn steps(&self, limits: &Limits, low: f64, high: f64) -> [Option<f64>; 2] {
        match self {
            Chart::Own(shape) => shape.bending(low, high).map(|radius| radius.map(|radius| angle_step(radius, limits))),
            Chart::Stereographic { radius, .. } => [Some(angle_step(*radius, limits)); 2],
            // a step as long as the chord and the angle allow on a circle that turns as the surface
            // turns most; None where it does not turn
            Chart::Free(free) => [0, 1].map(|axis| {
                let turning = free.turning[axis];
                (turning > 1e-9).then(|| angle_step(free.lengths[axis] / turning, limits) / turning)
            }),
        }
    }

    /// The lines of the seeds' grid along `axis` between `low` and `high`, the ends left out: a step
    /// apart, or on a free-form surface as close as it bends there, wider where it runs flat.
    pub(super) fn seed_lines(&self, axis: usize, step: f64, low: [f64; 2], high: [f64; 2], limits: &Limits) -> Vec<f64> {
        let (from, to) = (low[axis], high[axis]);
        let Chart::Free(free) = self else {
            let count = ((to - from) / step).ceil().max(1.0) as usize;
            let spacing = (to - from) / count as f64;
            return (1..count).map(|line| from + line as f64 * spacing).collect();
        };
        let densities = free.densities(axis, low, high, limits);
        let width = (to - from) / densities.len() as f64;
        let total: f64 = densities.iter().map(|density| density * width).sum();
        if !(total.is_finite() && total > 0.0) {
            return Vec::new();
        }
        let count = total.ceil() as usize;
        let mut lines = Vec::with_capacity(count.saturating_sub(1));
        let (mut piece, mut before) = (0, 0.0);
        for line in 1..count {
            let wanted = total * line as f64 / count as f64;
            while piece + 1 < densities.len() && before + densities[piece] * width < wanted {
                before += densities[piece] * width;
                piece += 1;
            }
            let share = if densities[piece] > 0.0 { ((wanted - before) / (densities[piece] * width)).clamp(0.0, 1.0) } else { 0.0 };
            lines.push(from + (piece as f64 + share) * width);
        }
        lines
    }

    /// A free-form surface's parameters and unit normal at a point on it, found from `guess` (the
    /// parameters of a point near it) or anew; None for other charts, within the chord of a pole, and
    /// where the point lies off the surface by more than the chord.
    /// `known` are its parameters where it lies on a side of the domain.
    pub(super) fn free_normal_at(&self, point: Point, known: Option<[f64; 2]>, guess: Option<[f64; 2]>, chord: f64) -> Option<([f64; 2], Vector)> {
        let Chart::Free(free) = self else {
            return None;
        };
        // at a pole the normal may turn with the line of u it is taken along (a pointed end)
        if free.pole_at(point, chord).is_some() {
            return None;
        }
        if let Some((at, (on, along_u, along_v))) = known.and_then(|at| Some((at, free.derivatives(at)?))) {
            if length(subtract(on, point)) <= chord {
                let normal = free.unit_normal(at, along_u, along_v);
                return (length(normal) > 0.0).then_some((at, normal));
            }
        }
        // from a neighbour's parameters, or from the nearest point of a coarse grid, before asking
        // SMLib to search the whole surface
        let guess = guess.unwrap_or_else(|| free.nearest_on_grid(point));
        let near = free.project(point, guess).filter(|(_, off)| *off <= chord);
        let (at, off) = near.or_else(|| free.locate(point))?;
        if off > chord {
            return None;
        }
        let (_, along_u, along_v) = free.derivatives(at)?;
        let normal = free.unit_normal(at, along_u, along_v);
        (length(normal) > 0.0).then_some((at, normal))
    }

    /// Whether `start` and `end`, along an edge of the face, lie further apart than its mesh steps.
    pub(super) fn too_far_apart(&self, start: Point, end: Point, steps: [Option<f64>; 2], chord: f64) -> bool {
        match self {
            Chart::Own(shape) => {
                let (from, to) = (shape.parameters(start), shape.parameters(end));
                // the angle about the axis says nothing next to it
                let near_axis = shape.degenerates_at(from[1], chord) || shape.degenerates_at(to[1], chord);
                let periodic = shape.periodic();
                let gap = |axis: usize, periodic: bool| (unwrapped(to[axis], from[axis], if periodic { 2.0 * PI } else { 0.0 }) - from[axis]).abs();
                let gaps = [if near_axis { 0.0 } else { gap(0, periodic.0) }, gap(1, periodic.1)];
                gaps.iter().zip(steps).any(|(gap, step)| step.is_some_and(|step| *gap > step * 1.000_001))
            }
            Chart::Stereographic { frame, .. } => {
                let angle = dot(normalized(subtract(start, frame.origin)), normalized(subtract(end, frame.origin))).clamp(-1.0, 1.0).acos();
                steps[0].is_some_and(|step| angle > step * 1.000_001)
            }
            Chart::Free(_) => false,
        }
    }

    /// Points in the chart a step apart on the sphere, in rings round its middle out to `reach`
    /// (in the chart), each with the room it leaves round it in the chart; None for other charts.
    pub(super) fn sphere_seeds(&self, step: f64, reach: f64) -> Option<Vec<([f64; 2], f64)>> {
        let Chart::Stereographic { .. } = self else {
            return None;
        };
        let widest = 2.0 * reach.atan();
        let mut seeds = vec![([0.0, 0.0], 0.5 * step)];
        let rings = (widest / step).ceil() as usize;
        for ring in 1..rings {
            let angle = ring as f64 * widest / rings as f64;
            let distance = (0.5 * angle).tan();
            // a step on the sphere is this long in the chart here
            let room = 0.5 * step * (1.0 + distance * distance);
            let count = ((2.0 * PI * angle.sin() / step).ceil() as usize).max(3);
            for index in 0..count {
                let (sine, cosine) = (2.0 * PI * (index as f64 + 0.5 * (ring % 2) as f64) / count as f64).sin_cos();
                seeds.push(([distance * cosine, distance * sine], room));
            }
        }
        Some(seeds)
    }
}
