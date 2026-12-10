// SPDX-License-Identifier: Apache-2.0
//! The crate's own mesher: it takes the bodies it should, and leaves the rest to SMLib; its meshes
//! are closed, wound outward, within the chord of their faces, with their areas and volume.

use smlib::*;

fn quality(chord: f64, angle_deg: f64) -> Tessellation {
    Tessellation { chord, curve_angle_deg: angle_deg, surface_angle_deg: angle_deg, ..Default::default() }
}

fn edges_where(body: &Brep, keep: impl Fn([f64; 3], [f64; 3]) -> bool) -> Vec<EdgeHandle> {
    body.edges().iter().filter(|edge| keep(edge.start_vertex().unwrap().point().unwrap(), edge.end_vertex().unwrap().point().unwrap())).map(|edge| edge.handle()).collect()
}

/// A box rounded on every edge: cylinders and sphere corners, which SMLib keeps as surfaces of revolution.
fn rounded_box() -> Brep {
    let mut body = create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0).unwrap();
    let all = edges_where(&body, |_, _| true);
    body.fillet_edges(&all, 3.0, CrossSection::Circular, 1, 1.0).unwrap();
    body
}

/// A plate swept from a sketch, rounded at its corners, drilled, its rim rounded: extrusions and tori.
fn drilled_plate() -> Brep {
    let (corner, width, depth) = (5.0, 40.0, 25.0);
    let outline = vec![
        create_line_segment([corner, 0.0, 0.0], [width - corner, 0.0, 0.0]).unwrap(),
        create_arc([width - corner, corner, 0.0], corner, 270.0, 360.0).unwrap(),
        create_line_segment([width, corner, 0.0], [width, depth - corner, 0.0]).unwrap(),
        create_arc([width - corner, depth - corner, 0.0], corner, 0.0, 90.0).unwrap(),
        create_line_segment([width - corner, depth, 0.0], [corner, depth, 0.0]).unwrap(),
        create_arc([corner, depth - corner, 0.0], corner, 90.0, 180.0).unwrap(),
        create_line_segment([0.0, depth - corner, 0.0], [0.0, corner, 0.0]).unwrap(),
        create_arc([corner, corner, 0.0], corner, 180.0, 270.0).unwrap(),
    ];
    let plate = linear_sweep(&outline, [0.0, 0.0, 1.0], 6.0, true).unwrap();
    let hole = linear_sweep(&[create_circle([20.0, 12.5, -1.0], 4.0).unwrap()], [0.0, 0.0, 1.0], 8.0, true).unwrap();
    let mut body = boolean_difference(plate, hole).unwrap();
    let rim = edges_where(&body, |start, end| start[2] > 5.99 && end[2] > 5.99 && (start[0] - 20.0).hypot(start[1] - 12.5) < 4.01);
    body.fillet_edges(&rim, 1.0, CrossSection::Circular, 1, 1.0).unwrap();
    body
}

/// A tube drilled across: a hole in a band round the axis.
fn tube_drilled_across() -> Brep {
    let tube = boolean_difference(create_cylinder([0.0, 0.0, 0.0], 10.0, 40.0).unwrap(), create_cylinder([0.0, 0.0, -1.0], 8.0, 42.0).unwrap()).unwrap();
    let mut drill = create_cylinder([0.0, 0.0, -15.0], 3.0, 30.0).unwrap();
    drill.rotate([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0).unwrap();
    drill.translate([0.0, 0.0, 20.0]).unwrap();
    boolean_difference(tube, drill).unwrap()
}

/// Half a ball: its sphere's loop goes round the pole its face holds.
fn dome() -> Brep {
    boolean_difference(create_sphere([0.0, 0.0, 0.0], 5.0).unwrap(), create_box([-6.0, -6.0, -6.0], 12.0, 12.0, 6.0).unwrap()).unwrap()
}

/// A ball drilled through: the poles of most axes lie on its face, those of the hole's in the holes.
fn ball_drilled_through() -> Brep {
    let drill = create_cylinder([0.0, 0.0, -10.0], 2.0, 20.0).unwrap();
    let mut body = boolean_difference(create_sphere([0.0, 0.0, 0.0], 6.0).unwrap(), drill).unwrap();
    body.rotate([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 90.0).unwrap();
    body
}

/// A sketch with a spline side swept straight: SMLib keeps that side as a general extrusion.
fn swept_spline() -> Brep {
    let spline = create_curve_interp(&[[0.0, 0.0, 0.0], [8.0, 6.0, 0.0], [18.0, 2.0, 0.0], [24.0, 7.0, 0.0], [30.0, 0.0, 0.0]], 1).unwrap();
    let back = create_line_segment([30.0, 0.0, 0.0], [0.0, 0.0, 0.0]).unwrap();
    linear_sweep(&[spline, back], [0.0, 0.0, 1.0], 10.0, true).unwrap()
}

/// A spline profile turned about an axis it keeps away from, all the way round or part of it.
fn turned_spline(angle_deg: f64) -> Brep {
    let spline = create_curve_interp(&[[6.0, 0.0, 0.0], [9.0, 0.0, 5.0], [7.0, 0.0, 10.0], [10.0, 0.0, 15.0], [6.0, 0.0, 20.0]], 1).unwrap();
    let back = create_line_segment([6.0, 0.0, 20.0], [6.0, 0.0, 0.0]).unwrap();
    rotational_sweep(&[spline, back], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], angle_deg, true).unwrap()
}

/// A spline profile from the axis back to it, turned about the axis, alone (a spindle: a pole at
/// each end) or over a flat bottom (a knob: one pole): free-form faces with sides that shrink to
/// points.
fn turned_to_the_axis(bottom: bool, angle_deg: f64) -> Brep {
    if bottom {
        let bottom = create_line_segment([0.0, 0.0, 0.0], [8.0, 0.0, 0.0]).unwrap();
        let spline = create_curve_interp(&[[8.0, 0.0, 0.0], [9.0, 0.0, 5.0], [6.0, 0.0, 10.0], [0.0, 0.0, 12.0]], 1).unwrap();
        let axis = create_line_segment([0.0, 0.0, 12.0], [0.0, 0.0, 0.0]).unwrap();
        return rotational_sweep(&[bottom, spline, axis], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], angle_deg, true).unwrap();
    }
    let spline = create_curve_interp(&[[0.0, 0.0, 0.0], [5.0, 0.0, 4.0], [4.0, 0.0, 10.0], [6.0, 0.0, 15.0], [0.0, 0.0, 20.0]], 1).unwrap();
    let axis = create_line_segment([0.0, 0.0, 20.0], [0.0, 0.0, 0.0]).unwrap();
    rotational_sweep(&[spline, axis], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], angle_deg, true).unwrap()
}

