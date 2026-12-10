// SPDX-License-Identifier: Apache-2.0
//! Times booleans, rounds and chamfers on parts like cadler's heavy models: a knob with 48 grooves
//! whose edges are rounded, a heatsink with 196 pins rounded at their roots, a tray with 15 pockets
//! rounded at their floors and a plate with 600 holes.
//!
//!     cargo run --release --example rounds_bench [-- knob heatsink tray plate] [runs]
//!
//! Prints per part and stage the median time, and the part's faces, edges and volume, so a faster
//! build can be checked to give the same body.

use smlib::{boolean_difference, boolean_union, create_arc, create_box, create_cylinder, create_line_segment, create_sphere, linear_sweep, merge_breps, BooleanOp, Brep, CrossSection, EdgeHandle};
use std::time::Instant;

type Bounds = ([f64; 3], [f64; 3]);

/// The places of the edges between two faces (no seams) whose boxes `keep` takes.
fn edges_where(body: &Brep, keep: impl Fn(Bounds) -> bool) -> Vec<usize> {
    let edges = body.edges();
    (0..edges.len())
        .filter(|&index| {
            let faces = edges[index].faces();
            faces.len() == 2 && faces[0].handle() != faces[1].handle() && edges[index].bounding_box(true).is_ok_and(&keep)
        })
        .collect()
}

fn handles(body: &Brep, edges: &[usize]) -> Vec<EdgeHandle> {
    let all = body.edges();
    edges.iter().map(|&index| all[index].handle()).collect()
}

fn extent(bounds: Bounds, axis: usize) -> f64 {
    bounds.1[axis] - bounds.0[axis]
}

fn vertical(bounds: Bounds) -> bool {
    extent(bounds, 0) < 1e-6 && extent(bounds, 1) < 1e-6 && extent(bounds, 2) > 1e-6
}

fn flat_at(bounds: Bounds, z: f64) -> bool {
    (bounds.0[2] - z).abs() < 1e-6 && (bounds.1[2] - z).abs() < 1e-6
}

/// A round as cadler tries it: on a copy, and once more with the rails rolled where that fails.
fn try_round(body: &Brep, edges: &[usize], radius: f64) -> smlib::Result<Brep> {
    let mut first = body.copy()?;
    match first.fillet_edges(&handles(&first, edges), radius, CrossSection::Circular, 1, 1.0) {
        Ok(()) => Ok(first),
        Err(_) => {
            let mut rolled = body.copy()?;
            rolled.fillet_edges_rolled(&handles(&rolled, edges), radius, CrossSection::Circular, 1, 1.0)?;
            Ok(rolled)
        }
    }
}

/// The round at `radius`, else at the largest hundredth below it that works (cadler's search).
fn round(body: &mut Brep, edges: &[usize], radius: f64) -> smlib::Result<f64> {
    let error = match try_round(body, edges, radius) {
        Ok(rounded) => {
            *body = rounded;
            return Ok(radius);
        }
        Err(error) => error,
    };
    let (mut works, mut fails) = (0i64, (radius * 100.0).round() as i64);
    let mut found = None;
    while fails - works > 1 {
        let middle = (works + fails) / 2;
        match try_round(body, edges, middle as f64 / 100.0) {
            Ok(rounded) => {
                works = middle;
                found = Some(rounded);
            }
            Err(_) => fails = middle,
        }
    }
    *body = found.ok_or(error)?;
    Ok(works as f64 / 100.0)
}

fn chamfer(body: &mut Brep, edges: &[usize], distance: f64) -> smlib::Result<()> {
    body.fillet_edges(&handles(body, edges), distance, CrossSection::Linear, 1, 1.0)
}

/// Pairwise unions in a balanced tree, as cadler joins turned copies.
fn union_tree(mut parts: Vec<Brep>) -> smlib::Result<Brep> {
    while parts.len() > 1 {
        let mut next = Vec::with_capacity(parts.len().div_ceil(2));
        let mut pairs = parts.into_iter();
        while let Some(first) = pairs.next() {
            next.push(match pairs.next() {
                Some(second) => boolean_union(first, second)?,
                None => first,
            });
        }
        parts = next;
    }
    Ok(parts.pop().expect("one part"))
}

fn merged(parts: Vec<Brep>) -> smlib::Result<Brep> {
    merge_breps(parts, BooleanOp::Union).map_err(|(error, _)| error)
}

