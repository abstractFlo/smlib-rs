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

/// A cylinder from `from` to `to` out along +z, then turned about the origin. The seam of SMLib's ball runs from pole
/// to pole, along z, through +x: what is turned to +y meets neither.
fn pin(radius: f64, from: f64, to: f64, turns: &[([f64; 3], f64)]) -> Brep {
    let mut pin = create_cylinder([0.0, 0.0, from], radius, to - from).unwrap();
    for &(axis, angle_deg) in turns {
        pin.rotate([0.0, 0.0, 0.0], axis, angle_deg).unwrap();
    }
    pin
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

/// A ball with a post on its side: a sphere's face with a hole that neither its seam nor a pole comes to.
fn ball_with_a_post() -> Brep {
    boolean_union(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), pin(3.0, 0.0, 16.0, &[(X, -90.0)])).unwrap()
}

/// The post away from the seam: the middle of SMLib's domain of the ball lies in the hole.
fn ball_with_a_post_behind() -> Brep {
    boolean_union(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), pin(3.0, 0.0, 16.0, &[(Y, -90.0)])).unwrap()
}

fn ball_with_a_post_turned() -> Brep {
    let mut body = ball_with_a_post();
    body.rotate([1.0, 2.0, 3.0], [0.3, -0.5, 0.8], 37.0).unwrap();
    body
}

/// Posts both ways along x, y and z: two on the poles, one across the seam.
fn ball_with_six_posts() -> Brep {
    let ways: [&[([f64; 3], f64)]; 6] = [&[], &[(X, 180.0)], &[(X, 90.0)], &[(X, -90.0)], &[(Y, 90.0)], &[(Y, -90.0)]];
    ways.iter().fold(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), |body, turns| boolean_union(body, pin(3.0, 5.0, 14.0, turns)).unwrap())
}

/// A post across the seam, which is cut in two, and one beside it: of the two holes neither is the other's outer loop.
fn ball_with_a_post_across_its_seam_and_one_beside() -> Brep {
    let body = boolean_union(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), pin(3.0, 0.0, 16.0, &[(Y, 90.0)])).unwrap();
    boolean_union(body, pin(3.0, 0.0, 16.0, &[(X, 90.0)])).unwrap()
}

/// A post whose rim comes to the seam at one point.
fn ball_with_a_post_touching_its_seam() -> Brep {
    let beside = (3.0_f64 / 10.0).asin().to_degrees();
    boolean_union(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), pin(3.0, 0.0, 16.0, &[(Y, 90.0), (Z, beside)])).unwrap()
}

/// A blind hole from the side that stops short of the middle.
fn ball_drilled_from_the_side() -> Brep {
    boolean_difference(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), pin(3.0, 4.0, 12.0, &[(X, -90.0)])).unwrap()
}

/// A hole too small for a direction the sphere is usually seen from to fall into, off the seam and on it.
fn ball_with_a_small_hole(turns: &[([f64; 3], f64)]) -> Brep {
    boolean_difference(create_sphere([0.0, 0.0, 0.0], 25.0).unwrap(), pin(0.5, 22.0, 28.0, turns)).unwrap()
}

/// A square one, whose sides lie off it: only all of them together have their middle in the hole.
fn ball_with_a_small_square_hole() -> Brep {
    let mut drill = create_box([-0.4, -0.4, 22.0], 0.8, 0.8, 6.0).unwrap();
    drill.rotate([0.0, 0.0, 0.0], X, -67.0).unwrap();
    drill.rotate([0.0, 0.0, 0.0], Z, 20.0).unwrap();
    boolean_difference(create_sphere([0.0, 0.0, 0.0], 25.0).unwrap(), drill).unwrap()
}

/// Two small holes on the seam, which SMLib joins to one loop by the seam between them.
fn ball_with_two_small_holes_on_its_seam() -> Brep {
    boolean_difference(ball_with_a_small_hole(&[(Y, 70.0)]), pin(0.5, 22.0, 28.0, &[(Y, 110.0)])).unwrap()
}

/// A ball-shaped cavity in a box, open through a narrower drill: the sphere seen from inside.
fn hollow_ball_in_a_box() -> Brep {
    let cavity = boolean_union(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), pin(4.0, 0.0, 20.0, &[(X, -90.0)])).unwrap();
    boolean_difference(create_box([-15.0, -15.0, -15.0], 30.0, 30.0, 30.0).unwrap(), cavity).unwrap()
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
    assert_faithful_but_for_slivers(name, body, chord, angle_deg, relative, 0.0);
}

/// As `assert_faithful`, but a triangle lower than `lowest` may be wound against its normals: across
/// a cusp they point to opposite sides, and what is left of the triangle to neither.
fn assert_faithful_but_for_slivers(name: &str, body: &Brep, chord: f64, angle_deg: f64, relative: f64, lowest: f64) {
    let mesh = body.tessellate_by_mesher(&quality(chord, angle_deg)).unwrap_or_else(|| panic!("{name}: the mesher left it to SMLib at {chord} mm, {angle_deg}°"));
    assert_mesh_faithful(name, body, &mesh, &vec![chord; body.face_count()], &vec![relative; body.face_count()], lowest);
}

