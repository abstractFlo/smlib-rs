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
