// SPDX-License-Identifier: Apache-2.0
//! The exact shapes behind SMLib's analytic surfaces (plane, cone or cylinder, sphere, torus), each
//! with a parametrization of its own: closed-form points, derivatives and normals, independent of
//! the NURBS form SMLib keeps of the same surface.

use crate::{Point, Vector};

/// A placement: an origin and three axes of unit length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: Point,
    pub x: Vector,
    pub y: Vector,
    pub z: Vector,
}

/// An analytic surface. The angle `u` turns about the frame's z axis from its x axis toward its y axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Analytic {
    /// u and v along the frame's x and y axes
    Plane(Frame),
    /// v the height along z; the radius at height v is `radius + slope * v` (a cylinder: slope 0)
    Cone { frame: Frame, radius: f64, slope: f64 },
    /// v the latitude, from -π/2 at the bottom pole to π/2 at the top
    Sphere { frame: Frame, radius: f64 },
    /// v the angle around the tube, 0 on its outside, π/2 on its top (toward +z)
    Torus { frame: Frame, major: f64, minor: f64 },
}

pub(crate) fn dot(first: Vector, second: Vector) -> f64 {
    first[0] * second[0] + first[1] * second[1] + first[2] * second[2]
}

pub(crate) fn cross(first: Vector, second: Vector) -> Vector {
    [first[1] * second[2] - first[2] * second[1], first[2] * second[0] - first[0] * second[2], first[0] * second[1] - first[1] * second[0]]
}

pub(crate) fn subtract(first: Point, second: Point) -> Vector {
    [first[0] - second[0], first[1] - second[1], first[2] - second[2]]
}

pub(crate) fn length(vector: Vector) -> f64 {
    dot(vector, vector).sqrt()
}

pub(crate) fn normalized(vector: Vector) -> Vector {
    let size = length(vector);
    if size > 0.0 {
        [vector[0] / size, vector[1] / size, vector[2] / size]
    } else {
        [0.0; 3]
    }
}

/// origin + Σ weight · axis
pub(crate) fn combine(origin: Point, terms: &[(f64, Vector)]) -> Point {
    let mut point = origin;
    for &(weight, axis) in terms {
        for coordinate in 0..3 {
            point[coordinate] += weight * axis[coordinate];
        }
    }
    point
}

impl Frame {
    /// The frame with its axes brought to unit length.
    pub fn normalized(self) -> Frame {
        Frame { origin: self.origin, x: normalized(self.x), y: normalized(self.y), z: normalized(self.z) }
    }

    /// (along x, along y, along z) of a point
    fn local(&self, point: Point) -> [f64; 3] {
        let offset = subtract(point, self.origin);
        [dot(offset, self.x), dot(offset, self.y), dot(offset, self.z)]
    }

    /// The unit vector in the xy plane at angle u, and its derivative.
    fn radial(&self, u: f64) -> (Vector, Vector) {
        let (sine, cosine) = u.sin_cos();
        (combine([0.0; 3], &[(cosine, self.x), (sine, self.y)]), combine([0.0; 3], &[(-sine, self.x), (cosine, self.y)]))
    }
}

impl Analytic {
    pub fn frame(&self) -> &Frame {
        match self {
            Analytic::Plane(frame) => frame,
            Analytic::Cone { frame, .. } | Analytic::Sphere { frame, .. } | Analytic::Torus { frame, .. } => frame,
        }
    }

    /// Whether u, v run round in 2π.
    pub fn periodic(&self) -> (bool, bool) {
        match self {
            Analytic::Plane(_) => (false, false),
            Analytic::Cone { .. } | Analytic::Sphere { .. } => (true, false),
            Analytic::Torus { .. } => (true, true),
        }
    }

    /// (point, d/du, d/dv)
    pub fn derivatives(&self, u: f64, v: f64) -> (Point, Vector, Vector) {
        match *self {
            Analytic::Plane(frame) => (combine(frame.origin, &[(u, frame.x), (v, frame.y)]), frame.x, frame.y),
            Analytic::Cone { frame, radius, slope } => {
                let (radial, turned) = frame.radial(u);
                let at = radius + slope * v;
                (combine(frame.origin, &[(at, radial), (v, frame.z)]), combine([0.0; 3], &[(at, turned)]), combine([0.0; 3], &[(slope, radial), (1.0, frame.z)]))
            }
            Analytic::Sphere { frame, radius } => {
                let (radial, turned) = frame.radial(u);
                let (sine, cosine) = v.sin_cos();
                (
                    combine(frame.origin, &[(radius * cosine, radial), (radius * sine, frame.z)]),
                    combine([0.0; 3], &[(radius * cosine, turned)]),
                    combine([0.0; 3], &[(-radius * sine, radial), (radius * cosine, frame.z)]),
                )
            }
            Analytic::Torus { frame, major, minor } => {
                let (radial, turned) = frame.radial(u);
                let (sine, cosine) = v.sin_cos();
                let around = major + minor * cosine;
                (combine(frame.origin, &[(around, radial), (minor * sine, frame.z)]), combine([0.0; 3], &[(around, turned)]), combine([0.0; 3], &[(-minor * sine, radial), (minor * cosine, frame.z)]))
            }
        }
    }