/// As `assert_faithful_but_for_slivers` for a mesh whose faces have a chord each, and a share that their area may be
/// off; the volume may be off by the largest of these.
fn assert_mesh_faithful(name: &str, body: &Brep, mesh: &Mesh, chords: &[f64], relative: &[f64], lowest: f64) {
    let (points, normals, stream, face_ids) = (mesh.points(), mesh.normals(), mesh.stream(), mesh.face_ids());
    let point = |index: i32| {
        let at = 3 * index as usize;
        [points[at] as f64, points[at + 1] as f64, points[at + 2] as f64]
    };
    // by its place: a file of triangles tells two points at the same one not apart
    let place = |index: i32| [0, 1, 2].map(|axis| points[3 * index as usize + axis].to_bits());
    let faces = body.faces();
    let mut areas = vec![0.0; faces.len()];
    let mut uses = std::collections::HashMap::new();
    let mut volume = 0.0;
    for (triangle, corners) in stream.chunks(4).enumerate() {
        assert_eq!(corners[0], 3, "{name}: a polygon that is no triangle");
        let [a, b, c] = [point(corners[1]), point(corners[2]), point(corners[3])];
        for (from, to) in [(corners[1], corners[2]), (corners[2], corners[3]), (corners[3], corners[1])].map(|(from, to)| (place(from), place(to))) {
            *uses.entry((from.min(to), from.max(to))).or_insert(0) += 1;
        }
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let wound = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        areas[face_ids[triangle] as usize] += 0.5 * (wound[0] * wound[0] + wound[1] * wound[1] + wound[2] * wound[2]).sqrt();
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let along_normals: f64 = (0..3).map(|corner| (0..3).map(|axis| normals[9 * triangle + 3 * corner + axis] as f64 * wound[axis]).sum::<f64>()).sum();
        let squared = |side: [f64; 3]| side[0] * side[0] + side[1] * side[1] + side[2] * side[2];
        let longest = squared(u).max(squared(v)).max(squared([v[0] - u[0], v[1] - u[1], v[2] - u[2]])).sqrt();
        assert!(along_normals > 0.0 || squared(wound).sqrt() < lowest * longest, "{name}: triangle {triangle} wound against its normals");
        let centre = [0, 1, 2].map(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
        let off = body.closest_point(centre).unwrap().1;
        assert!(off <= chords[face_ids[triangle] as usize] * 1.01, "{name}: triangle {triangle} {off} off the body");
    }
    assert!(uses.values().all(|&count| count == 2), "{name}: the mesh is open");
    let exact = body.volume(1e-6).unwrap();
    assert!((volume - exact).abs() <= relative.iter().fold(0.0, |most: f64, share| most.max(*share)) * exact, "{name}: mesh volume {volume} against {exact}");
    for (index, face) in faces.iter().enumerate() {
        let exact = face.area(1e-6).unwrap();
        assert!((areas[index] - exact).abs() <= relative[index] * exact, "{name}: face {index} meshed as {} against {exact}", areas[index]);
    }
}

/// A prism over a curve with a cusp, x = 3t - 6t^2 + 4t^3 and y = 3t - 3t^2 from t = `from` to 1 = x,
/// and straight back over (0.2, 0), `size` times as large, and its volume: by the area under the
/// curve, the integral of y dx = 9(t - 5t^2 + 8t^3 - 4t^4) dt, and the triangle left of it. At
/// t = 0.5 the curve comes to a stop and turns round: however short a piece with the cusp in it, its
/// tangent and the face's normal turn by half a turn.
fn cusped_prism(from: f64, size: f64, height: f64) -> (Brep, f64) {
    // the control point for three parameters (the curve's polar form), the curve's own being
    // (0, 0), (1, 1), (0, 1), (1, 0)
    let control = |parameters: [f64; 3]| {
        let mut points = vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0]];
        for t in parameters {
            points = points.windows(2).map(|pair| [0, 1].map(|axis| (1.0 - t) * pair[0][axis] + t * pair[1][axis])).collect();
        }
        [size * points[0][0], size * points[0][1], 0.0]
    };
    let points = [control([from; 3]), control([from, from, 1.0]), control([from, 1.0, 1.0]), control([1.0; 3])];
    let curve = create_canonical_curve(&points, &[0.0, 1.0], &[4, 4], None, 3).unwrap();
    let corner = [0.2 * size, 0.0, 0.0];
    let outline = [curve, create_line_segment(points[3], corner).unwrap(), create_line_segment(corner, points[0]).unwrap()];
    let body = linear_sweep(&outline, [0.0, 0.0, 1.0], height, true).unwrap();
    let under = |t: f64| 4.5 * t.powi(2) - 15.0 * t.powi(3) + 18.0 * t.powi(4) - 7.2 * t.powi(5);
    let (x, y) = (3.0 * from - 6.0 * from.powi(2) + 4.0 * from.powi(3), 3.0 * from - 3.0 * from.powi(2));
    (body, (under(1.0) - under(from) + 0.5 * (x - 0.2) * y) * size * size * height)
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
        ("ball with a post", ball_with_a_post()),
        ("ball with a post behind", ball_with_a_post_behind()),
        ("ball with a post, turned", ball_with_a_post_turned()),
        ("ball with six posts", ball_with_six_posts()),
        ("ball with a post across its seam and one beside", ball_with_a_post_across_its_seam_and_one_beside()),
        ("ball with a post touching its seam", ball_with_a_post_touching_its_seam()),
        ("ball drilled from the side", ball_drilled_from_the_side()),
        ("ball with a small hole", ball_with_a_small_hole(&[(X, -67.0), (Z, 20.0)])),
        ("ball with a small hole on its seam", ball_with_a_small_hole(&[(Y, 70.0)])),
        ("ball with a small square hole", ball_with_a_small_square_hole()),
        ("ball with two small holes on its seam", ball_with_two_small_holes_on_its_seam()),
        ("hollow ball in a box", hollow_ball_in_a_box()),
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

/// An edge with a cusp was halved down to samples that fell together, and the faces beside it went to
/// SMLib. With the cusp almost at its end the edge turns back within a fraction of the chord, and
/// its samples' parameters were looked for on the wrong side of it.
#[test]
fn meshes_a_face_along_a_cusp() {
    thread::start();
    for from in [0.1, 0.48, 0.495] {
        let (mut body, exact) = cusped_prism(from, 20.0, 5.0);
        // away from the origin, where points of the mesh (f32) have to lie further apart
        body.translate([120.0, 110.0, 0.0]).unwrap();
        assert!((body.volume(1e-6).unwrap() - exact).abs() < 1e-4 * exact, "from {from}: {:?} against {exact}", body.volume(1e-6));
        for (chord, angle_deg) in [(0.05, 10.0), (0.02, 6.0), (0.01, 5.0)] {
            // lower than this the sides of a triangle are rounding: f32 steps by 8e-6 there
            let lowest = f64::max(1e-3 * chord, 6e-5);
            assert_faithful_but_for_slivers(&format!("from {from}"), &body, chord, angle_deg, 0.02, lowest);
        }
    }
    thread::bury();
}

