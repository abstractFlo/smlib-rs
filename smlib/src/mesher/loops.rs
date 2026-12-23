// SPDX-License-Identifier: Apache-2.0
//! A face's loops laid out in its parameters: unwrapped where the surface goes round, a pole a line
//! of its own, a band round the axis cut open between its two loops, holes moved by whole turns to
//! lie inside the outer loop.

use super::chart::Chart;
use super::edges::EdgeSamples;
use super::{trace, FaceNeeds, Limits};
use crate::{Edge, Face, Point};
use std::collections::HashMap;

/// A loop laid out in parameters: its points (a pole once per step of its line) with their indices
/// into the mesh's points, how many turns it makes in u and in v, and how long a turn is in each
/// (0 where the surface does not go round).
pub(super) struct Layout {
    pub(super) parameters: Vec<[f64; 2]>,
    pub(super) globals: Vec<u32>,
    pub(super) turns: [i64; 2],
    pub(super) periods: [f64; 2],
}

/// `value` moved by whole periods to lie closest to `near`; as it is where `period` is 0.
pub(super) fn unwrapped(value: f64, near: f64, period: f64) -> f64 {
    if period > 0.0 {
        value + period * ((near - value) / period).round()
    } else {
        value
    }
}

/// Where a band round the axis is cut open: from a point of its first loop to one of its second,
/// the same line again a turn on, its ends those loops' first points.
pub(super) struct Cut {
    pub(super) start: [f64; 2],
    pub(super) end: [f64; 2],
    pub(super) turn: f64,
    pub(super) start_global: u32,
    pub(super) end_global: u32,
}

/// A face's loops in its parameters and the box they span there.
pub(super) struct Boundary {
    pub(super) layouts: Vec<Layout>,
    pub(super) cut: Option<Cut>,
    pub(super) low: [f64; 2],
    pub(super) high: [f64; 2],
}

/// The face's loops laid out, or None where they do not bound it as this mesher expects.
pub(super) fn boundary(needs: &FaceNeeds, loops: &[Vec<LoopPoint>], limits: &Limits, points: &[Point]) -> Option<Boundary> {
    let chart = &needs.chart;
    let pole_step = needs.steps[0].unwrap_or(limits.surface_angle);
    let mut layouts = Vec::new();
    // how many layouts the outer loop, which comes first, gave
    let mut outer_layouts = None;
    for loop_points in loops {
        let (globals, known): (Vec<u32>, Vec<Option<[f64; 2]>>) = loop_points.iter().copied().unzip();
        layouts.extend(lay_out(chart, globals, &known, points, limits, pole_step)?);
        outer_layouts.get_or_insert(layouts.len());
    }
    if layouts.is_empty() || layouts.iter().any(|layout| layout.turns[1] != 0 || layout.turns[0].abs() > 1) {
        return None;
    }
    let winding: Vec<usize> = (0..layouts.len()).filter(|&index| layouts[index].turns[0] != 0).collect();
    let (reference, cut) = match winding.as_slice() {
        [] => (0, None),
        &[first, second] => {
            let holes: Vec<&Layout> = layouts.iter().filter(|layout| layout.turns[0] == 0).collect();
            let (first_layout, second_layout, cut) = open_band(&layouts[first], &layouts[second], &holes);
            layouts[first] = first_layout;
            layouts[second] = second_layout;
            (first, Some(cut))
        }
        _ => return None,
    };
    let reference_mean = layouts[reference].mean();
    let periods = chart.periods();
    for (index, layout) in layouts.iter_mut().enumerate() {
        if index != reference && layout.turns[0] == 0 {
            let mean = layout.mean();
            let toward = |axis: usize| unwrapped(mean[axis], reference_mean[axis], periods[axis]) - mean[axis];
            layout.shift([toward(0), toward(1)]);
        }
    }
    // a hole outside its face's outer loop (left there by an edit its neighbours could not follow)
    // would be meshed as a piece of the face: such a face is SMLib's to mesh, whose mesh shows it
    if cut.is_none() && outer_layouts == Some(1) && layouts[1..].iter().any(|hole| lies_outside(hole, &layouts[0])) {
        return trace("a hole of a face lies outside its outer loop");
    }
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for layout in &layouts {
        for (at, _) in layout.polyline() {
            for axis in 0..2 {
                low[axis] = low[axis].min(at[axis]);
                high[axis] = high[axis].max(at[axis]);
            }
        }
    }
    Some(Boundary { layouts, cut, low, high })
}

