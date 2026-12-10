// SPDX-License-Identifier: Apache-2.0
//! Times and checks `Brep::shell` on bodies hollowed to a 2 mm wall: a box, the box with its
//! upright edges rounded, the box rounded on every edge, a cylinder, a cone, a plate with a boss.
//!
//!     cargo run --release --example shell_bench [-- runs [name ...]]
//!
//! Prints per body the median and spread of the time, the shell's faces and edges, how many of its
//! faces are free-form (no plane, cone, cylinder, sphere or torus behind them) and its volume,
//! against the formula where there is one, so a faster shell can be checked to give the same body.

use smlib::{boolean_union, create_box, create_cone, create_cylinder, thread, Brep, CrossSection, EdgeHandle, FaceHandle};
use std::f64::consts::PI;
use std::time::Instant;

fn edges_where(body: &Brep, keep: impl Fn([f64; 3], [f64; 3]) -> bool) -> Vec<EdgeHandle> {
    body.edges()
        .iter()
        .filter(|edge| match (edge.start_vertex().map(|vertex| vertex.point()), edge.end_vertex().map(|vertex| vertex.point())) {
            (Some(Ok(start)), Some(Ok(end))) => keep(start, end),
            _ => false,
        })
        .map(|edge| edge.handle())
        .collect()
}

fn faces_at(body: &Brep, height: f64) -> Vec<FaceHandle> {
    body.faces()
        .into_iter()
        .filter(|face| {
            let (low, high) = face.bounding_box(false).unwrap();
            (low[2] - height).abs() < 1e-3 && (high[2] - height).abs() < 1e-3
        })
        .map(|face| face.handle())
        .collect()
}

struct Case {
    name: &'static str,
    body: Brep,
    open: Vec<FaceHandle>,
    expected: Option<f64>,
}

fn cases() -> smlib::Result<Vec<Case>> {
    let rounded_rectangle = |width: f64, depth: f64, radius: f64| width * depth - (4.0 - PI) * radius * radius;
    let mut cases = Vec::new();

    let body = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 30.0)?;
    let open = faces_at(&body, 30.0);
    cases.push(Case { name: "box", body, open, expected: Some(80.0 * 50.0 * 30.0 - 76.0 * 46.0 * 28.0) });

    let mut body = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 30.0)?;
    let upright = edges_where(&body, |start, end| (start[0] - end[0]).abs() < 1e-9 && (start[1] - end[1]).abs() < 1e-9);
    body.fillet_edges(&upright, 8.0, CrossSection::Circular, 1, 1.0)?;
    let open = faces_at(&body, 30.0);
    let expected = rounded_rectangle(80.0, 50.0, 8.0) * 30.0 - rounded_rectangle(76.0, 46.0, 6.0) * 28.0;
    cases.push(Case { name: "box-r8", body, open, expected: Some(expected) });

    let mut body = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 30.0)?;
    let all = edges_where(&body, |_, _| true);
    body.fillet_edges(&all, 5.0, CrossSection::Circular, 1, 1.0)?;
    let open = faces_at(&body, 30.0);
    cases.push(Case { name: "box-rounded", body, open, expected: None });

    let body = create_cylinder([0.0, 0.0, 0.0], 20.0, 40.0)?;
    let open = faces_at(&body, 40.0);
    cases.push(Case { name: "cylinder", body, open, expected: Some(PI * (20.0 * 20.0 * 40.0 - 18.0 * 18.0 * 38.0)) });

    let body = create_cone([0.0, 0.0, 0.0], 20.0, 12.0, 30.0)?;
    let open = faces_at(&body, 30.0);
    cases.push(Case { name: "cone", body, open, expected: None });

    let plate = create_box([-40.0, -25.0, 0.0], 80.0, 50.0, 10.0)?;
    let boss = create_cylinder([0.0, 0.0, 10.0], 10.0, 15.0)?;
    let body = boolean_union(plate, boss)?;
    let open = faces_at(&body, 0.0);
    cases.push(Case { name: "plate-boss", body, open, expected: None });

    Ok(cases)
}

fn main() -> smlib::Result<()> {
    thread::start();
    let mut arguments = std::env::args().skip(1);
    let runs: usize = arguments.next().and_then(|runs| runs.parse().ok()).unwrap_or(21);
    let only: Vec<String> = arguments.collect();
    for case in cases()? {
        if !only.is_empty() && !only.iter().any(|name| name == case.name) {
            continue;
        }
        let mut times = Vec::with_capacity(runs);
        let mut shell = None;
        for _ in 0..runs {
            let start = Instant::now();
            let result = case.body.shell(-2.0, true, true, true, &case.open)?;
            times.push(start.elapsed().as_secs_f64() * 1e3);
            shell = Some(result);
        }
        let shell = shell.unwrap();
        times.sort_by(f64::total_cmp);
        let volume = shell.volume(1e-9)?;
        let free_form = shell.faces().iter().filter(|face| face.surface().analytic().is_none()).count();
        let against = case.expected.map(|expected| format!("  formula {expected:.6} ({:.1e} rel.)", (volume - expected).abs() / expected)).unwrap_or_default();
        println!(
            "{:12} {:8.2} ms  [{:.2} – {:.2}]  faces {:3} ({free_form} free-form)  edges {:3}  solid {}  volume {volume:.9}{against}",
            case.name,
            times[times.len() / 2],
            times[0],
            times[times.len() - 1],
            shell.face_count(),
            shell.edges().len(),
            shell.is_manifold_solid()
        );
    }
    Ok(())
}