/// A wall over a free curve bends more towards one end of a stretch than towards the other, and its
/// parameters lie unevenly. The mesher held an edge against its chord in the middle of a stretch alone, and
/// a triangle against a point of the wall that was not the nearest: beside such a stretch it went on adding
/// points, until they fell together as the mesh holds them (f32), or left the body to SMLib.
#[test]
fn meshes_walls_over_uneven_curves() {
    thread::start();
    let closed_by_a_line: [&[[f64; 2]]; 3] = [
        &[[27.9, 1.2], [7.9, 19.7], [-5.2, 8.2], [-24.9, -9.7], [-1.6, -35.4], [19.4, -17.1]],
        &[[24.9, 11.1], [10.5, 17.6], [-3.0, 33.7], [-23.5, 16.8], [-13.4, -2.4], [-8.7, -17.2], [1.4, -8.8], [28.2, -24.0]],
        &[[21.8, 9.3], [-8.4, 20.9], [-8.6, 3.8], [-25.9, -27.8], [20.8, -14.5]],
    ];
    let back_to_the_first: [&[[f64; 2]]; 4] = [
        &[[19.6, 4.6], [5.2, 9.2], [-11.2, 10.1], [-17.3, -3.4], [-1.9, -14.4], [22.1, -26.1], [19.6, 4.6]],
        &[[34.7, 1.9], [15.1, 14.9], [-1.6, 15.8], [-6.5, 6.6], [-8.5, 2.7], [-27.5, -24.8], [-3.5, -17.7], [5.1, -15.5], [12.3, -7.2], [34.7, 1.9]],
        &[[21.4, 2.5], [21.5, 28.3], [-0.4, 10.0], [-8.9, 15.2], [-18.3, -0.3], [-16.1, -15.6], [-3.6, -8.9], [6.1, -13.3], [29.5, -22.7], [21.4, 2.5]],
        &[[21.1, 4.5], [15.2, 16.9], [4.2, 26.9], [-13.2, 21.0], [-8.6, -0.4], [-31.1, -18.8], [-5.4, -17.0], [10.5, -24.0], [23.7, -13.7], [21.1, 4.5]],
    ];
    for points in closed_by_a_line.into_iter().chain(back_to_the_first) {
        let points: Vec<[f64; 3]> = points.iter().map(|&[x, y]| [x, y, 0.0]).collect();
        let (first, last) = (points[0], points[points.len() - 1]);
        let mut outline = vec![create_curve_interp(&points, 1).unwrap()];
        if first != last {
            outline.push(create_line_segment(last, first).unwrap());
        }
        let wall = linear_sweep(&outline, [0.0, 0.0, 1.0], 10.0, true).unwrap();
        for (chord, angle_deg) in [(0.2, 20.0), (0.05, 10.0), (0.02, 6.0), (0.01, 5.0)] {
            assert_faithful(&format!("the wall from {first:?}"), &wall, chord, angle_deg, 0.02);
        }
    }
    thread::bury();
}

/// Single faces of vases that run out to a tip, each closed by itself from behind
/// (tessellation/README.md): the mesher gave them up, or filled the tip with thousands of points.
#[test]
fn meshes_faces_up_to_their_tips() {
    thread::start();
    for (name, most_triangles) in [("cusp", 12_000), ("edge-of-no-length", 2_500), ("at-a-pole", 500), ("hook", 3_000), ("hook-slanted", 7_000)] {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/tessellation/wave-tip-{name}.smb"));
        let body = Brep::read_from_file(path.to_str().unwrap(), false).unwrap();
        for (chord, angle_deg) in [(0.05, 10.0), (0.02, 6.0), (0.01, 5.0)] {
            let triangles = assert_face_and_back_fit(name, &body, chord, angle_deg);
            assert!(triangles <= most_triangles, "{name}: {triangles} triangles at {chord} mm");
        }
        drop(body);
    }
    thread::bury();
}

/// An edge's length, over a hundred straight pieces.
fn length(edge: &Edge) -> f64 {
    let (start, end) = edge.parameter_range().unwrap();
    let points: Vec<[f64; 3]> = (0..=100).map(|step| edge.point_at((start + (end - start) * step as f64 / 100.0).min(end)).unwrap()).collect();
    points.windows(2).map(|pair| (pair[0][0] - pair[1][0]).hypot(pair[0][1] - pair[1][1]).hypot(pair[0][2] - pair[1][2])).sum()
}

/// The two faces' meshes fit each other and the body, and no face meets itself along a side: how
/// many triangles they have. The two may share a side between points of their edges, so a side is
/// counted along each way, not twice in all.
fn assert_face_and_back_fit(name: &str, body: &Brep, chord: f64, angle_deg: f64) -> usize {
    let mesh = body.tessellate_by_mesher(&quality(chord, angle_deg)).unwrap_or_else(|| panic!("{name}: the mesher left it to SMLib at {chord} mm, {angle_deg}°"));
    let (points, stream, face_ids) = (mesh.points(), mesh.stream(), mesh.face_ids());
    let point = |index: i32| [0, 1, 2].map(|axis| points[3 * index as usize + axis] as f64);
    let mut ways = std::collections::HashMap::new();
    let mut between = std::collections::HashSet::new();
    let mut areas = [0.0; 2];
    for (corners, &face) in stream.chunks(4).zip(face_ids) {
        let mut sorted = [corners[1], corners[2], corners[3]];
        sorted.sort_unstable();
        assert!(between.insert(sorted), "{name}: two triangles lie on each other at {chord} mm");
        for (from, to) in [(corners[1], corners[2]), (corners[2], corners[3]), (corners[3], corners[1])] {
            let of_faces: &mut [[u32; 2]; 2] = ways.entry((from.min(to), from.max(to))).or_default();
            of_faces[face as usize][usize::from(from < to)] += 1;
        }
        let [a, b, c] = [point(corners[1]), point(corners[2]), point(corners[3])];
        let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        areas[face as usize] += 0.5 * (u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]).hypot(u[0] * v[1] - u[1] * v[0]);
        let off = body.closest_point([0, 1, 2].map(|axis| (a[axis] + b[axis] + c[axis]) / 3.0)).unwrap().1;
        assert!(off <= chord * 1.01, "{name}: a triangle {off} off the face at {chord} mm");
    }
    assert!(ways.values().all(|[front, back]| front[0] + back[0] == front[1] + back[1]), "{name}: the mesh is open at {chord} mm");
    assert!(ways.values().flatten().all(|ways| ways[0] <= 1 && ways[1] <= 1), "{name}: a face meets itself at {chord} mm");
    for (area, face) in areas.into_iter().zip(body.faces()) {
        let exact = face.area(1e-6).unwrap();
        // what the chord allows along the face's boundary
        let boundary: f64 = face.edges().iter().map(length).sum();
        assert!((area - exact).abs() <= chord * boundary, "{name}: meshed as {area} against {exact} at {chord} mm");
    }
    face_ids.len()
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
    // the same on a sphere, where what is outside depends on where it is seen from: a hole in a dome's side moved under
    // its rim
    let dome = boolean_difference(create_sphere([0.0, 0.0, 0.0], 10.0).unwrap(), create_box([-12.0, -12.0, -12.0], 24.0, 24.0, 12.0).unwrap()).unwrap();
    let mut drill = pin(2.0, 4.0, 14.0, &[(X, -90.0)]);
    drill.translate([0.0, 0.0, 5.0]).unwrap();
    let mut sunk = boolean_difference(dome, drill).unwrap();
    // the drill hole's wall and end
    let is_of_the_hole = |face: &Face| !matches!(face.surface().analytic(), Some(Analytic::Sphere { .. })) && face.vertices().iter().all(|vertex| vertex.point().is_ok_and(|[_, _, z]| z > 0.5));
    let hole: Vec<FaceHandle> = sunk.faces().iter().filter(|face| is_of_the_hole(face)).map(|face| face.handle()).collect();
    sunk.replace_faces(&hole, 0.0, [0.0, 0.0, -7.5]).unwrap();
    assert!(sunk.tessellate_by_mesher(&quality(0.01, 15.0)).is_none());
    // either way, tessellate gives a mesh
    assert!(!cylinder.tessellate(&quality(0.01, 15.0)).unwrap().stream().is_empty());
    drop((cylinder, moved, sunk));
    thread::bury();
}