/// Whether a loop lies outside `outer` in the parameters: its first point clear of the outer loop's
/// sides, by the number of times a ray from it crosses them.
fn lies_outside(hole: &Layout, outer: &Layout) -> bool {
    let sides: Vec<([f64; 2], [f64; 2])> = outer.parameters.iter().zip(outer.parameters.iter().cycle().skip(1)).map(|(&from, &to)| (from, to)).collect();
    let span = outer.parameters.iter().fold(0.0f64, |largest, at| largest.max(at[0].abs()).max(at[1].abs()));
    let near = 1e-9 * (1.0 + span);
    let on_a_side = |point: [f64; 2]| {
        sides.iter().any(|&(from, to)| {
            let along = [to[0] - from[0], to[1] - from[1]];
            let offset = [point[0] - from[0], point[1] - from[1]];
            let squared = along[0] * along[0] + along[1] * along[1];
            let share = if squared > 0.0 { ((offset[0] * along[0] + offset[1] * along[1]) / squared).clamp(0.0, 1.0) } else { 0.0 };
            (offset[0] - share * along[0]).hypot(offset[1] - share * along[1]) <= near
        })
    };
    // a point of the hole off the outer loop's sides (a hole may touch the outer loop at a corner)
    let Some(&point) = hole.parameters.iter().find(|&&point| !on_a_side(point)) else {
        return false;
    };
    let crossings = sides.iter().filter(|&&(from, to)| (from[1] > point[1]) != (to[1] > point[1]) && point[0] < from[0] + (point[1] - from[1]) / (to[1] - from[1]) * (to[0] - from[0])).count();
    crossings % 2 == 0
}

/// A band's two loops started where they come closest round the axis, away from the holes in the
/// band where it can, the second moved to lie across from the first, and the cut between them.
fn open_band(first: &Layout, second: &Layout, holes: &[&Layout]) -> (Layout, Layout, Cut) {
    let period = first.periods[0];
    let spans: Vec<(f64, f64)> = holes.iter().map(|hole| hole.parameters.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| (low.min(at[0]), high.max(at[0])))).collect();
    let in_a_hole = |u: f64| spans.iter().any(|&(low, high)| (low..=high).contains(&unwrapped(u, 0.5 * (low + high), period)));
    let mut best = (f64::INFINITY, 0, 0);
    for avoid_holes in [true, false] {
        for (first_index, first_at) in first.parameters.iter().enumerate() {
            if avoid_holes && in_a_hole(first_at[0]) {
                continue;
            }
            for (second_index, second_at) in second.parameters.iter().enumerate() {
                let apart = (unwrapped(second_at[0], first_at[0], period) - first_at[0]).abs();
                if apart < best.0 {
                    best = (apart, first_index, second_index);
                }
            }
        }
        if best.0.is_finite() {
            break;
        }
    }
    let first = first.rotated(best.1);
    let mut second = second.rotated(best.2);
    let start = first.parameters[0];
    let turn = period * first.turns[0] as f64;
    // the second loop across from the first; where it runs the other way round, a turn on, so
    // that its two ends fall where the first's do
    let mut by = unwrapped(second.parameters[0][0], start[0], period) - second.parameters[0][0];
    if second.turns[0] != first.turns[0] {
        by += turn;
    }
    second.shift([by, 0.0]);
    let end = [unwrapped(second.parameters[0][0], start[0], period), second.parameters[0][1]];
    let cut = Cut { start, end, turn, start_global: first.globals[0], end_global: second.globals[0] };
    (first, second, cut)
}

