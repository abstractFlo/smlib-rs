// SPDX-License-Identifier: Apache-2.0
//! The round rim where a full cylinder is cut open by a side of the body. SMLib splits it at the
//! cylinder's seam; chamfers and rounds of the whole rim and of each piece take what integration says,
//! wherever the opening lies. At a hole open to a side of a plate, rounding noise decided whether
//! SMLib made or refused them; a shaft with a flat, whose rim goes round the other way, always worked.

use std::f64::consts::PI;

use smlib::{boolean_difference, create_box, create_cylinder, thread, Brep, CrossSection, EdgeHandle, FaceHandle};

const RADIUS: f64 = 4.0;
const HEIGHT: f64 = 10.0;

/// What a chamfer or a round of this size takes off the rim: rings around the axis, as deep as the
/// cross section there and as long as the part of the circle on the body, which ends `gap` beyond
/// the axis. `outward` for a hole, whose rim is set back away from the axis.
fn taken(gap: f64, size: f64, round: bool, outward: bool) -> f64 {
    let steps = 20_000;
    let width = size / f64::from(steps);
    (0..steps)
        .map(|step| {
            let aside = (f64::from(step) + 0.5) * width;
            let rest = size - aside;
            let depth = if round { size - (size * size - rest * rest).sqrt() } else { rest };
            let radius = if outward { RADIUS + aside } else { RADIUS - aside };
            depth * radius * 2.0 * (PI - (gap / radius).clamp(-1.0, 1.0).acos()) * width
        })
        .sum()
}

/// The arcs of the rim at the top, around the axis at `centre`, each with one of its faces.
fn rim(body: &Brep, centre: [f64; 2]) -> Vec<(EdgeHandle, FaceHandle)> {
    let mut arcs = Vec::new();
    for edge in body.edges() {
        let (start, end) = edge.parameter_range().unwrap();
        let on_rim = |at: f64| {
            let [x, y, z] = edge.point_at(at).unwrap();
            (z - HEIGHT).abs() < 1e-6 && ((x - centre[0]).hypot(y - centre[1]) - RADIUS).abs() < 1e-6
        };
        if on_rim(start) && on_rim(end) && on_rim(0.5 * (start + end)) {
            arcs.push((edge.handle(), edge.faces()[0].handle()));
        }
    }
    arcs
}

/// Chamfers and rounds the whole rim and each piece of it; `make` gives the body afresh.
fn check(name: &str, make: impl Fn() -> Brep, centre: [f64; 2], gap: f64, outward: bool) {
    for (round, size) in [(false, 0.1), (false, 0.5), (true, 0.5), (false, 1.0)] {
        // on a shaft, a strip that does not reach the flat at the top would have to close on itself
        if !outward && gap.abs() >= RADIUS - size {
            continue;
        }
        let take = |keep: &dyn Fn(usize) -> bool| {
            let mut body = make();
            let before = body.volume(1e-9).unwrap();
            let arcs = rim(&body, centre);
            let pieces = arcs.len();
            let kept = arcs.into_iter().enumerate().filter(|&(index, _)| keep(index));
            let (edges, faces): (Vec<_>, Vec<_>) = kept.map(|(_, arc)| arc).unzip();
            let sizes = vec![size; edges.len()];
            let made = if round {
                body.fillet_edges(&edges, size, CrossSection::Circular, 1, 1.0)
            } else {
                body.chamfer_two_distances(&edges, &faces, &sizes, &sizes)
            };
            made.unwrap_or_else(|error| panic!("{name}, gap {gap}, size {size}, round {round}: {error:?}"));
            assert!(body.is_manifold_solid(), "{name}, gap {gap}, size {size}, round {round}");
            (before - body.volume(1e-9).unwrap(), pieces)
        };
        let expected = taken(gap, size, round, outward);
        // the strip's width is right to a thousandth of a millimetre
        let allowed = taken(gap, size + 1e-3, round, outward) - expected;
        let (whole, pieces) = take(&|_| true);
        let in_pieces: f64 = (0..pieces).map(|piece| take(&|index| index == piece).0).sum();
        for (how, volume) in [("whole", whole), ("in pieces", in_pieces)] {
            assert!((volume - expected).abs() < allowed, "{name}, gap {gap}, size {size}, round {round}, {how}: took {volume}, not {expected}");
        }
    }
}

const GAPS: [f64; 11] = [-3.9, -2.0, 0.0, 0.3, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 3.99];

#[test]
fn rim_of_a_hole_open_to_a_side() {
    thread::start();
    for gap in GAPS {
        for (name, centre) in [("front", [20.0, gap]), ("back", [20.0, 40.0 - gap]), ("left", [gap, 20.0]), ("right", [40.0 - gap, 20.0])] {
            let make = || {
                let plate = create_box([0.0; 3], 40.0, 40.0, HEIGHT).unwrap();
                boolean_difference(plate, create_cylinder([centre[0], centre[1], -1.0], RADIUS, HEIGHT + 2.0).unwrap()).unwrap()
            };
            check(name, make, centre, gap, true);
        }
    }
}

#[test]
fn rim_of_a_shaft_with_a_flat() {
    thread::start();
    for gap in GAPS {
        for (name, corner) in [("front", [-9.0, -gap - 18.0]), ("back", [-9.0, gap]), ("left", [-gap - 18.0, -9.0]), ("right", [gap, -9.0])] {
            let make = || {
                let shaft = create_cylinder([0.0; 3], RADIUS, HEIGHT).unwrap();
                boolean_difference(shaft, create_box([corner[0], corner[1], -1.0], 18.0, 18.0, HEIGHT + 2.0).unwrap()).unwrap()
            };
            check(name, make, [0.0; 2], gap, false);
        }
    }
}