/// A plate drilled at these places by holes of radius 2, their rims at the top rounded by 0.5, turned as a
/// whole about an axis that is none of its own.
fn perforated_plate(holes: &[[f64; 2]], turned_deg: f64) -> Brep {
    let mut body = create_box([0.0, 0.0, 0.0], 60.0, 40.0, 5.0).unwrap();
    for &[x, y] in holes {
        body = boolean_difference(body, create_cylinder([x, y, -1.0], 2.0, 7.0).unwrap()).unwrap();
    }
    let near_a_hole = |point: [f64; 3]| holes.iter().any(|&[x, y]| (point[0] - x).hypot(point[1] - y) < 2.01);
    let rims = edges_where(&body, |start, end| start[2] > 4.99 && end[2] > 4.99 && near_a_hole(start) && near_a_hole(end));
    body.fillet_edges(&rims, 0.5, CrossSection::Circular, 1, 1.0).unwrap();
    body.rotate([3.0, -7.0, 2.0], [1.0, 2.0, 3.0], turned_deg).unwrap();
    body
}

/// Equal holes are triangulated once, wherever they lie and however the body is turned, and the mesh is no
/// less right for it.
#[test]
fn triangulates_equal_faces_once() {
    use std::f64::consts::PI;
    let holes: Vec<[f64; 2]> = (0..12).map(|index| [7.0 + 14.3 * f64::from(index % 4), 7.1 + 12.9 * f64::from(index / 4)]).collect();
    // what a rounded rim takes: its section by the way of its centroid round the hole
    let section = (1.0 - PI / 4.0) * 0.25;
    let centroid = 0.5 * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
    let volume = 60.0 * 40.0 * 5.0 - 12.0 * (PI * 4.0 * 5.0 + section * 2.0 * PI * (2.0 + centroid));
    for turned_deg in [0.0, 31.0] {
        let body = perforated_plate(&holes, turned_deg);
        assert!((body.volume(1e-9).unwrap() - volume).abs() < 1e-6 * volume);
        for (chord, angle_deg, relative) in [(0.05, 15.0, 1e-2), (0.002, 3.0, 1e-3)] {
            assert_faithful("a perforated plate", &body, chord, angle_deg, relative);
            let mesh = body.tessellate_by_mesher(&quality(chord, angle_deg)).unwrap();
            // of the 30 faces the top, the bottom, four sides, a wall and a rim at the most
            let worked_out = body.face_count() - mesh.repeated_faces();
            assert!((4..=8).contains(&worked_out), "{worked_out} of {} faces at {turned_deg} degrees", body.face_count());
        }
    }
}

/// One of twelve equal holes is asked for finely: it is as fine as in a mesh that is so all over, the others are not,
/// and none takes over the triangles of one with another chord.
#[test]
fn meshes_each_face_to_a_chord_of_its_own() {
    let holes: Vec<[f64; 2]> = (0..12).map(|index| [7.0 + 14.3 * f64::from(index % 4), 7.1 + 12.9 * f64::from(index / 4)]).collect();
    let body = perforated_plate(&holes, 0.0);
    let (fine, coarse) = (0.0005, 0.05);
    let is_of_first_hole = |face: &Face| !face.surface().is_planar() && face.vertices().iter().all(|vertex| vertex.point().is_ok_and(|[x, y, _]| (x - holes[0][0]).hypot(y - holes[0][1]) < 2.6));
    let of_first_hole: Vec<bool> = body.faces().iter().map(is_of_first_hole).collect();
    let choose = |first: f64, others: f64| -> Vec<f64> { of_first_hole.iter().map(|&is_first| if is_first { first } else { others }).collect() };
    let mesh = body.tessellate_by_face(&quality(fine, 30.0), &choose(fine, coarse)).unwrap();
    assert_mesh_faithful("a plate with one fine hole", &body, &mesh, &choose(fine, coarse), &choose(1e-3, 3e-2), 0.0);

    let fine_all_over = body.tessellate_by_mesher(&quality(fine, 30.0)).unwrap();
    let count = |mesh: &Mesh, of_first: bool| mesh.face_ids().iter().filter(|&&face| of_first_hole[face as usize] == of_first).count();
    assert_eq!(count(&mesh, true), count(&fine_all_over, true));
    assert!(4 * count(&mesh, false) < count(&fine_all_over, false), "{} of {}", count(&mesh, false), count(&fine_all_over, false));
}

/// A ring with a wall thinner than its coarse chords: where the outer rim runs across the inner one, the ring is meshed
/// as finely as it was asked for all over, and by this crate's mesher as ever.
#[test]
fn meshes_evenly_where_coarse_faces_cross() {
    let turns = [0.0, 156.0, 180.0, 336.0, 360.0];
    let rim: Vec<_> = turns.windows(2).map(|ends| create_arc([0.0; 3], 40.0, ends[0], ends[1]).unwrap()).collect();
    let disc = taper_extrude(&rim, 10.0, 0.0, 3, false).unwrap();
    let ring = boolean_difference(disc, create_cylinder([0.0, 0.0, -1.0], 39.5, 12.0).unwrap()).unwrap();
    let mesh = ring.tessellate_by_face(&quality(0.03, 20.0), &vec![0.6; ring.face_count()]).unwrap();
    let even = ring.tessellate_by_mesher(&quality(0.03, 20.0)).unwrap();
    assert_eq!(mesh.points(), even.points());
    assert_eq!(mesh.stream(), even.stream());
}

/// A ball with a post, its end rounded: the ball and the post's side, which meet, are asked for finely, the rounding
/// and the end are not.
#[test]
fn meshes_a_ball_with_a_post_to_chords_of_its_own() {
    let mut body = ball_with_a_post();
    let end = edges_where(&body, |start, end| start[1] > 15.9 && end[1] > 15.9);
    body.fillet_edges(&end, 1.0, CrossSection::Circular, 1, 1.0).unwrap();
    let (fine, coarse) = (0.005, 0.1);
    // the ball and the post's side come to the junction
    let is_beside_the_junction = |face: &Face| face.vertices().iter().any(|vertex| vertex.point().is_ok_and(|[x, y, z]| (x.hypot(z) - 3.0).abs() < 1e-3 && (y - 91.0_f64.sqrt()).abs() < 1e-3));
    let beside: Vec<bool> = body.faces().iter().map(is_beside_the_junction).collect();
    assert_eq!(beside.iter().filter(|&&is_beside| is_beside).count(), 2);
    let choose = |near: f64, others: f64| -> Vec<f64> { beside.iter().map(|&is_beside| if is_beside { near } else { others }).collect() };
    let mesh = body.tessellate_by_face(&quality(fine, 30.0), &choose(fine, coarse)).unwrap();
    assert_mesh_faithful("a ball with a post", &body, &mesh, &choose(fine, coarse), &choose(2e-2, 5e-2), 0.0);

    let fine_all_over = body.tessellate_by_mesher(&quality(fine, 30.0)).expect("the mesher left it to SMLib");
    let count = |mesh: &Mesh| mesh.face_ids().iter().filter(|&&face| !beside[face as usize]).count();
    assert!(2 * count(&mesh) < count(&fine_all_over), "{} of {}", count(&mesh), count(&fine_all_over));
}