/// A point of a loop: its index, and its parameters where its edge tells them.
pub(super) type LoopPoint = (u32, Option<[f64; 2]>);

/// The points of the face's loops, the outer one first.
pub(super) fn points_around(face: &Face, samples: &HashMap<Edge, EdgeSamples>) -> Option<Vec<Vec<LoopPoint>>> {
    face.boundary_loops().ok()?.iter().map(|loop_edges| loop_points(face, loop_edges, samples)).collect()
}

/// The points of a loop, each once, in order round it.
fn loop_points(face: &Face, loop_edges: &[(Edge, bool)], samples: &HashMap<Edge, EdgeSamples>) -> Option<Vec<LoopPoint>> {
    let mut pieces: Vec<Vec<LoopPoint>> = Vec::with_capacity(loop_edges.len());
    for (edge, forward) in loop_edges {
        let sampled = samples.get(edge)?;
        let known = sampled.parameters.iter().find(|(of, _)| of == face).map(|(_, known)| known);
        let mut piece: Vec<LoopPoint> = sampled.indices.iter().enumerate().map(|(index, &global)| (global, known.map(|known| known[index]))).collect();
        if !forward {
            piece.reverse();
        }
        pieces.push(piece);
    }
    let count = pieces.len();
    if count == 0 {
        return None;
    }
    if count > 1 {
        // each piece runs on from where the one before it ends
        let (head, tail) = (pieces[0][0].0, pieces[0].last()?.0);
        let (next_head, next_tail) = (pieces[1][0].0, pieces[1].last()?.0);
        if tail != next_head && tail != next_tail && (head == next_head || head == next_tail) {
            pieces[0].reverse();
        }
        for index in 1..count {
            let end = pieces[index - 1].last()?.0;
            if pieces[index][0].0 != end {
                pieces[index].reverse();
                if pieces[index][0].0 != end {
                    return None;
                }
            }
        }
    }
    if pieces[count - 1].last()?.0 != pieces[0][0].0 {
        return None;
    }
    Some(pieces.iter().flat_map(|piece| piece[..piece.len() - 1].iter().copied()).collect())
}

/// A loop walked through the parameters: its points, their indices, its turns, and how often it
/// turned back at a pole.
struct Walk {
    parameters: Vec<[f64; 2]>,
    globals: Vec<u32>,
    turns: [i64; 2],
    periods: [f64; 2],
    turnbacks: usize,
}

/// The loop's points laid out from its first point away from a pole, unwrapped along it; a pole a
/// line from the meridian it is reached on to the one it is left on, in steps of `pole_step`; the
/// `turns_at[i]`th turn round the axis taken where it turns back at a pole the `i`th time.
fn walk_loop(raw: &[([f64; 2], bool)], globals: &[u32], periods: [f64; 2], pole_step: f64, turns_at: &[i64]) -> Option<Walk> {
    let count = globals.len();
    let start = raw.iter().position(|&(_, pole)| !pole)?;
    let mut walk = Walk { parameters: Vec::with_capacity(count + 2), globals: Vec::with_capacity(count + 2), turns: [0, 0], periods, turnbacks: 0 };
    let mut previous_global = None;
    for step in 0..count {
        let index = (start + step) % count;
        let (mut at, pole) = raw[index];
        let previous = walk.parameters.last().copied();
        if pole {
            let previous = previous?;
            walk.parameters.push([previous[0], at[1]]);
            walk.globals.push(globals[index]);
            let (ahead, next) = (1..count).map(|ahead| (ahead, raw[(index + ahead) % count])).find(|&(_, (_, pole))| !pole)?;
            let mut leave = unwrapped(next.0[0], previous[0], periods[0]);
            if periods[0] > 0.0 && previous_global == Some(globals[(index + ahead) % count]) {
                leave += periods[0] * turns_at.get(walk.turnbacks).copied().unwrap_or(0) as f64;
                walk.turnbacks += 1;
            }
            if (leave - previous[0]).abs() > 1e-12 {
                // the pole's line in steps, so the triangles round the pole each take a step of it
                let pieces = ((leave - previous[0]).abs() / pole_step).ceil().max(1.0) as usize;
                for piece in 1..=pieces {
                    walk.parameters.push([previous[0] + (leave - previous[0]) * piece as f64 / pieces as f64, at[1]]);
                    walk.globals.push(globals[index]);
                }
            }
            continue;
        }
        if let Some(previous) = previous {
            for axis in 0..2 {
                at[axis] = unwrapped(at[axis], previous[axis], periods[axis]);
            }
        }
        walk.parameters.push(at);
        walk.globals.push(globals[index]);
        previous_global = Some(globals[index]);
    }
    let (first, last) = (walk.parameters[0], *walk.parameters.last()?);
    walk.turns = [0, 1].map(|axis| if periods[axis] > 0.0 { ((unwrapped(first[axis], last[axis], periods[axis]) - first[axis]) / periods[axis]).round() as i64 } else { 0 });
    Some(walk)
}

