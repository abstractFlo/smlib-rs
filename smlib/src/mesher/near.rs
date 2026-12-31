// SPDX-License-Identifier: Apache-2.0
//! A mesh that is fine only near some places: the chord of a stretch of an edge or of a triangle follows from the
//! gap between its box and the nearest of them. A face and an edge have the finest of their pieces for their
//! limits (what their points are held to the surface with), and the places that can matter to them.

use super::Limits;
use crate::{Bounds, Point};

/// Where a mesh of [`Brep::tessellate_near`](crate::Brep::tessellate_near) has to be close to its body. A stretch
/// of an edge or a triangle whose box lies `gap` from the nearest of `places` keeps to the chord
/// `share * (gap - margin)`, no less than the quality's and no more than `widest`: the quality's chord within
/// `margin` of a place, wider the further away, `widest` everywhere without any place.
#[derive(Debug, Clone)]
pub struct Nearness {
    pub places: Vec<Bounds>,
    pub share: f64,
    pub margin: f64,
    pub widest: f64,
}

/// How the chord changes over one face or edge.
pub(super) struct Grade {
    /// those that can bring a piece of it below the widest chord
    places: Vec<Bounds>,
    share: f64,
    margin: f64,
    widest: f64,
}

/// The gap between two boxes, squared; 0 where they overlap.
fn squared_gap((low, high): &Bounds, (from, to): &Bounds) -> f64 {
    (0..3).map(|axis| (low[axis] - to[axis]).max(from[axis] - high[axis]).max(0.0).powi(2)).sum()
}

impl Grade {
    /// For a face or an edge that lies within `bounds`.
    pub(super) fn new(nearness: &Nearness, bounds: &Bounds) -> Grade {
        let &Nearness { share, margin, widest, .. } = nearness;
        // a piece within the bounds lies no nearer to a place than they do
        let matters = |place: &&Bounds| share * (squared_gap(place, bounds).sqrt() - margin) < widest;
        Grade { places: nearness.places.iter().filter(matters).copied().collect(), share, margin, widest }
    }

    /// Whether the chord is the widest one everywhere on it.
    pub(super) fn is_even(&self) -> bool {
        self.places.is_empty()
    }

    /// The limits where no place is near; `limits` are the finest there are.
    pub(super) fn widest(&self, limits: &Limits) -> Limits {
        limits.with_chord(self.widest.max(limits.chord))
    }

    fn at(&self, limits: &Limits, piece: &[Point]) -> Limits {
        let mut bounds = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for point in piece {
            for (axis, &coordinate) in point.iter().enumerate() {
                bounds.0[axis] = bounds.0[axis].min(coordinate);
                bounds.1[axis] = bounds.1[axis].max(coordinate);
            }
        }
        let gap = self.places.iter().map(|place| squared_gap(place, &bounds)).fold(f64::INFINITY, f64::min).sqrt();
        // what is no number (no place, and a share of 0) counts as near
        let chord = (self.share * (gap - self.margin)).max(limits.chord).min(self.widest.max(limits.chord));
        limits.with_chord(chord)
    }
}

/// The limits for a stretch or a triangle with these points, of a face or edge with these limits.
pub(super) fn limits_at(grade: Option<&Grade>, limits: &Limits, piece: &[Point]) -> Limits {
    grade.map_or(*limits, |grade| grade.at(limits, piece))
}