/// A chord for each face, no more and no less.
#[test]
fn refuses_chords_that_are_not_one_for_each_face() {
    let body = create_box([0.0, 0.0, 0.0], 3.0, 2.0, 1.0).unwrap();
    assert!(body.tessellate_by_face(&quality(0.01, 15.0), &[0.01; 5]).is_err());
}

/// Holes that differ by a hair are not taken for each other: each point lies on its own hole.
#[test]
fn keeps_nearly_equal_faces_apart() {
    let mut body = create_box([0.0, 0.0, 0.0], 60.0, 20.0, 5.0).unwrap();
    let holes = [(10.0, 3.0), (25.0, 3.0 + 1e-6), (40.0, 3.0 - 1e-6)];
    for (x, radius) in holes {
        body = boolean_difference(body, create_cylinder([x, 9.0, -1.0], radius, 7.0).unwrap()).unwrap();
    }
    assert_faithful("three holes", &body, 0.01, 5.0, 1e-3);
    let mesh = body.tessellate_by_mesher(&quality(0.01, 5.0)).unwrap();
    let walls = body.faces().iter().filter(|face| !face.surface().is_planar()).count();
    assert_eq!(walls, 3);
    // the two long sides, and the two short ones, can be one
    assert!(mesh.repeated_faces() <= 2, "{}", mesh.repeated_faces());
}

/// SMLib runs through each arc of a union from 0 to 1: those of one circle differ in nothing but where they lie.
#[test]
fn tells_arcs_of_one_circle_apart() {
    let (radius, half_width) = (5.0_f64, 1.0_f64);
    let slab = create_box([-9.0, -half_width, 0.0], 18.0, 2.0 * half_width, 4.0).unwrap();
    let body = boolean_union(slab, create_cylinder([0.0, 0.0, 0.0], radius, 8.0).unwrap()).unwrap();
    // the part of the disc that the slab runs through
    let shared = 2.0 * (half_width * (radius.powi(2) - half_width.powi(2)).sqrt() + radius.powi(2) * (half_width / radius).asin());
    let volume = std::f64::consts::PI * radius.powi(2) * 8.0 + (18.0 * 2.0 * half_width - shared) * 4.0;
    assert!((body.volume(1e-9).unwrap() - volume).abs() < 1e-6 * volume);
    for (chord, angle_deg, relative) in [(0.05, 15.0, 2e-2), (0.002, 3.0, 1e-3)] {
        assert_faithful("a post through a slab", &body, chord, angle_deg, relative);
    }
}

/// The points round a flat face do not count against what it may be given inside: 256 holes, each asked for so
/// finely that it has 1,024 points, 262,144 together.
#[test]
fn meshes_a_flat_face_with_many_points_around() {
    let (radius, height) = (1.0, 5.0);
    let mut body = create_box([0.0, 0.0, 0.0], 60.0, 60.0, height).unwrap();
    for hole in 0..256 {
        let [x, y] = [hole % 16, hole / 16].map(|place| 1.875 + 3.75 * f64::from(place));
        body = boolean_difference(body, create_cylinder([x, y, -1.0], radius, height + 2.0).unwrap()).unwrap();
    }
    let mesh = body.tessellate_by_mesher(&quality(0.01, 0.4)).unwrap();
    // the two rims of each hole, and the corners of the box
    assert_eq!(mesh.points().len() / 3, 2 * 262_144 + 8);
    let points = mesh.points().as_chunks::<3>().0;
    let mut volume = 0.0;
    for corners in mesh.stream().as_chunks::<4>().0 {
        let [a, b, c] = [1, 2, 3].map(|corner| points[corners[corner] as usize].map(f64::from));
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
    }
    let by_hand = (3600.0 - 256.0 * std::f64::consts::PI * radius * radius) * height;
    assert!((volume - by_hand).abs() < 1e-5 * by_hand, "{volume} against {by_hand}");
}

/// A ring 2.4 m across to 0.005 mm would need 480,000 points: SMLib's tessellator takes more than 5 GB for it.
#[test]
fn refuses_a_face_with_too_many_points() {
    let ring = create_torus([0.0; 3], 1000.0, 200.0).unwrap();
    let refused = ring.tessellate(&quality(0.005, 2.0)).err().expect("an error");
    assert!(refused.to_string().contains("points"), "{refused}");
    assert!(ring.tessellate(&quality(0.02, 2.0)).is_ok());
}

/// The twisted flutes as a vase, hollowed to walls of 2 mm and open at the top: 77 faces, all but three free-form.
fn flutes_vase() -> Brep {
    let solid = twisted_flutes(37, 45.0);
    let top = solid.faces().iter().find(|face| face.surface().is_planar() && face.bounding_box(true).unwrap().0[2] > 59.0).unwrap().handle();
    solid.shell(-2.0, true, true, true, &[top]).unwrap()
}

/// The vase with a hole of radius 6 through one side for each turn and height.
fn cut_vase(cuts: &[(f64, f64)]) -> Brep {
    cuts.iter().fold(flutes_vase(), |body, &(turn_deg, height)| {
        let mut drill = pin(6.0, 8.0, 32.0, &[(Y, 90.0), (Z, turn_deg)]);
        drill.translate([0.0, 0.0, height]).unwrap();
        boolean_difference(body, drill).unwrap()
    })
}

/// Meshes the body with the memory and without one, and holds that both are the same to the last bit.
fn assert_same_with_memory(name: &str, body: &Brep, quality: &Tessellation, memory: &mut MeshMemory) -> Mesh {
    let without = body.tessellate_by_mesher(quality).unwrap_or_else(|| panic!("{name}: the mesher left it to SMLib"));
    let with = body.tessellate_with(quality, memory).unwrap();
    let bits = |values: &[f32]| values.iter().map(|value| value.to_bits()).collect::<Vec<_>>();
    assert!(bits(with.points()) == bits(without.points()), "{name}: other points with a memory, at {quality:?}");
    assert!(bits(with.normals()) == bits(without.normals()), "{name}: other normals with a memory, at {quality:?}");
    assert!(with.stream() == without.stream(), "{name}: other triangles with a memory, at {quality:?}");
    assert!(with.face_ids() == without.face_ids(), "{name}: other faces with a memory, at {quality:?}");
    assert_eq!(with.repeated_faces(), without.repeated_faces(), "{name}: at {quality:?}");
    with
}

