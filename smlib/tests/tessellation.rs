// SPDX-License-Identifier: Apache-2.0
//! Meshes that once came out folded or inside out (see tessellation/README.md), each checked
//! against its body: by area, volume, winding and closure.

use smlib::*;
use std::path::PathBuf;

type Point3 = [f64; 3];

fn sub(a: Point3, b: Point3) -> Point3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point3, b: Point3) -> Point3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: Point3, b: Point3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What a mesh says about its body.
struct Measured {
    /// triangle area by face index
    area: Vec<f64>,
    /// area of the triangles whose winding opposes the surface normals the mesh gives at their
    /// corners, by face index
    inverted: Vec<f64>,
    /// signed volume of the triangles as they are wound
    volume: f64,
    /// directed edges without their reverse: 0 for a closed mesh
    open_edges: usize,
    /// centroid and normal (as wound, not unit) of each face's largest triangle
    largest: Vec<Option<(Point3, Point3)>>,
}

fn measure(body: &Brep, mesh: &Mesh) -> Measured {
    let (points, normals, stream, faces) = (mesh.points(), mesh.normals(), mesh.stream(), mesh.face_ids());
    let point = |index: i32| {
        let at = 3 * index as usize;
        [points[at] as f64, points[at + 1] as f64, points[at + 2] as f64]
    };
    let mut measured = Measured { area: vec![0.0; body.face_count()], inverted: vec![0.0; body.face_count()], volume: 0.0, open_edges: 0, largest: vec![None; body.face_count()] };
    let mut largest_area = vec![0.0; body.face_count()];
    let mut edges = std::collections::HashSet::new();
    let (mut position, mut polygon, mut corner) = (0, 0, 0);
    while position < stream.len() {
        let size = stream[position] as usize;
        let corners = &stream[position + 1..position + 1 + size];
        let face = faces[polygon];
        assert!(face >= 0, "a polygon of no face");
        let mut normal = [0.0; 3];
        for offset in 0..size {
            for axis in 0..3 {
                normal[axis] += normals[3 * (corner + offset) + axis] as f64;
            }
            edges.insert((corners[offset], corners[(offset + 1) % size]));
        }
        for fan in 1..size - 1 {
            let (a, b, c) = (point(corners[0]), point(corners[fan]), point(corners[fan + 1]));
            let twice = cross(sub(b, a), sub(c, a));
            let area = 0.5 * dot(twice, twice).sqrt();
            measured.area[face as usize] += area;
            if dot(twice, normal) < 0.0 {
                measured.inverted[face as usize] += area;
            }
            measured.volume += dot(a, cross(b, c)) / 6.0;
            if area > largest_area[face as usize] {
                largest_area[face as usize] = area;
                let centroid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
                measured.largest[face as usize] = Some((centroid, twice));
            }
        }
        position += 1 + size;
        polygon += 1;
        corner += size;
    }
    measured.open_edges = edges.iter().filter(|(a, b)| !edges.contains(&(*b, *a))).count();
    measured
}

fn quality(chord: f64, angle_deg: f64) -> Tessellation {
    Tessellation { chord, curve_angle_deg: angle_deg, surface_angle_deg: angle_deg, allow_partial: true, ..Default::default() }
}

fn read(name: &str) -> Brep {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/tessellation/{name}.smb"));
    Brep::read_from_file(file.to_str().unwrap(), false).unwrap()
}

/// The face of a case meshed within `relative` of its area, no triangle wound against it, at each
/// of the settings.
fn assert_face_faithful(name: &str, face: usize, settings: &[(f64, f64)], relative: f64) {
    thread::start();
    let body = read(name);
    let exact = body.faces()[face].area(1e-8).unwrap();
    for &(chord, angle_deg) in settings {
        let mesh = body.tessellate(&quality(chord, angle_deg)).unwrap();
        assert_eq!(mesh.failed_faces, 0, "{name}: faces failed");
        let measured = measure(&body, &mesh);
        let area = measured.area[face];
        assert!((area - exact).abs() <= relative * exact, "{name}, chord {chord}, angle {angle_deg}: face {face} meshed as {area} against {exact}");
        assert_eq!(measured.inverted[face], 0.0, "{name}, chord {chord}, angle {angle_deg}: face {face} has triangles wound against it");
    }
    drop(body);
    thread::bury();
}

