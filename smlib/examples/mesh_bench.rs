// SPDX-License-Identifier: Apache-2.0
//! Times and checks the tessellation of bodies as a viewer asks for it: chord 0.08 % of the body's
//! diagonal, 15° angles, by this crate's own mesher (where it covers the body) and by SMLib's.
//! Without arguments the bodies are built here: an enclosure (a box rounded at its corners and
//! top, shelled open at the bottom, 24 holes through its top rounded at their rims) and smaller
//! shapes that try the mesher's cases; with arguments each is a file written by
//! `Brep::write_to_file` (binary).
//!
//!     cargo run --release --example mesh_bench [-- body.smb ...]
//!
//! Prints per body and mesher the median and spread of the time, the mesh's size, whether it is
//! closed, how far it strays from the body, and its area and volume against the body's, so a faster
//! mesh can be checked to be no coarser and no less right. With MESH_DETAIL set, the triangles of
//! each face too; with SMLIB_MESHER_TRACE set, why the mesher leaves a body to SMLib; with
//! MESH_EXPORT set, as finely as a mesh export asks; with MESH_OWN_ONLY set, only the own mesher.

use smlib::{
    boolean_difference, boolean_union, create_arc, create_box, create_circle, create_cone, create_curve_interp, create_cylinder, create_line_segment, create_partial_torus, create_sphere,
    create_torus, linear_sweep, rotational_sweep, thread, Brep, CrossSection, EdgeHandle, FaceHandle, Mesh, Tessellation,
};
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

fn enclosure() -> smlib::Result<Brep> {
    let mut body = create_box([-60.0, -40.0, 0.0], 120.0, 80.0, 40.0)?;
    let vertical = edges_where(&body, |start, end| (start[0] - end[0]).abs() < 1e-9 && (start[1] - end[1]).abs() < 1e-9);
    body.fillet_edges(&vertical, 8.0, CrossSection::Circular, 1, 1.0)?;
    let top = edges_where(&body, |start, end| start[2] > 39.99 && end[2] > 39.99);
    body.fillet_edges(&top, 4.0, CrossSection::Circular, 1, 1.0)?;
    let bottom: Vec<FaceHandle> = body
        .faces()
        .iter()
        .filter(|face| face.edges().iter().all(|edge| edge.start_vertex().map(|vertex| vertex.point()).is_some_and(|point| point.is_ok_and(|point| point[2].abs() < 1e-6))))
        .map(|face| face.handle())
        .collect();
    let mut body = body.shell(-2.0, true, true, true, &bottom)?;
    for row in 0..4 {
        for column in 0..6 {
            let center = [-37.5 + 15.0 * column as f64, -22.5 + 15.0 * row as f64];
            body = boolean_difference(body, create_cylinder([center[0], center[1], 37.0], 3.0, 4.0)?)?;
        }
    }
    let rims = edges_where(&body, |start, _| (start[2] - 40.0).abs() < 0.5 && start[0].abs() < 45.0 && start[1].abs() < 30.0);
    body.fillet_edges(&rims, 0.8, CrossSection::Circular, 1, 1.0)?;
    Ok(body)
}

fn rounded_box() -> smlib::Result<Brep> {
    let mut body = create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0)?;
    let all = edges_where(&body, |_, _| true);
    body.fillet_edges(&all, 3.0, CrossSection::Circular, 1, 1.0)?;
    Ok(body)
}