/// Each body of a row is meshed with one memory that goes through all of them, at two qualities in turn: at least so
/// many of its faces are taken from the memory, and the mesh is the same as without it.
fn assert_row_remembers(bodies: &[(&str, Brep, usize)]) {
    let mut memory = MeshMemory::with_limit(256 << 20);
    for (name, body, least_remembered) in bodies {
        for (chord, angle_deg) in [(0.05, 15.0), (0.01, 6.0)] {
            let mesh = assert_same_with_memory(name, body, &quality(chord, angle_deg), &mut memory);
            assert!(mesh.remembered_faces() >= *least_remembered, "{name}: {} faces remembered at {chord} mm, not {least_remembered}", mesh.remembered_faces());
        }
    }
}

/// A cut through one side of a vase changes the faces it goes through: the others are taken from the memory, all of
/// those that are the same to the bit before and after it.
#[test]
fn remembers_the_faces_of_a_vase_that_a_cut_leaves() {
    thread::start();
    let (first, second) = ((0.0, 30.0), (130.0, 40.0));
    let bodies = [
        ("the vase", cut_vase(&[]), 0),
        // of 85 faces
        ("one cut", cut_vase(&[first]), 66),
        // of 93
        ("two cuts", cut_vase(&[first, second]), 74),
        // of 84
        ("the first cut higher", cut_vase(&[(0.0, 32.0)]), 66),
        ("the first cut again", cut_vase(&[first]), 85),
    ];
    assert_eq!(bodies.each_ref().map(|(_, body, _)| body.face_count()), [77, 85, 93, 84, 85]);
    assert_row_remembers(&bodies);
    drop(bodies);
    thread::bury();
}

/// The same for planes, rounds and balls, where the faces that are equal within one body are worked out once as
/// before, and taken from the memory only for the first of them.
#[test]
fn remembers_the_faces_of_drilled_plates_and_balls() {
    thread::start();
    let holes: Vec<[f64; 2]> = (0..30).map(|index| [5.0 + 10.0 * f64::from(index % 6), 4.0 + 8.0 * f64::from(index / 6)]).collect();
    let more_holes: Vec<[f64; 2]> = holes.iter().copied().chain([[10.0, 8.0]]).collect();
    let drilled = || boolean_difference(ball_with_a_post(), pin(2.0, 0.0, 14.0, &[(Y, 90.0)])).unwrap();
    let bodies = [
        ("a plate with 30 holes", perforated_plate(&holes, 0.0), 0),
        ("a ball with a post", ball_with_a_post(), 0),
        // the top and the bottom change; a long side, a short one (the others are equal to them), a wall and a rim
        ("one more hole in the plate", perforated_plate(&more_holes, 0.0), 4),
        // the ball changes, the post's side and end stay
        ("one more hole in the ball", drilled(), 2),
        // all six of its faces that are not equal to another one of them
        ("the first plate again", perforated_plate(&holes, 0.0), 6),
    ];
    assert_row_remembers(&bodies);
    drop(bodies);
    thread::bury();
}

/// What is equal but lies elsewhere, or is a hair larger, is not taken.
#[test]
fn takes_no_face_that_is_not_equal_to_the_bit() {
    thread::start();
    let holes: Vec<[f64; 2]> = (0..6).map(|index| [7.0 + 14.3 * f64::from(index % 3), 7.1 + 12.9 * f64::from(index / 3)]).collect();
    for (name, body) in [("a vase", cut_vase(&[(0.0, 30.0)])), ("a plate", perforated_plate(&holes, 31.0))] {
        let asked = quality(0.01, 6.0);
        let mut memory = MeshMemory::with_limit(256 << 20);
        assert_same_with_memory(name, &body, &asked, &mut memory);
        let copy = assert_same_with_memory(name, &body.copy().unwrap(), &asked, &mut memory);
        assert_eq!(copy.remembered_faces() + copy.repeated_faces(), body.face_count(), "{name}: a copy");

        let mut moved = body.copy().unwrap();
        moved.translate([0.25, 0.5, 0.125]).unwrap();
        let mesh = assert_same_with_memory(name, &moved, &asked, &mut memory);
        assert_eq!(mesh.remembered_faces(), 0, "{name}, moved");

        let mut larger = body.copy().unwrap();
        larger.scale([1.0 + 1e-12; 3]).unwrap();
        let mesh = assert_same_with_memory(name, &larger, &asked, &mut memory);
        assert_eq!(mesh.remembered_faces(), 0, "{name}, a hair larger");
    }
    thread::bury();
}

/// Every limit of the mesh is part of what is remembered: here only the angle along the edges differs, which changes
/// no step across a face.
#[test]
fn remembers_nothing_across_another_curve_angle() {
    thread::start();
    let holes: Vec<[f64; 2]> = (0..6).map(|index| [7.0 + 14.3 * f64::from(index % 3), 7.1 + 12.9 * f64::from(index / 3)]).collect();
    let body = perforated_plate(&holes, 0.0);
    let mut memory = MeshMemory::with_limit(256 << 20);
    for curve_angle_deg in [25.0, 3.0, 25.0] {
        assert_same_with_memory("a plate", &body, &Tessellation { curve_angle_deg, ..quality(0.5, 25.0) }, &mut memory);
    }
    drop(body);
    thread::bury();
}

/// A box with a hole, `size` mm long, so that no two sizes share a face.
fn drilled_box(size: f64) -> Brep {
    boolean_difference(create_box([0.0; 3], size, size, 5.0).unwrap(), create_cylinder([0.4 * size, 0.5 * size, -1.0], 0.1 * size, 7.0).unwrap()).unwrap()
}