    pub fn point(&self, u: f64, v: f64) -> Point {
        self.derivatives(u, v).0
    }

    /// The unit normal d/du × d/dv; at a sphere's pole and a cone's apex the limit it reaches there.
    pub fn normal(&self, u: f64, v: f64) -> Vector {
        match *self {
            Analytic::Sphere { frame, .. } => {
                // radius² cos v (cos v radial + sin v z), as the frame turns
                let (radial, _) = frame.radial(u);
                let (sine, cosine) = v.sin_cos();
                let handed = dot(cross(frame.x, frame.y), frame.z).signum();
                normalized(combine([0.0; 3], &[(handed * cosine, radial), (handed * sine, frame.z)]))
            }
            Analytic::Cone { frame, radius, slope } => {
                // the radius at v times (radial - slope z), as the frame turns
                let (radial, _) = frame.radial(u);
                let handed = dot(cross(frame.x, frame.y), frame.z).signum();
                let sense = if radius + slope * v < 0.0 { -handed } else { handed };
                normalized(combine([0.0; 3], &[(sense, radial), (-sense * slope, frame.z)]))
            }
            _ => {
                let (_, along_u, along_v) = self.derivatives(u, v);
                normalized(cross(along_u, along_v))
            }
        }
    }

    /// The parameters of the surface's point closest to `point`, angles in (-π, π].
    pub fn parameters(&self, point: Point) -> [f64; 2] {
        let frame = self.frame();
        let [along_x, along_y, along_z] = frame.local(point);
        let angle = along_y.atan2(along_x);
        let off_axis = (along_x * along_x + along_y * along_y).sqrt();
        match *self {
            Analytic::Plane(_) => [along_x, along_y],
            Analytic::Cone { .. } => [angle, along_z],
            Analytic::Sphere { .. } => [angle, along_z.atan2(off_axis)],
            Analytic::Torus { major, .. } => [angle, along_z.atan2(off_axis - major)],
        }
    }

    /// How far `point` lies from the surface.
    pub fn distance(&self, point: Point) -> f64 {
        let frame = self.frame();
        let [along_x, along_y, along_z] = frame.local(point);
        let off_axis = (along_x * along_x + along_y * along_y).sqrt();
        match *self {
            Analytic::Plane(_) => along_z.abs(),
            Analytic::Cone { radius, slope, .. } => (off_axis - (radius + slope * along_z)).abs() / (1.0 + slope * slope).sqrt(),
            Analytic::Sphere { radius, .. } => ((off_axis * off_axis + along_z * along_z).sqrt() - radius).abs(),
            Analytic::Torus { major, minor, .. } => (((off_axis - major) * (off_axis - major) + along_z * along_z).sqrt() - minor).abs(),
        }
    }

    /// The radius of the circles the lines of constant v (first) and constant u (second) run on, at
    /// most, for v between `low` and `high`; None where those lines are straight.
    pub(crate) fn bending(&self, low: f64, high: f64) -> [Option<f64>; 2] {
        match *self {
            Analytic::Plane(_) => [None, None],
            Analytic::Cone { radius, slope, .. } => [Some((radius + slope * low).abs().max((radius + slope * high).abs())), None],
            Analytic::Sphere { radius, .. } => [Some(radius), Some(radius)],
            Analytic::Torus { major, minor, .. } => [Some(major + minor), Some(minor)],
        }
    }

    /// Whether the parametrization degenerates near v (a sphere's pole, a cone's apex): the radius about
    /// the axis there is no larger than `margin`.
    pub(crate) fn degenerates_at(&self, v: f64, margin: f64) -> bool {
        match *self {
            Analytic::Plane(_) => false,
            Analytic::Cone { radius, slope, .. } => (radius + slope * v).abs() <= margin,
            Analytic::Sphere { radius, .. } => radius * v.cos().abs() <= margin,
            Analytic::Torus { major, minor, .. } => major + minor * v.cos() <= margin,
        }
    }
}