/// The loop's points in parameters, split where it runs out and back along a slit, or None where
/// it lies off the surface or encloses nothing.
fn lay_out(chart: &Chart, globals: Vec<u32>, known: &[Option<[f64; 2]>], points: &[Point], limits: &Limits, pole_step: f64) -> Option<Vec<Layout>> {
    let periods = chart.periods();
    let raw = chart.loop_parameters(&globals, known, points, limits)?;
    let mut walk = walk_loop(&raw, &globals, periods, pole_step, &[])?;
    if walk.turnbacks > 0 {
        // where the loop turns back at a pole along the edge it came (a cone's seam to its apex),
        // it goes once round the axis there, one way or the other: as many each way as close it
        let wanted = -walk.turns[0];
        if (walk.turnbacks as i64) < wanted.abs() || (walk.turnbacks as i64 + wanted) % 2 != 0 {
            return None;
        }
        let mut turns_at: Vec<i64> = std::iter::repeat_n(wanted.signum(), wanted.unsigned_abs() as usize).collect();
        while turns_at.len() < walk.turnbacks {
            turns_at.extend([1, -1]);
        }
        walk = walk_loop(&raw, &globals, periods, pole_step, &turns_at)?;
    }
    straighten(&mut walk.parameters);
    let layouts = split_at_slits(walk);
    for layout in &layouts {
        if layout.turns == [0, 0] {
            // a loop that encloses nothing (a whole sphere's seam from pole to pole and back)
            let count = layout.parameters.len();
            let twice_area: f64 = (0..count)
                .map(|index| {
                    let (from, to) = (layout.parameters[index], layout.parameters[(index + 1) % count]);
                    from[0] * to[1] - to[0] * from[1]
                })
                .sum();
            if twice_area.abs() < 1e-12 {
                return None;
            }
        }
    }
    (!layouts.is_empty()).then_some(layouts)
}

/// Runs of three or more points in a row whose u (or v) agrees but for rounding given exactly the
/// first one's: an edge along a line of constant u or v then runs straight along it, and leaves no
/// sliver of a triangle between its points, which would stand across the surface.
fn straighten(parameters: &mut [[f64; 2]]) {
    for axis in 0..2 {
        let mut start = 0;
        while start < parameters.len() {
            let value = parameters[start][axis];
            let near = 1e-9 * (1.0 + value.abs());
            let mut end = start + 1;
            while end < parameters.len() && (parameters[end][axis] - value).abs() <= near {
                end += 1;
            }
            if end - start >= 3 {
                for at in &mut parameters[start..end] {
                    at[axis] = value;
                }
            }
            start = end;
        }
    }
}