#[test]
fn holds_no_more_than_its_limit() {
    thread::start();
    let asked = quality(0.02, 10.0);
    // a free-form surface (whose bits several keys share) and exact shapes, each body another size
    let mut memory = MeshMemory::with_limit(60_000);
    let mut most_held = 0;
    for size in 0..50 {
        let mut loft = lofted();
        loft.scale([1.0 + 0.01 * f64::from(size); 3]).unwrap();
        for body in [loft, drilled_box(20.0 + f64::from(size))] {
            assert_same_with_memory("one of a hundred", &body, &asked, &mut memory);
            assert!(memory.held_bytes() <= 60_000, "{} bytes held", memory.held_bytes());
            most_held = most_held.max(memory.held_bytes());
        }
    }
    assert!(most_held > 30_000, "{most_held} bytes held at the most");

    // a body that alone needs more than the limit
    let vase = cut_vase(&[(0.0, 30.0)]);
    for _ in 0..2 {
        assert_same_with_memory("a large body", &vase, &asked, &mut memory);
        assert!(memory.held_bytes() <= 60_000, "{} bytes held", memory.held_bytes());
    }
    memory.clear();
    assert_eq!(memory.held_bytes(), 0);

    let mut nothing = MeshMemory::with_limit(0);
    for _ in 0..2 {
        let mesh = assert_same_with_memory("no memory", &vase, &asked, &mut nothing);
        assert_eq!((mesh.remembered_faces(), nothing.held_bytes()), (0, 0));
    }
    drop(vase);
    thread::bury();
}

/// What was not used for the longest time goes first.
#[test]
fn lets_go_of_what_it_used_longest_ago() {
    thread::start();
    let asked = quality(0.02, 10.0);
    let [first, second, third] = [20.0, 21.0, 22.0].map(drilled_box);
    let mut roomy = MeshMemory::with_limit(1 << 20);
    assert_same_with_memory("the first", &first, &asked, &mut roomy);
    assert_same_with_memory("the second", &second, &asked, &mut roomy);
    // room for two bodies, not for three
    let mut memory = MeshMemory::with_limit(roomy.held_bytes() * 11 / 10);
    let mut remembered = |body: &Brep| assert_same_with_memory("a box", body, &asked, &mut memory).remembered_faces();
    remembered(&first);
    remembered(&second);
    let all_of_one = remembered(&first);
    assert!(all_of_one > 0);
    remembered(&third);
    assert_eq!(remembered(&first), all_of_one, "used last but one");
    assert!(remembered(&second) < all_of_one, "used longest ago");
    drop((first, second, third));
    thread::bury();
}

/// A body left to SMLib leaves nothing behind, though some of its faces were meshed before that showed.
#[test]
fn keeps_nothing_of_a_body_it_leaves_to_smlib() {
    thread::start();
    let plate = create_box([-30.0, -20.0, 0.0], 60.0, 40.0, 10.0).unwrap();
    let mut moved = boolean_difference(plate, create_cylinder([0.0, 0.0, -10.0], 5.0, 30.0).unwrap()).unwrap();
    let hole = moved.faces().iter().find(|face| !face.surface().is_planar()).unwrap().handle();
    moved.replace_faces(&[hole], 0.0, [40.0, 0.0, 0.0]).unwrap();
    let mut memory = MeshMemory::with_limit(1 << 20);
    // SMLib's tessellator, which it is left to, refuses it
    assert!(moved.tessellate_with(&quality(0.01, 15.0), &mut memory).is_err());
    assert_eq!(memory.held_bytes(), 0);
    drop(moved);
    thread::bury();
}

#[test]
fn a_memory_may_go_to_another_thread() {
    fn may_be_sent<Sent: Send>() {}
    may_be_sent::<MeshMemory>();
}

const CHORD: f64 = 0.01;
const WIDEST: f64 = 20.0 * CHORD;

/// What `tessellate_near` is asked for in these tests.
fn nearness(places: Vec<Bounds>) -> Nearness {
    Nearness { places, share: 0.25, margin: 4.0 * CHORD, widest: WIDEST }
}

/// The chord that the law allows at a point of the mesh.
fn allowed_at(nearness: &Nearness, point: [f64; 3]) -> f64 {
    let distance = |(low, high): &Bounds| (0..3).map(|axis| (low[axis] - point[axis]).max(point[axis] - high[axis]).max(0.0).powi(2)).sum::<f64>().sqrt();
    let gap = nearness.places.iter().map(distance).fold(f64::INFINITY, f64::min);
    (nearness.share * (gap - nearness.margin)).clamp(CHORD, nearness.widest)
}

/// The furthest a point of the mesh lies off its face, as a share of what is allowed where it lies. Looked at are
/// the corners of each `every`th triangle, the middles of its sides and three points inside.
fn worst_share(body: &Brep, mesh: &Mesh, every: usize, allowed: impl Fn([f64; 3]) -> f64) -> f64 {
    let faces = body.faces();
    let point = |index: i32| [0, 1, 2].map(|axis| mesh.points()[3 * index as usize + axis] as f64);
    let mut seen = std::collections::HashSet::new();
    let mut worst: f64 = 0.0;
    for (corners, &face) in mesh.stream().chunks(4).zip(mesh.face_ids()).step_by(every) {
        let [a, b, c] = [point(corners[1]), point(corners[2]), point(corners[3])];
        for first in 0..=4 {
            for second in 0..=4 - first {
                let weights = [first, second, 4 - first - second].map(|quarters| quarters as f64 / 4.0);
                let at = [0, 1, 2].map(|axis| weights[0] * a[axis] + weights[1] * b[axis] + weights[2] * c[axis]);
                if seen.insert((face, at.map(f64::to_bits))) {
                    let off = faces[face as usize].closest_point(at).unwrap().1;
                    worst = worst.max(off / allowed(at));
                }
            }
        }
    }
    worst
}

