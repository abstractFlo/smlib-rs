use smlib::*;

/// The lowest point of each face's triangles, by face index.
fn lowest_meshed(body: &Brep) -> Vec<f64> {
    let mesh = body.tessellate(&Tessellation { chord: 0.002, curve_angle_deg: 5.0, surface_angle_deg: 5.0, allow_partial: true, ..Default::default() }).unwrap();
    let (points, stream, faces) = (mesh.points(), mesh.stream(), mesh.face_ids());
    let mut lowest = vec![f64::INFINITY; body.face_count()];
    let (mut position, mut polygon) = (0, 0);
    while position < stream.len() {
        let size = stream[position] as usize;
        for &corner in &stream[position + 1..position + 1 + size] {
            let face = faces[polygon] as usize;
            lowest[face] = lowest[face].min(points[corner as usize * 3 + 2] as f64);
        }
        position += 1 + size;
        polygon += 1;
    }
    lowest
}

/// A block 6 long, 4 deep and 1 high whose underside dips twice half way along its depth: 2 deep
/// at x 1.5, 1 deep at x 4.5.
fn block_with_two_dips() -> Brep {
    let dip = |x: f64, centre: f64| (-((x - centre) / 0.5).powi(2)).exp();
    let mut curves = Vec::new();
    let mut per_profile = Vec::new();
    for y in [0.0, 1.0, 2.0, 3.0, 4.0] {
        let depth = if y == 2.0 { 1.0 } else { 0.0 };
        let underside: Vec<Point> = (0..=24)
            .map(|step| {
                let x = step as f64 * 0.25;
                let z = if step == 0 || step == 24 { 0.0 } else { -depth * (2.0 * dip(x, 1.5) + dip(x, 4.5)) };
                [x, y, z]
            })
            .collect();
        curves.push(create_curve_interp(&underside, 1).unwrap());
        curves.push(create_line_segment([6.0, y, 0.0], [6.0, y, 1.0]).unwrap());
        curves.push(create_line_segment([6.0, y, 1.0], [0.0, y, 1.0]).unwrap());
        curves.push(create_line_segment([0.0, y, 1.0], [0.0, y, 0.0]).unwrap());
        per_profile.push(4);
    }
    skin(&per_profile, &curves, 3, true).unwrap()
}

#[test]
fn a_face_trimmed_off_its_surfaces_lowest_point_still_reaches_its_own() {
    thread::start();
    let block = block_with_two_dips();
    // a pocket from below takes the deep dip away; the underside keeps its surface, dips and all
    let pocket = create_box([-1.0, 1.0, -3.0], 4.0, 2.0, 3.5).unwrap();
    let body = boolean_difference(block, pocket).unwrap();
    let lowest = lowest_meshed(&body);
    let underside = (0..body.face_count()).min_by(|&first, &second| lowest[first].total_cmp(&lowest[second])).unwrap();
    // the shallow dip's bottom, about 1 down, is the underside's lowest point
    assert!(lowest[underside] < -0.9 && lowest[underside] > -1.1, "{}", lowest[underside]);
    let (low, _) = body.faces()[underside].bounding_box(true).unwrap();
    assert!((low[2] - lowest[underside]).abs() < 1e-3, "tight box from {} down, the face to {}", low[2], lowest[underside]);
    let (low, _) = body.bounding_box(true).unwrap();
    assert!((low[2] - lowest[underside]).abs() < 1e-3, "the body's tight box from {} down", low[2]);
}

/// A unit vector turned about `axis` by `degrees` (Rodrigues).
fn turned(vector: Vector, axis: Vector, degrees: f64) -> Vector {
    let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let k = [axis[0] / length, axis[1] / length, axis[2] / length];
    let (sin, cos) = degrees.to_radians().sin_cos();
    let along = k[0] * vector[0] + k[1] * vector[1] + k[2] * vector[2];
    let cross = [k[1] * vector[2] - k[2] * vector[1], k[2] * vector[0] - k[0] * vector[2], k[0] * vector[1] - k[1] * vector[0]];
    [0, 1, 2].map(|index| vector[index] * cos + cross[index] * sin + k[index] * along * (1.0 - cos))
}

/// A body's tight box reaches as far as the body does, never less, and no further than `slack`.
fn assert_box(name: &str, body: &Brep, low: [f64; 3], high: [f64; 3], slack: f64) {
    let (box_low, box_high) = body.bounding_box(true).unwrap();
    for index in 0..3 {
        assert!(box_low[index] <= low[index] + 1e-9 && box_high[index] >= high[index] - 1e-9, "{name}: box {box_low:?} {box_high:?} inside the body's {low:?} {high:?}");
        assert!(box_low[index] >= low[index] - slack && box_high[index] <= high[index] + slack, "{name}: box {box_low:?} {box_high:?} past the body's {low:?} {high:?}");
    }
}

/// A sphere or torus turned off its axis: the solver stopped at the sphere's pole, which it took for
/// the furthest point, and the box came out short (a radius of 62 turned by 11 degrees: 60.86 down).
#[test]
fn a_turned_sphere_and_torus_reach_their_full_extent() {
    thread::start();
    for axis in [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.3, -0.5, 0.8]] {
        for degrees in [0.0, 0.5, 1.0, 5.0, 11.0, 30.0, 45.0, 89.5, 137.0] {
            let mut sphere = create_sphere([0.0; 3], 62.0).unwrap();
            sphere.rotate([0.0; 3], axis, degrees).unwrap();
            assert_box(&format!("sphere turned {degrees} about {axis:?}"), &sphere, [-62.0; 3], [62.0; 3], 1e-6);
            let mut torus = create_torus([0.0; 3], 10.0, 3.0).unwrap();
            torus.rotate([0.0; 3], axis, degrees).unwrap();
            // along each axis the torus reaches its major radius times the sine of the angle
            // between that axis and its own, plus its minor radius
            let own = turned([0.0, 0.0, 1.0], axis, degrees);
            let reach = own.map(|along| 10.0 * (1.0 - along * along).max(0.0).sqrt() + 3.0);
            assert_box(&format!("torus turned {degrees} about {axis:?}"), &torus, reach.map(|value| -value), reach, 1e-6);
        }
    }
}

/// About one turn in four hundred left a sphere's tight box short by up to half a millimetre on a
/// radius of 10, until usd-brep 1.1.0: axes spread evenly over a sphere, each with its own angle.
#[test]
fn a_sphere_turned_any_way_reaches_its_full_extent() {
    thread::start();
    let turns = 1500;
    for turn in 0..turns {
        let up = 1.0 - (2.0 * turn as f64 + 1.0) / turns as f64;
        let (sin, cos) = (turn as f64 * 2.399963229728653).sin_cos();
        let around = (1.0 - up * up).sqrt();
        let axis = [around * cos, around * sin, up];
        let degrees = (turn as f64 * 137.50776405003785) % 360.0;
        let mut sphere = create_sphere([0.0; 3], 10.0).unwrap();
        sphere.rotate([0.0; 3], axis, degrees).unwrap();
        assert_box(&format!("sphere turned {degrees} about {axis:?}"), &sphere, [-10.0; 3], [10.0; 3], 1e-6);
    }
}