/// A closed mesh with the body's volume, no triangle wound against its face, each face's area
/// within `relative` of the face's own.
fn assert_faithful(name: &str, body: &Brep, settings: &Tessellation, relative: f64) {
    let mesh = body.tessellate(settings).unwrap();
    assert_eq!(mesh.failed_faces, 0, "{name}: faces failed");
    let measured = measure(body, &mesh);
    assert_eq!(measured.open_edges, 0, "{name}: the mesh is open");
    let volume = body.volume(1e-6).unwrap();
    assert!((measured.volume - volume).abs() <= relative * volume, "{name}: mesh volume {} against {volume}", measured.volume);
    for (index, face) in body.faces().iter().enumerate() {
        let exact = face.area(1e-6).unwrap();
        assert!((measured.area[index] - exact).abs() <= relative * exact, "{name}: face {index} meshed as {} against {exact}", measured.area[index]);
        assert_eq!(measured.inverted[index], 0.0, "{name}: face {index} has triangles wound against it");
    }
}

/// A box with a cavity and its mirror image: a scale by -1 in every axis, then a half turn about x.
fn box_with_cavity_and_mirror() -> (Brep, Brep) {
    let outer = create_box([2.0, -1.0, 0.0], 2.0, 2.0, 2.0).unwrap();
    let cavity = create_cylinder([3.0, 0.0, 0.5], 0.5, 1.0).unwrap();
    let body = boolean_difference(outer, cavity).unwrap();
    let mut mirror = body.copy().unwrap();
    mirror.scale([-1.0, -1.0, -1.0]).unwrap();
    mirror.rotate([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 180.0).unwrap();
    (body, mirror)
}

/// usd-brep issue #68: a mirrored body's cavity came out wound inside out (mesh volume 8.785
/// against 7.215), and its faces' outward normals pointed into the material.
#[test]
fn mirrored_cavity_wound_outward() {
    thread::start();
    let (body, mirror) = box_with_cavity_and_mirror();
    for (name, body) in [("body", &body), ("mirror", &mirror)] {
        let settings = quality(1e-3, 3.0);
        assert_faithful(name, body, &settings, 1e-3);
        let measured = measure(body, &body.tessellate(&settings).unwrap());
        for (index, face) in body.faces().iter().enumerate() {
            let (centroid, wound) = measured.largest[index].expect("every face meshed");
            let (_, uv, _) = face.surface().closest_point(centroid).unwrap();
            let [u, v] = uv.expect("a point on the surface has uv");
            let outward = face.outward_normal_at_uv(u, v).unwrap();
            assert!(dot(outward, wound) > 0.0, "{name}: face {index}'s outward normal opposes its triangles");
        }
    }
    drop((body, mirror));
    thread::bury();
}

/// Closed bodies of every kind of surface mesh closed, wound outward, with their areas and volume.
#[test]
fn solids_mesh_faithfully() {
    thread::start();
    let mut drilled = create_box([0.0, 0.0, 0.0], 20.0, 20.0, 10.0).unwrap();
    for (index, radius) in [2.0, 3.0, 1.5].into_iter().enumerate() {
        drilled = boolean_difference(drilled, create_cylinder([4.0 + 6.0 * index as f64, 10.0, -1.0], radius, 12.0).unwrap()).unwrap();
    }
    drilled = boolean_difference(drilled, create_sphere([10.0, 10.0, 10.0], 4.0).unwrap()).unwrap();
    let bodies = [
        ("sphere", create_sphere([0.0, 0.0, 0.0], 5.0).unwrap()),
        ("torus", create_torus([0.0, 0.0, 0.0], 10.0, 1.0).unwrap()),
        ("cone with an apex", create_cone([0.0, 0.0, 0.0], 5.0, 0.0, 8.0).unwrap()),
        ("flat cone", create_cone([0.0, 0.0, 0.0], 30.0, 29.0, 0.5).unwrap()),
        ("partial torus", create_partial_torus([0.0, 0.0, 0.0], 8.0, 2.0, 0.0, 200.0).unwrap()),
        ("drilled box", drilled),
    ];
    for (name, body) in &bodies {
        for settings in [quality(0.01, 0.0), quality(0.05, 15.0)] {
            assert_faithful(name, body, &settings, 0.02);
        }
    }
    drop(bodies);
    thread::bury();
}

#[test]
fn flat_cone_ring_notch() {
    assert_face_faithful("flat-cone-ring-notch", 0, &[(0.1, 0.0), (0.05, 0.0), (0.05, 25.0), (0.02, 25.0)], 5e-3);
}

#[test]
fn half_ring_boundary_slivers() {
    for face in [2, 3] {
        assert_face_faithful("half-ring-boundary-slivers", face, &[(0.1, 0.0), (0.05, 0.0), (0.05, 25.0)], 0.05);
    }
}