#[test]
fn keeps_the_chord_of_each_place() {
    let around = |middle: [f64; 3], reach: f64| (middle.map(|value| value - reach), middle.map(|value| value + reach));
    // the vase of `flutes_vase` with few flutes: SMLib's closest point on such walls takes long
    let solid = twisted_flutes(7, 45.0);
    let top = solid.faces().iter().find(|face| face.surface().is_planar() && face.bounding_box(true).unwrap().0[2] > 59.0).unwrap().handle();
    let vase = solid.shell(-2.0, true, true, true, &[top]).unwrap();
    let floor = vase.faces().into_iter().find(|face| face.surface().is_planar() && (face.bounding_box(true).unwrap().0[2] - 2.0).abs() < 0.1).unwrap();
    let floor_edges: Vec<Bounds> = floor.edges().iter().map(|edge| edge.bounding_box(true).unwrap()).map(|(low, high)| (low.map(|value| value - 1.0), high.map(|value| value + 1.0))).collect();
    let flutes = twisted_flutes(7, 45.0);
    let wall = flutes.faces().into_iter().find(|face| !face.surface().is_planar()).unwrap();
    let (low, high) = wall.uv_domain();
    let on_the_wall = wall.point_at_uv(0.37 * low[0] + 0.63 * high[0], 0.5 * (low[1] + high[1])).unwrap();
    let cases: [(&str, Brep, Vec<Bounds>); 9] = [
        ("a vase at its floor", vase, floor_edges),
        ("a ball with a post", ball_with_a_post(), vec![around([3.0, 9.5, 0.0], 0.5)]),
        ("a plate at one hole", perforated_plate(&[[10.0, 10.0], [30.0, 20.0], [50.0, 30.0]], 0.0), vec![around([12.0, 10.0, 5.0], 0.5)]),
        ("a torus", create_torus([0.0; 3], 20.0, 5.0).unwrap(), vec![around([25.0, 0.0, 0.0], 1.0)]),
        ("a cylinder at its foot", create_cylinder([0.0; 3], 10.0, 40.0).unwrap(), vec![around([0.0, 10.0, 0.0], 0.5)]),
        // on the cut between the halves of a whole sphere, which refinement does not split
        ("a ball", create_sphere([0.0; 3], 10.0).unwrap(), vec![around([-10.0, 0.0, 0.0], 0.5)]),
        ("flutes at one wall", flutes, vec![around(on_the_wall, 0.5)]),
        ("a dome from outside", dome(), vec![around([0.0, 0.0, 5.3], 0.1)]),
        ("a dome without a place", dome(), Vec::new()),
    ];
    let quality = quality(CHORD, 20.0);
    for (name, body, places) in cases {
        let has_places = !places.is_empty();
        let nearness = nearness(places);
        let near = body.tessellate_near(&quality, &nearness).unwrap();
        let count = body.face_count();
        assert_mesh_faithful(name, &body, &near, &vec![WIDEST; count], &vec![0.1; count], 0.0);
        let even = body.tessellate(&quality).unwrap();
        // a part of the even mesh's triangles tells what it reaches; all of the new one's are looked at
        let reached = worst_share(&body, &even, even.face_ids().len() / 2000 + 1, |_| CHORD);
        let worst = worst_share(&body, &near, 1, |at| allowed_at(&nearness, at));
        println!("{name}: {} triangles, evenly {}; worst {worst:.3} of the allowed, evenly {reached:.3}", near.face_ids().len(), even.face_ids().len());
        assert!(near.face_ids().len() < even.face_ids().len(), "{name}: no coarser anywhere");
        // no further off, for what it is allowed there, than the even mesh of the finest chord is off for its own
        assert!(worst <= reached.max(1.01), "{name}: {worst} of what is allowed, {reached} evenly");
        if !has_places {
            let widest = body.tessellate_by_face(&quality, &vec![WIDEST; count]).unwrap();
            assert!(near.points() == widest.points() && near.stream() == widest.stream(), "{name}: not the widest chord everywhere");
        }
    }
}

/// A ball with a box joined into its side, the edges between them rounded: at each corner of the box SMLib makes a
/// patch with one side shrunk to a point, but not quite.
fn ball_with_a_rounded_box() -> Brep {
    let joined = create_box([-8.0, -33.0, -16.0], 16.0, 18.0, 13.0).unwrap();
    let mut body = boolean_union(create_sphere([0.0; 3], 25.0).unwrap(), joined).unwrap();
    let edges: Vec<EdgeHandle> = body.edges().iter().filter(|edge| edge.faces().iter().filter(|face| face.surface().is_planar()).count() == 1).map(|edge| edge.handle()).collect();
    body.fillet_edges(&edges, 1.5, CrossSection::Circular, 1, 1.0).unwrap();
    body
}

/// The point that a side of a face's domain shrinks to, and the surface's normals a little way inside along that side:
/// those it comes to the point with.
fn pole_of(face: Face) -> Option<([f64; 3], Vec<[f64; 3]>)> {
    if face.surface().is_planar() || face.surface().analytic().is_some() {
        return None;
    }
    let (low, high) = face.surface().uv_domain();
    [(0, low[0], 1.0), (0, high[0], -1.0), (1, low[1], 1.0), (1, high[1], -1.0)].into_iter().find_map(|(axis, end, inward)| {
        let at = |along: u32, share: f64| {
            let mut uv = [end + inward * share * (high[axis] - low[axis]); 2];
            uv[1 - axis] = low[1 - axis] + f64::from(along) / 200.0 * (high[1 - axis] - low[1 - axis]);
            // low + 1.0 * (high - low) can end a last place beyond high, which SMLib refuses
            [0, 1].map(|axis| uv[axis].clamp(low[axis], high[axis]))
        };
        let points: Vec<[f64; 3]> = (0..=200).map(|step| face.surface().evaluate(at(step, 0.0)[0], at(step, 0.0)[1]).unwrap()).collect();
        let is_a_point = points.iter().all(|point| (0..3).all(|axis| (point[axis] - points[0][axis]).abs() < 1e-6));
        is_a_point.then(|| (points[0], (0..=200).map(|step| face.outward_normal_at_uv(at(step, 1e-4)[0], at(step, 1e-4)[1]).unwrap()).collect()))
    })
}

/// The cross product at such a point was taken for the surface's normal there, and it points anywhere: at some chords
/// the mesh looked folded over and the body went to SMLib, at others it had normals a quarter turn off.
#[test]
fn meshes_patches_whose_side_is_nearly_a_point() {
    thread::start();
    let body = ball_with_a_rounded_box();
    for (chord, angle_deg) in [(0.05, 10.0), (0.01, 15.0), (0.005, 5.0), (0.02, 10.0), (0.015, 15.0)] {
        // towards such a point lines on the surface leave side by side, and three points of two of them make a sliver,
        // whose plane says nothing about the surface's: far lower than the chord, here lower than a 25th of it. At the
        // last two chords, such ones that faced the other way once stood far higher
        assert_faithful_but_for_slivers("a ball with a rounded box", &body, chord, angle_deg, 0.02, chord / 25.0);
    }
    let mesh = body.tessellate_by_mesher(&quality(0.005, 5.0)).unwrap();
    let poles: Vec<_> = body.faces().into_iter().map(pole_of).collect();
    let mut looked_at = 0;
    for (corner, &index) in mesh.stream().chunks(4).flat_map(|record| &record[1..]).enumerate() {
        let Some((pole, fan)) = &poles[mesh.face_ids()[corner / 3] as usize] else {
            continue;
        };
        let point = [0, 1, 2].map(|axis| f64::from(mesh.points()[3 * index as usize + axis]));
        if (0..3).all(|axis| (point[axis] - pole[axis]).abs() < 1e-4) {
            let normal = [0, 1, 2].map(|axis| f64::from(mesh.normals()[3 * corner + axis]));
            // the normals are unit ones: within 2 degrees of one of the fan
            let nearest = fan.iter().map(|of_fan| (0..3).map(|axis| normal[axis] * of_fan[axis]).sum::<f64>()).fold(-1.0, f64::max);
            assert!(nearest > 2.0_f64.to_radians().cos(), "a normal at a pole {:.0} degrees off the surface's", nearest.acos().to_degrees());
            looked_at += 1;
        }
    }
    assert!(looked_at >= 4, "{looked_at} corners at the poles");
    drop(body);
    thread::bury();
}