fn crossed_cylinders() -> smlib::Result<Brep> {
    let upright = create_cylinder([0.0, 0.0, -20.0], 8.0, 40.0)?;
    let mut lying = create_cylinder([0.0, 0.0, -20.0], 5.0, 40.0)?;
    lying.rotate([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 90.0)?;
    boolean_union(upright, lying)
}

fn tube_with_side_hole() -> smlib::Result<Brep> {
    let tube = boolean_difference(create_cylinder([0.0, 0.0, 0.0], 10.0, 40.0)?, create_cylinder([0.0, 0.0, -1.0], 8.0, 42.0)?)?;
    let mut drill = create_cylinder([0.0, 0.0, -15.0], 3.0, 30.0)?;
    drill.rotate([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0)?;
    drill.translate([0.0, 0.0, 20.0])?;
    boolean_difference(tube, drill)
}

/// A plate swept from a sketch: a rectangle with rounded corners and a round hole.
fn extruded_profile() -> smlib::Result<Brep> {
    let corner = 5.0;
    let (width, depth) = (40.0, 25.0);
    let outline = vec![
        create_line_segment([corner, 0.0, 0.0], [width - corner, 0.0, 0.0])?,
        create_arc([width - corner, corner, 0.0], corner, 270.0, 360.0)?,
        create_line_segment([width, corner, 0.0], [width, depth - corner, 0.0])?,
        create_arc([width - corner, depth - corner, 0.0], corner, 0.0, 90.0)?,
        create_line_segment([width - corner, depth, 0.0], [corner, depth, 0.0])?,
        create_arc([corner, depth - corner, 0.0], corner, 90.0, 180.0)?,
        create_line_segment([0.0, depth - corner, 0.0], [0.0, corner, 0.0])?,
        create_arc([corner, corner, 0.0], corner, 180.0, 270.0)?,
    ];
    let plate = linear_sweep(&outline, [0.0, 0.0, 1.0], 6.0, true)?;
    let hole = linear_sweep(&[create_circle([20.0, 12.5, -1.0], 4.0)?], [0.0, 0.0, 1.0], 8.0, true)?;
    boolean_difference(plate, hole)
}

/// A sketch with a spline side swept straight (a general extrusion to SMLib).
fn swept_spline() -> smlib::Result<Brep> {
    let spline = create_curve_interp(&[[0.0, 0.0, 0.0], [8.0, 6.0, 0.0], [18.0, 2.0, 0.0], [24.0, 7.0, 0.0], [30.0, 0.0, 0.0]], 1)?;
    let back = create_line_segment([30.0, 0.0, 0.0], [0.0, 0.0, 0.0])?;
    linear_sweep(&[spline, back], [0.0, 0.0, 1.0], 10.0, true)
}

/// A vase-like wall: a spline profile turned all the way round (a general surface of revolution).
fn turned_spline() -> smlib::Result<Brep> {
    let spline = create_curve_interp(&[[6.0, 0.0, 0.0], [9.0, 0.0, 5.0], [7.0, 0.0, 10.0], [10.0, 0.0, 15.0], [6.0, 0.0, 20.0]], 1)?;
    let back = create_line_segment([6.0, 0.0, 20.0], [6.0, 0.0, 0.0])?;
    rotational_sweep(&[spline, back], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 360.0, true)
}

/// A spindle: a spline from a point of the axis to another, turned all the way round (poles where
/// a free-form face's side shrinks to a point).
fn spindle() -> smlib::Result<Brep> {
    let spline = create_curve_interp(&[[0.0, 0.0, 0.0], [5.0, 0.0, 4.0], [4.0, 0.0, 10.0], [6.0, 0.0, 15.0], [0.0, 0.0, 20.0]], 1)?;
    let axis = create_line_segment([0.0, 0.0, 20.0], [0.0, 0.0, 0.0])?;
    rotational_sweep(&[spline, axis], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 360.0, true)
}

/// A knob: a flat bottom and a spline up to the axis, turned all the way round.
fn knob() -> smlib::Result<Brep> {
    let bottom = create_line_segment([0.0, 0.0, 0.0], [8.0, 0.0, 0.0])?;
    let spline = create_curve_interp(&[[8.0, 0.0, 0.0], [9.0, 0.0, 5.0], [6.0, 0.0, 10.0], [0.0, 0.0, 12.0]], 1)?;
    let axis = create_line_segment([0.0, 0.0, 12.0], [0.0, 0.0, 0.0])?;
    rotational_sweep(&[bottom, spline, axis], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 360.0, true)
}

/// The enclosure with a lofted handle on top, from a circle to an ellipse: free-form faces the
/// mesher leaves to SMLib, after it has looked at the faces before them.
fn with_loft() -> smlib::Result<Brep> {
    let mut ellipse = smlib::create_ellipse([0.0, 0.0, 0.0], 10.0, 5.0)?;
    ellipse.translate([0.0, 0.0, 50.0])?;
    let handle = smlib::skin(&[1, 1], &[create_circle([0.0, 0.0, 39.0], 6.0)?, ellipse], 3, true)?;
    boolean_union(enclosure()?, handle)
}

/// A column of narrow flutes, twisted as it rises: free-form faces that bend tightly at the flutes'
/// tips and hardly between them (like a vase's).
fn twisted_flutes(flutes: usize, twist_deg: f64) -> smlib::Result<Brep> {
    let (outer, inner, height) = (20.0, 18.0, 60.0);
    let ring = |turn_deg: f64, z: f64| -> smlib::Result<Vec<smlib::Curve>> {
        let sector = 360.0 / flutes as f64;
        (0..flutes)
            .map(|flute| {
                let start = flute as f64 * sector + turn_deg;
                let points: Vec<[f64; 3]> = (0..=8)
                    .map(|step| {
                        let share = step as f64 / 8.0;
                        let radius = inner + (outer - inner) * (2.0 * share - 1.0).abs();
                        let angle = (start + share * sector).to_radians();
                        [radius * angle.cos(), radius * angle.sin(), z]
                    })
                    .collect();
                create_curve_interp(&points, 1)
            })
            .collect()
    };
    let mut sections = ring(0.0, 0.0)?;
    sections.extend(ring(twist_deg, height)?);
    smlib::skin(&[flutes as u32, flutes as u32], &sections, 1, true)
}

fn tilted_enclosure() -> smlib::Result<Brep> {
    let mut body = enclosure()?;
    body.rotate([1.0, 2.0, 3.0], [0.3, -0.5, 0.8], 37.0)?;
    Ok(body)
}

/// The mesh's polygons as triangles (fans): [corner count, point indices..., ...].
fn triangles_of(stream: &[i32]) -> Vec<[usize; 3]> {
    let mut triangles = Vec::new();
    let mut at = 0;
    while at < stream.len() {
        let count = stream[at] as usize;
        let corners = &stream[at + 1..at + 1 + count];
        for index in 1..count.saturating_sub(1) {
            triangles.push([corners[0] as usize, corners[index] as usize, corners[index + 1] as usize]);
        }
        at += 1 + count;
    }
    triangles
}

struct Checks {
    open_edges: usize,
    deviation: f64,
    area: f64,
    volume: f64,
    /// triangles whose corner normals point against the triangle's own turn
    turned: usize,
}

/// An edge of a mesh by its two ends rounded to 1e-5 mm.
type EdgeKey = ([i64; 3], [i64; 3]);

fn check(body: &Brep, mesh: &Mesh) -> smlib::Result<Checks> {
    let points = mesh.points();
    let normals = mesh.normals();
    let triangles = triangles_of(mesh.stream());
    let point = |index: usize| [points[3 * index] as f64, points[3 * index + 1] as f64, points[3 * index + 2] as f64];
    let key = |index: usize| -> [i64; 3] { [0, 1, 2].map(|axis| (points[3 * index + axis] as f64 * 1e5).round() as i64) };
    let mut uses: std::collections::HashMap<([i64; 3], [i64; 3]), usize> = std::collections::HashMap::new();
    let (mut deviation, mut area, mut volume, mut turned) = (0.0f64, 0.0, 0.0, 0);
    let mut turned_faces: std::collections::BTreeMap<i32, usize> = std::collections::BTreeMap::new();
    let mut edge_faces: std::collections::HashMap<EdgeKey, Vec<i32>> = std::collections::HashMap::new();
    for (number, triangle) in triangles.iter().enumerate() {
        for side in 0..3 {
            let (first, second) = (key(triangle[side]), key(triangle[(side + 1) % 3]));
            if first != second {
                *uses.entry(if first < second { (first, second) } else { (second, first) }).or_insert(0) += 1;
                edge_faces.entry(if first < second { (first, second) } else { (second, first) }).or_default().push(mesh.face_ids()[number]);
            }
        }
        let [a, b, c] = triangle.map(point);
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let cross = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        area += 0.5 * (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let corner_normal: f64 = (0..3).map(|corner| (0..3).map(|axis| normals[9 * number + 3 * corner + axis] as f64 * cross[axis]).sum::<f64>()).sum();
        if corner_normal < 0.0 {
            turned += 1;
            if std::env::var_os("MESH_DETAIL").is_some() {
                let count = turned_faces.entry(mesh.face_ids()[number]).or_insert(0usize);
                *count += 1;
                if *count <= 3 {
                    let corner_normals: Vec<[f32; 3]> = (0..3).map(|corner| [0, 1, 2].map(|axis| normals[9 * number + 3 * corner + axis])).collect();
                    println!("    turned on face {}: {:?} {a:?} {b:?} {c:?} normals {corner_normals:?}", mesh.face_ids()[number], triangle);
                }
            }
        }
        let centre = [0, 1, 2].map(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
        deviation = deviation.max(body.closest_point(centre)?.1);
    }
    if !turned_faces.is_empty() {
        let faces = body.faces();
        for (face, count) in &turned_faces {
            println!("    face {face}: {count} triangles turned, {:?}", faces[*face as usize].surface().kind());
        }
    }
    if std::env::var_os("MESH_DETAIL").is_some() {
        let mut open: std::collections::BTreeMap<Vec<i32>, (usize, EdgeKey)> = std::collections::BTreeMap::new();
        for (edge, faces) in &edge_faces {
            if faces.len() != 2 {
                let mut faces = faces.clone();
                faces.sort();
                open.entry(faces).or_insert((0, *edge)).0 += 1;
            }
        }
        for (faces, (count, example)) in open.iter().take(12) {
            println!("    {count} open edges on faces {faces:?}, e.g. {example:?}");
        }
    }
    Ok(Checks { open_edges: uses.values().filter(|&&count| count != 2).count(), deviation, area, volume, turned })
}

fn time(runs: usize, make: impl Fn() -> smlib::Result<Option<Mesh>>) -> smlib::Result<Option<(Vec<f64>, Mesh)>> {
    let mut times = Vec::with_capacity(runs);
    let mut last = None;
    for _ in 0..runs {
        let started = Instant::now();
        let Some(mesh) = make()? else { return Ok(None) };
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        last = Some(mesh);
    }
    times.sort_by(f64::total_cmp);
    Ok(last.map(|mesh| (times, mesh)))
}

fn report(name: &str, body: &Brep, runs: usize) -> smlib::Result<()> {
    // MESH_RUNS: this many runs each instead
    let runs = std::env::var("MESH_RUNS").ok().and_then(|runs| runs.parse().ok()).unwrap_or(runs);
    // MESH_ONLY: only the bodies whose name holds this text
    if std::env::var("MESH_ONLY").is_ok_and(|only| !name.contains(only.as_str())) {
        return Ok(());
    }
    let mut shapes = std::collections::BTreeMap::new();
    for face in body.faces() {
        let shape = match face.surface().analytic() {
            Some(smlib::Analytic::Plane(_)) => "plane",
            Some(smlib::Analytic::Cone { slope: 0.0, .. }) => "cylinder",
            Some(smlib::Analytic::Cone { .. }) => "cone",
            Some(smlib::Analytic::Sphere { .. }) => "sphere",
            Some(smlib::Analytic::Torus { .. }) => "torus",
            None => "other",
        };
        *shapes.entry(shape).or_insert(0usize) += 1;
    }
    let (low, high) = body.bounding_box(false)?;
    let diagonal = ((high[0] - low[0]).powi(2) + (high[1] - low[1]).powi(2) + (high[2] - low[2]).powi(2)).sqrt();
    // MESH_EXPORT: as fine as a mesh export asks (0.015 % of the diagonal, 3°)
    let (share, angle) = if std::env::var_os("MESH_EXPORT").is_some() { (1.5e-4, 3.0) } else { (8e-4, 15.0) };
    // MESH_CHORD: this chord in mm instead
    let chord = std::env::var("MESH_CHORD").ok().and_then(|chord| chord.parse().ok()).unwrap_or((1e-4f64).max(diagonal * share));
    let quality = Tessellation { chord, curve_angle_deg: angle, surface_angle_deg: angle, ..Default::default() };
    let (exact_area, exact_volume) = (body.area(1e-6)?, body.volume(1e-6)?);
    println!("{name}: {} faces {shapes:?}, chord {:.4} mm", body.face_count(), quality.chord);
    let own = time(runs, || Ok(body.tessellate_by_mesher(&quality)))?;
    // MESH_OWN_ONLY: only this crate's mesher (for profiling it)
    let own_only = std::env::var_os("MESH_OWN_ONLY").is_some();
    let kernel = if own_only { None } else { time(runs, || body.tessellate_by_kernel(&quality).map(Some))? };
    let combined = if own_only { None } else { time(runs, || body.tessellate(&quality).map(Some))? };
    for (mesher, result) in [("mesher", own), ("SMLib ", kernel), ("either", combined)] {
        let Some((times, mesh)) = result else {
            println!("  {mesher}: does not cover it");
            continue;
        };
        if std::env::var_os("MESH_DETAIL").is_some() {
            let faces = body.faces();
            let mut per_face = vec![0usize; faces.len()];
            for &face_id in mesh.face_ids() {
                per_face[face_id as usize] += 1;
            }
            for (face, count) in faces.iter().zip(per_face) {
                println!("    {count:5} triangles on {:?}", face.surface().analytic());
            }
        }
        let checks = check(body, &mesh)?;
        println!(
            "  {mesher}: {:7.2} ms (min {:.2}, max {:.2}, {runs} runs) {:6} triangles, {} open edges, {} turned, off by {:.4} mm, area {:+.4} %, volume {:+.4} %",
            times[runs / 2],
            times[0],
            times[runs - 1],
            mesh.face_ids().len(),
            checks.open_edges,
            checks.turned,
            checks.deviation,
            100.0 * (checks.area - exact_area) / exact_area,
            100.0 * (checks.volume - exact_volume) / exact_volume,
        );
    }
    Ok(())
}

fn main() -> smlib::Result<()> {
    thread::start();
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        report("enclosure", &enclosure()?, 30)?;
        report("tilted enclosure", &tilted_enclosure()?, 10)?;
        report("box", &create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0)?, 10)?;
        report("cylinder", &create_cylinder([0.0, 0.0, 0.0], 10.0, 30.0)?, 10)?;
        report("cone", &create_cone([0.0, 0.0, 0.0], 10.0, 4.0, 30.0)?, 10)?;
        report("sphere", &create_sphere([0.0, 0.0, 0.0], 10.0)?, 10)?;
        report("torus", &create_torus([0.0, 0.0, 0.0], 10.0, 3.0)?, 10)?;
        report("partial torus", &create_partial_torus([0.0, 0.0, 0.0], 10.0, 3.0, 0.0, 120.0)?, 10)?;
        report("rounded box", &rounded_box()?, 10)?;
        report("crossed cylinders", &crossed_cylinders()?, 10)?;
        report("tube with side hole", &tube_with_side_hole()?, 10)?;
        report("extruded profile", &extruded_profile()?, 10)?;
        report("swept spline", &swept_spline()?, 10)?;
        report("turned spline", &turned_spline()?, 10)?;
        report("enclosure with a lofted handle", &with_loft()?, 10)?;
        report("twisted flutes", &twisted_flutes(24, 45.0)?, 5)?;
        report("spindle", &spindle()?, 10)?;
        report("knob", &knob()?, 10)?;
    }
    for file in files {
        report(&file, &Brep::read_from_file(&file, false)?, 10)?;
    }
    Ok(())
}