/// The plane or cylinder that a surface swept along `direction` is, told from points on it; None
/// when its profile is neither on a line nor on a circle.
pub(crate) fn extruded(direction: Vector, samples: &[Point]) -> Option<Analytic> {
    let z = normalized(direction);
    if length(z) == 0.0 || samples.is_empty() {
        return None;
    }
    let helper = if z[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = normalized(cross(helper, z));
    let y = cross(z, x);
    let profile: Vec<[f64; 2]> = samples.iter().map(|&point| [dot(point, x), dot(point, y)]).collect();
    let reach = profile.iter().map(|at| at[0].abs().max(at[1].abs())).fold(0.0, f64::max);
    let tolerance = 1e-7 * (1.0 + reach);
    let (start, direction_2d, span) = farthest_pair(&profile)?;
    if span <= tolerance {
        return None;
    }
    let off_line = profile.iter().map(|at| ((at[0] - start[0]) * direction_2d[1] - (at[1] - start[1]) * direction_2d[0]).abs()).fold(0.0, f64::max);
    if off_line <= tolerance {
        let along = combine([0.0; 3], &[(direction_2d[0], x), (direction_2d[1], y)]);
        return Some(Analytic::Plane(Frame { origin: samples[0], x: along, y: z, z: cross(along, z) }));
    }
    let (centre, radius) = circle_through(&profile)?;
    if profile.iter().any(|at| ((at[0] - centre[0]).hypot(at[1] - centre[1]) - radius).abs() > tolerance) {
        return None;
    }
    Some(Analytic::Cone { frame: Frame { origin: combine([0.0; 3], &[(centre[0], x), (centre[1], y)]), x, y, z }, radius, slope: 0.0 })
}

/// The two points furthest apart: (the first, the unit direction to the second, their distance).
fn farthest_pair(profile: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2], f64)> {
    let mut farthest = (0.0, 0, 0);
    for first in 0..profile.len() {
        for second in first + 1..profile.len() {
            let apart = (profile[second][0] - profile[first][0]).hypot(profile[second][1] - profile[first][1]);
            if apart > farthest.0 {
                farthest = (apart, first, second);
            }
        }
    }
    let (span, first, second) = farthest;
    if span == 0.0 {
        return None;
    }
    let (start, end) = (profile[first], profile[second]);
    Some((start, [(end[0] - start[0]) / span, (end[1] - start[1]) / span], span))
}

/// The cone, sphere or torus that a surface of revolution about the frame's z axis is, told from
/// points on it; None when its profile is neither on a line nor on a circle.
pub(crate) fn revolved(frame: Frame, samples: &[Point]) -> Option<Analytic> {
    let profile: Vec<[f64; 2]> = samples
        .iter()
        .map(|&point| {
            let [along_x, along_y, along_z] = frame.local(point);
            [along_x.hypot(along_y), along_z]
        })
        .collect();
    let reach = profile.iter().map(|at| at[0].abs().max(at[1].abs())).fold(0.0, f64::max);
    let tolerance = 1e-7 * (1.0 + reach);
    let (start, direction, span) = farthest_pair(&profile)?;
    if span <= tolerance {
        return None;
    }
    let off_line = profile.iter().map(|at| ((at[0] - start[0]) * direction[1] - (at[1] - start[1]) * direction[0]).abs()).fold(0.0, f64::max);
    if off_line <= tolerance {
        if direction[1].abs() < 1e-9 {
            // a flat ring
            return Some(Analytic::Plane(Frame { origin: combine(frame.origin, &[(start[1], frame.z)]), ..frame }));
        }
        let slope = direction[0] / direction[1];
        return Some(Analytic::Cone { frame, radius: start[0] - slope * start[1], slope });
    }
    let (centre, radius) = circle_through(&profile)?;
    if profile.iter().any(|at| ((at[0] - centre[0]).hypot(at[1] - centre[1]) - radius).abs() > tolerance) {
        return None;
    }
    let origin = combine(frame.origin, &[(centre[1], frame.z)]);
    let frame = Frame { origin, ..frame };
    if centre[0].abs() <= tolerance {
        Some(Analytic::Sphere { frame, radius })
    } else if centre[0] > 0.0 {
        Some(Analytic::Torus { frame, major: centre[0], minor: radius })
    } else {
        None
    }
}

/// The circle closest to the points (least squares on x² + y² + d·x + e·y + f): (centre, radius).
fn circle_through(points: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let count = points.len() as f64;
    let mean = [points.iter().map(|at| at[0]).sum::<f64>() / count, points.iter().map(|at| at[1]).sum::<f64>() / count];
    let mut matrix = [[0.0; 3]; 3];
    let mut right = [0.0; 3];
    for at in points {
        let (x, y) = (at[0] - mean[0], at[1] - mean[1]);
        let row = [x, y, 1.0];
        let square = x * x + y * y;
        for first in 0..3 {
            for second in 0..3 {
                matrix[first][second] += row[first] * row[second];
            }
            right[first] -= row[first] * square;
        }
    }
    let determinant = |columns: [[f64; 3]; 3]| {
        columns[0][0] * (columns[1][1] * columns[2][2] - columns[1][2] * columns[2][1]) - columns[0][1] * (columns[1][0] * columns[2][2] - columns[1][2] * columns[2][0])
            + columns[0][2] * (columns[1][0] * columns[2][1] - columns[1][1] * columns[2][0])
    };
    let whole = determinant(matrix);
    if whole.abs() < 1e-300 {
        return None;
    }
    let solved = [0, 1, 2].map(|column| {
        let mut replaced = matrix;
        for row in 0..3 {
            replaced[row][column] = right[row];
        }
        determinant(replaced) / whole
    });
    let centre = [-0.5 * solved[0], -0.5 * solved[1]];
    let squared = centre[0] * centre[0] + centre[1] * centre[1] - solved[2];
    (squared > 0.0).then(|| ([centre[0] + mean[0], centre[1] + mean[1]], squared.sqrt()))
}