fn rounded_rect(width: f64, depth: f64, corner: f64, center: [f64; 2], z: f64) -> smlib::Result<Vec<smlib::Curve>> {
    let (x0, y0) = (center[0] - width / 2.0, center[1] - depth / 2.0);
    let (x1, y1) = (x0 + width, y0 + depth);
    Ok(vec![
        create_line_segment([x0 + corner, y0, z], [x1 - corner, y0, z])?,
        create_arc([x1 - corner, y0 + corner, z], corner, 270.0, 360.0)?,
        create_line_segment([x1, y0 + corner, z], [x1, y1 - corner, z])?,
        create_arc([x1 - corner, y1 - corner, z], corner, 0.0, 90.0)?,
        create_line_segment([x1 - corner, y1, z], [x0 + corner, y1, z])?,
        create_arc([x0 + corner, y1 - corner, z], corner, 90.0, 180.0)?,
        create_line_segment([x0, y1 - corner, z], [x0, y0 + corner, z])?,
        create_arc([x0 + corner, y0 + corner, z], corner, 180.0, 270.0)?,
    ])
}

struct Stages(Vec<(&'static str, f64)>);

impl Stages {
    fn time<T>(&mut self, name: &'static str, work: impl FnOnce() -> smlib::Result<T>) -> smlib::Result<T> {
        let start = Instant::now();
        let result = work().map_err(|error| smlib::Error::new(format!("{name}: {}", error.message)))?;
        self.0.push((name, start.elapsed().as_secs_f64() * 1e3));
        Ok(result)
    }
}

fn knob(stages: &mut Stages) -> smlib::Result<Brep> {
    let (radius, height, grooves) = (20.0, 22.0, 48);
    let body = stages.time("dome", || {
        let mut dome = create_sphere([0.0, 0.0, 0.0], radius)?;
        dome.scale([1.0, 1.0, 0.25])?;
        dome.translate([0.0, 0.0, height])?;
        boolean_union(create_cylinder([0.0, 0.0, 0.0], radius, height)?, dome)
    })?;
    let pattern = stages.time("pattern", || {
        let mut parts = Vec::with_capacity(grooves);
        for index in 0..grooves {
            let mut groove = create_cylinder([radius, 0.0, 2.0], 1.1, height - 4.0)?;
            let angle = std::f64::consts::TAU * index as f64 / grooves as f64;
            if index > 0 {
                groove.transform([0.0, 0.0, 0.0], [angle.cos(), angle.sin(), 0.0], [-angle.sin(), angle.cos(), 0.0])?;
            }
            parts.push(groove);
        }
        union_tree(parts)
    })?;
    let mut body = stages.time("cut", || boolean_difference(body, pattern))?;
    stages.time("rounds", || {
        let edges = edges_where(&body, vertical);
        assert_eq!(edges.len(), 2 * grooves, "knob: groove edges");
        let used = round(&mut body, &edges, 0.3)?;
        assert_eq!(used, 0.22, "knob: round radius");
        Ok(())
    })?;
    let mut body = stages.time("bore", || {
        let mut screw = create_cylinder([0.0, 0.0, 0.0], 1.4, radius)?;
        screw.rotate([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 90.0)?;
        screw.translate([0.0, 0.0, 8.0])?;
        let body = boolean_difference(body, screw)?;
        boolean_difference(body, create_box([-0.6, radius * 0.15, height + radius * 0.25 - 2.5], 1.2, radius * 0.6, 4.0)?)
    })?;
    stages.time("chamfers", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, 0.0));
        chamfer(&mut body, &edges, 0.5)
    })?;
    Ok(body)
}

fn heatsink(stages: &mut Stages) -> smlib::Result<Brep> {
    let (size, base, pitch, count, pin) = (84.0, 6.0, 5.4, 14, 1.3);
    let start = -((count - 1) as f64) * pitch / 2.0;
    let pins = stages.time("pattern", || {
        let mut parts = Vec::with_capacity(count * count);
        for row in 0..count {
            for column in 0..count {
                parts.push(create_cylinder([start + column as f64 * pitch, start + row as f64 * pitch, base], pin, 22.0)?);
            }
        }
        merged(parts)
    })?;
    let mut body = stages.time("union", || boolean_union(create_box([-size / 2.0, -size / 2.0, 0.0], size, size, base)?, pins))?;
    stages.time("rounds", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, base) && extent(bounds, 0) < 3.0);
        assert!(edges.len() >= count * count, "heatsink: pin roots");
        round(&mut body, &edges, 0.6).map(|used| assert_eq!(used, 0.6, "heatsink: round radius"))
    })?;
    let mut body = stages.time("holes", || {
        let mut body = body;
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            body = boolean_difference(body, create_cylinder([x * (size / 2.0 - 5.0), y * (size / 2.0 - 5.0), -1.0], 1.7, base + 2.0)?)?;
        }
        Ok(body)
    })?;
    stages.time("chamfers", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, 0.0) && (extent(bounds, 0) > 10.0 || extent(bounds, 1) > 10.0));
        chamfer(&mut body, &edges, 0.8)
    })?;
    Ok(body)
}