/// The loop split where it runs along the same points out and back (a seam of SMLib's inside the
/// face, once the face is laid out otherwise): that stretch bounds nothing, and would confuse in
/// and out. Pieces left with fewer than three points (a seam that ends inside the face) go.
fn split_at_slits(walk: Walk) -> Vec<Layout> {
    let periods = walk.periods;
    let turn = [0, 1].map(|axis| periods[axis] * walk.turns[axis] as f64);
    let mut pending = vec![Layout { parameters: walk.parameters, globals: walk.globals, turns: walk.turns, periods }];
    let mut done = Vec::new();
    while let Some(layout) = pending.pop() {
        // a slit runs over points the loop passes twice; a pole's line repeats its point in a row
        let mut passed: Vec<u32> = layout.globals.iter().enumerate().filter(|&(index, global)| index == 0 || layout.globals[index - 1] != *global).map(|(_, &global)| global).collect();
        passed.sort_unstable();
        if passed.windows(2).all(|pair| pair[0] != pair[1]) {
            done.push(layout);
            continue;
        }
        let line = layout.polyline();
        let count = layout.globals.len();
        let same = |first: ([f64; 2], u32), second: ([f64; 2], u32)| first.1 == second.1 && (first.0[0] - second.0[0]).abs() < 1e-9 && (first.0[1] - second.0[1]).abs() < 1e-9;
        let mut segments: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        let mut slit = None;
        for index in 0..count {
            let (from, to) = (line[index], line[index + 1]);
            if from.1 == to.1 {
                continue;
            }
            if let Some(&earlier) = segments.get(&(to.1, from.1)).and_then(|earlier| earlier.iter().find(|&&earlier| same(line[earlier], to) && same(line[earlier + 1], from))) {
                slit = Some((earlier, index));
                break;
            }
            segments.entry((from.1, to.1)).or_default().push(index);
        }
        let Some((first, second)) = slit else {
            done.push(layout);
            continue;
        };
        let turns = layout.turns;
        let piece = |range: std::ops::Range<usize>, shifted_after: usize, turns: [i64; 2]| {
            let mut parameters = Vec::with_capacity(range.len());
            let mut globals = Vec::with_capacity(range.len());
            for index in range {
                let (at, global) = line[index % count];
                let shift = if index >= shifted_after { turn } else { [0.0; 2] };
                parameters.push([at[0] + shift[0], at[1] + shift[1]]);
                globals.push(global);
            }
            Layout { parameters, globals, turns, periods }
        };
        // between the two runs along the slit, and round the rest of the loop from the second run's
        // end to the first run's start, across the loop's start
        pending.extend([piece(first + 1..second, usize::MAX, [0, 0]), piece(second + 1..count + first, count, turns)].into_iter().filter(|piece| piece.globals.len() >= 3));
    }
    done
}

impl Layout {
    /// The loop started at its `start`th point, unwrapped again from there.
    fn rotated(&self, start: usize) -> Layout {
        let count = self.globals.len();
        let turn = [0, 1].map(|axis| self.periods[axis] * self.turns[axis] as f64);
        let mut parameters = Vec::with_capacity(count);
        let mut globals = Vec::with_capacity(count);
        for step in 0..count {
            let index = (start + step) % count;
            let at = self.parameters[index];
            parameters.push(if index < start { [at[0] + turn[0], at[1] + turn[1]] } else { at });
            globals.push(self.globals[index]);
        }
        Layout { parameters, globals, turns: self.turns, periods: self.periods }
    }

    fn shift(&mut self, by: [f64; 2]) {
        for at in &mut self.parameters {
            at[0] += by[0];
            at[1] += by[1];
        }
    }

    fn mean(&self) -> [f64; 2] {
        let count = self.parameters.len() as f64;
        [0, 1].map(|axis| self.parameters.iter().map(|at| at[axis]).sum::<f64>() / count)
    }

    /// The closed polyline: the points and the first again, a turn on where the loop winds.
    pub(super) fn polyline(&self) -> Vec<([f64; 2], u32)> {
        let mut line: Vec<([f64; 2], u32)> = self.parameters.iter().copied().zip(self.globals.iter().copied()).collect();
        let first = self.parameters[0];
        line.push(([first[0] + self.periods[0] * self.turns[0] as f64, first[1] + self.periods[1] * self.turns[1] as f64], self.globals[0]));
        line
    }
}