/// A loft from a circle to an ellipse.
fn lofted() -> Brep {
    let mut ellipse = create_ellipse([0.0, 0.0, 0.0], 10.0, 5.0).unwrap();
    ellipse.translate([0.0, 0.0, 20.0]).unwrap();
    skin(&[1, 1], &[create_circle([0.0, 0.0, 0.0], 6.0).unwrap(), ellipse], 3, true).unwrap()
}

/// Closed, wound outward, each triangle within the chord of the body (at its centre), each face's
/// area and the volume within `relative`.
fn assert_faithful(name: &str, body: &Brep, chord: f64, angle_deg: f64, relative: f64) {
    let mesh = body.tessellate_by_mesher(&quality(chord, angle_deg)).unwrap_or_else(|| panic!("{name}: the mesher left it to SMLib at {chord} mm, {angle_deg}°"));
    let (points, normals, stream, face_ids) = (mesh.points(), mesh.normals(), mesh.stream(), mesh.face_ids());
    let point = |index: i32| {
        let at = 3 * index as usize;
        [points[at] as f64, points[at + 1] as f64, points[at + 2] as f64]
    };
    let faces = body.faces();
    let mut areas = vec![0.0; faces.len()];
    let mut uses = std::collections::HashMap::new();
    let mut volume = 0.0;
    for (triangle, corners) in stream.chunks(4).enumerate() {
        assert_eq!(corners[0], 3, "{name}: a polygon that is no triangle");
        let [a, b, c] = [point(corners[1]), point(corners[2]), point(corners[3])];
        for (from, to) in [(corners[1], corners[2]), (corners[2], corners[3]), (corners[3], corners[1])] {
            *uses.entry((from.min(to), from.max(to))).or_insert(0) += 1;
        }
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let wound = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        areas[face_ids[triangle] as usize] += 0.5 * (wound[0] * wound[0] + wound[1] * wound[1] + wound[2] * wound[2]).sqrt();
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let along_normals: f64 = (0..3).map(|corner| (0..3).map(|axis| normals[9 * triangle + 3 * corner + axis] as f64 * wound[axis]).sum::<f64>()).sum();
        assert!(along_normals > 0.0, "{name}: triangle {triangle} wound against its normals");
        let centre = [0, 1, 2].map(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
        let off = body.closest_point(centre).unwrap().1;
        assert!(off <= chord * 1.01, "{name}: triangle {triangle} {off} off the body");
    }
    assert!(uses.values().all(|&count| count == 2), "{name}: the mesh is open");
    let exact = body.volume(1e-6).unwrap();
    assert!((volume - exact).abs() <= relative * exact, "{name}: mesh volume {volume} against {exact}");
    for (index, face) in faces.iter().enumerate() {
        let exact = face.area(1e-6).unwrap();
        assert!((areas[index] - exact).abs() <= relative * exact, "{name}: face {index} meshed as {} against {exact}", areas[index]);
    }
}

/// A column of narrow flutes, twisted as it rises: free-form faces that bend tightly at the flutes'
/// tips and hardly between them, their normals swinging along edges whose chords hardly bend.
fn twisted_flutes(flutes: usize, twist_deg: f64) -> Brep {
    let (outer, inner, height) = (20.0, 18.0, 60.0);
    let ring = |turn_deg: f64, z: f64| -> Vec<Curve> {
        let sector = 360.0 / flutes as f64;
        (0..flutes)
            .map(|flute| {
                let start = flute as f64 * sector + turn_deg;
                // straight flanks from a tip down to the valley and up to the next tip
                let points: Vec<[f64; 3]> = (0..=8)
                    .map(|step| {
                        let share = step as f64 / 8.0;
                        let radius = inner + (outer - inner) * (2.0 * share - 1.0).abs();
                        let angle = (start + share * sector).to_radians();
                        [radius * angle.cos(), radius * angle.sin(), z]
                    })
                    .collect();
                create_curve_interp(&points, 1).unwrap()
            })
            .collect()
    };
    let mut sections = ring(0.0, 0.0);
    sections.extend(ring(twist_deg, height));
    skin(&[flutes as u32, flutes as u32], &sections, 1, true).unwrap()
}

#[test]
fn meshes_analytic_bodies_faithfully() {
    thread::start();
    let mut turned = rounded_box();
    turned.rotate([1.0, 2.0, 3.0], [0.3, -0.5, 0.8], 37.0).unwrap();
    let mut ball_turned = create_sphere([1.0, -2.0, 3.0], 5.0).unwrap();
    ball_turned.rotate([0.0, 0.0, 0.0], [0.3, -0.5, 0.8], 37.0).unwrap();
    let cases = [
        ("box", create_box([0.0, 0.0, 0.0], 30.0, 20.0, 10.0).unwrap()),
        ("cylinder", create_cylinder([0.0, 0.0, 0.0], 10.0, 30.0).unwrap()),
        ("cone", create_cone([0.0, 0.0, 0.0], 10.0, 4.0, 30.0).unwrap()),
        ("cone with an apex", create_cone([0.0, 0.0, 0.0], 5.0, 0.0, 8.0).unwrap()),
        ("torus", create_torus([0.0, 0.0, 0.0], 10.0, 3.0).unwrap()),
        ("partial torus", create_partial_torus([0.0, 0.0, 0.0], 10.0, 3.0, 0.0, 120.0).unwrap()),
        ("partial sphere", create_partial_sphere([0.0, 0.0, 0.0], 5.0, 0.0, 130.0).unwrap()),
        ("ball", create_sphere([0.0, 0.0, 0.0], 5.0).unwrap()),
        ("ball, turned", ball_turned),
        ("dome", dome()),
        ("ball drilled through", ball_drilled_through()),
        ("dimple", boolean_difference(create_box([0.0, 0.0, 0.0], 20.0, 20.0, 10.0).unwrap(), create_sphere([10.0, 10.0, 12.0], 5.0).unwrap()).unwrap()),
        ("rounded box", rounded_box()),
        ("rounded box, turned", turned),
        ("drilled plate", drilled_plate()),
        ("tube drilled across", tube_drilled_across()),
        ("swept spline", swept_spline()),
        ("spline turned round", turned_spline(360.0)),
        ("spline turned part way", turned_spline(250.0)),
        ("loft", lofted()),
        ("spindle", turned_to_the_axis(false, 360.0)),
        ("spindle turned part way", turned_to_the_axis(false, 250.0)),
        ("knob", turned_to_the_axis(true, 360.0)),
    ];
    for (name, body) in &cases {
        // as the view and as an export ask for it
        for (chord, angle_deg) in [(0.01, 15.0), (0.05, 15.0), (0.005, 3.0)] {
            assert_faithful(name, body, chord, angle_deg, 0.02);
        }
    }
    drop(cases);
    thread::bury();
}

#[test]
fn meshes_twisted_flutes_faithfully() {
    thread::start();
    let body = twisted_flutes(24, 45.0);
    // as the view and as an export ask for it (0.08 % and 0.015 % of the diagonal)
    for (chord, angle_deg) in [(0.05, 15.0), (0.01, 3.0)] {
        assert_faithful("twisted flutes", &body, chord, angle_deg, 0.02);
    }
    drop(body);
    thread::bury();
}

#[test]
fn leaves_other_bodies_to_smlib() {
    thread::start();
    // triangles bounded in length, as textures ask for them
    let cylinder = create_cylinder([0.0, 0.0, 0.0], 10.0, 30.0).unwrap();
    assert!(cylinder.tessellate_by_mesher(&Tessellation { max_edge: 1.0, ..quality(0.01, 15.0) }).is_none());
    // a hole moved out past the plate's side: the top and bottom keep it as a loop outside their
    // outer one, which SMLib's mesh shows and this mesher would fill in
    let plate = create_box([-30.0, -20.0, 0.0], 60.0, 40.0, 10.0).unwrap();
    let mut moved = boolean_difference(plate, create_cylinder([0.0, 0.0, -10.0], 5.0, 30.0).unwrap()).unwrap();
    let hole = moved.faces().iter().find(|face| !face.surface().is_planar()).unwrap().handle();
    moved.replace_faces(&[hole], 0.0, [40.0, 0.0, 0.0]).unwrap();
    assert!(moved.tessellate_by_mesher(&quality(0.01, 15.0)).is_none());
    // either way, tessellate gives a mesh
    assert!(!cylinder.tessellate(&quality(0.01, 15.0)).unwrap().stream().is_empty());
    drop((cylinder, moved));
    thread::bury();
}