fn tray(stages: &mut Stages) -> smlib::Result<Brep> {
    let (width, depth, height, wall, floor) = (170.0, 110.0, 32.0, 2.4, 2.5);
    let (columns, rows) = (5, 3);
    let pocket = ((width - wall * (columns as f64 + 1.0)) / columns as f64, (depth - wall * (rows as f64 + 1.0)) / rows as f64);
    let block = stages.time("block", || linear_sweep(&rounded_rect(width, depth, 10.0, [0.0, 0.0], 0.0)?, [0.0, 0.0, 1.0], height, true))?;
    let pockets = stages.time("pattern", || {
        let mut parts = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let center = [(column as f64 - 2.0) * (pocket.0 + wall), (row as f64 - 1.0) * (pocket.1 + wall)];
                parts.push(linear_sweep(&rounded_rect(pocket.0, pocket.1, 6.0, center, floor)?, [0.0, 0.0, 1.0], height, true)?);
            }
        }
        merged(parts)
    })?;
    let mut body = stages.time("cut", || boolean_difference(block, pockets))?;
    stages.time("rounds", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, floor));
        round(&mut body, &edges, 3.0).map(|used| assert_eq!(used, 3.0, "tray: round radius"))
    })?;
    stages.time("chamfers", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, height));
        chamfer(&mut body, &edges, 0.8)
    })?;
    let mut body = stages.time("notches", || {
        let mut body = body;
        for column in 0..columns {
            let x = -width / 2.0 + wall + pocket.0 / 2.0 + column as f64 * (pocket.0 + wall);
            let mut notch = create_cylinder([0.0, 0.0, 0.0], 9.0, 20.0)?;
            notch.rotate([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0)?;
            notch.translate([x, -depth / 2.0 + 16.0, height + 2.0])?;
            body = boolean_difference(body, notch)?;
        }
        Ok(body)
    })?;
    stages.time("bottom", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, 0.0));
        chamfer(&mut body, &edges, 0.6)
    })?;
    Ok(body)
}

fn plate(stages: &mut Stages) -> smlib::Result<Brep> {
    let (columns, rows, pitch) = (30, 20, 6.4);
    let mut body = stages.time("block", || linear_sweep(&rounded_rect(200.0, 140.0, 8.0, [0.0, 0.0], 0.0)?, [0.0, 0.0, 1.0], 3.0, true))?;
    stages.time("chamfers", || {
        let edges = edges_where(&body, |bounds| flat_at(bounds, 3.0));
        chamfer(&mut body, &edges, 0.5)
    })?;
    let holes = stages.time("pattern", || {
        let mut parts = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            for column in 0..columns {
                let x = (column as f64 - (columns - 1) as f64 / 2.0) * pitch;
                let y = (row as f64 - (rows - 1) as f64 / 2.0) * pitch;
                parts.push(create_cylinder([x, y, -5.0], 2.0, 10.0)?);
            }
        }
        merged(parts)
    })?;
    stages.time("cut", || boolean_difference(body, holes))
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn main() {
    smlib::thread::start();
    let mut names: Vec<String> = Vec::new();
    let mut runs = 3;
    for argument in std::env::args().skip(1) {
        match argument.parse::<usize>() {
            Ok(count) => runs = count,
            Err(_) => names.push(argument),
        }
    }
    if names.is_empty() {
        names = ["knob", "heatsink", "tray", "plate"].map(String::from).to_vec();
    }
    for name in &names {
        let build: fn(&mut Stages) -> smlib::Result<Brep> = match name.as_str() {
            "knob" => knob,
            "heatsink" => heatsink,
            "tray" => tray,
            "plate" => plate,
            other => panic!("no part {other}"),
        };
        let mut timings: Vec<Stages> = Vec::new();
        let mut totals = Vec::new();
        let mut last = None;
        for _ in 0..runs {
            let mut stages = Stages(Vec::new());
            let start = Instant::now();
            let body = build(&mut stages).unwrap_or_else(|error| panic!("{name}: {}", error.message));
            totals.push(start.elapsed().as_secs_f64() * 1e3);
            timings.push(stages);
            last = Some(body);
            smlib::thread::bury();
        }
        let body = last.expect("a run");
        let stages: Vec<String> = (0..timings[0].0.len()).map(|index| format!("{} {:.0}", timings[0].0[index].0, median(timings.iter().map(|stages| stages.0[index].1).collect()))).collect();
        println!("{name}: {:.0} ms ({})", median(totals), stages.join(", "));
        println!("  {} faces, {} edges, volume {:.12e}, solid {}", body.face_count(), body.edge_count(), body.volume(1e-9).unwrap_or(f64::NAN), body.is_manifold_solid());
    }
}
