// SPDX-License-Identifier: Apache-2.0
//! Loose faces stitched into solids (see stitch/README.md): each solid meshes closed with its own
//! volume and cuts what it should.

use smlib::*;
use std::collections::HashSet;
use std::path::PathBuf;

const MESH: Tessellation = Tessellation { chord: 0.001, curve_angle_deg: 25.0, surface_angle_deg: 25.0, max_edge: 0.0, max_aspect: 0.0, allow_partial: false };

/// A mesh's volume as its triangles are wound, and its directed edges without their reverse: 0
/// for a closed mesh.
fn measure(body: &Brep) -> (f64, usize) {
    let mesh = body.tessellate(&MESH).unwrap();
    assert_eq!(mesh.failed_faces, 0, "faces failed to mesh");
    let (points, stream) = (mesh.points(), mesh.stream());
    let point = |index: i32| {
        let at = 3 * index as usize;
        [points[at] as f64, points[at + 1] as f64, points[at + 2] as f64]
    };
    let mut volume = 0.0;
    let mut edges = HashSet::new();
    let mut position = 0;
    while position < stream.len() {
        let size = stream[position] as usize;
        let corners = &stream[position + 1..position + 1 + size];
        for offset in 0..size {
            edges.insert((corners[offset], corners[(offset + 1) % size]));
        }
        for fan in 1..size - 1 {
            let (a, b, c) = (point(corners[0]), point(corners[fan]), point(corners[fan + 1]));
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        }
        position += 1 + size;
    }
    let open = edges.iter().filter(|(a, b)| !edges.contains(&(*b, *a))).count();
    (volume, open)
}

fn read(name: &str) -> Brep {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/stitch/{name}.smb"));
    Brep::read_from_file(file.to_str().unwrap(), false).unwrap()
}

/// usd-brep issue #38: a cutter whose faces meet within 11 µm, stitched and turned as the issue's
/// reproduction does, meshes closed with its volume, and a ring cut by it loses the volume the
/// cutter takes out of it (108.40 mm³, as the same cutter fitted through 1350 points removes) and
/// meshes closed with what is left.
#[test]
fn cutter_with_tolerant_edges_meshes_and_cuts() {
    thread::start();
    let mut cutter = read("neck-cutter-faces");
    assert!(cutter.stitch_into_solid().unwrap(), "the faces did not stitch into a solid");
    let start = cutter.faces()[0].handle();
    cutter.unify_normals(start, 100).unwrap();
    assert!(cutter.is_manifold_solid());

    let volume = cutter.volume(1e-6).unwrap();
    assert!((volume - 172.38).abs() < 0.01, "cutter volume {volume}");
    let (meshed, open) = measure(&cutter);
    assert_eq!(open, 0, "the cutter meshes open");
    assert!((meshed - volume).abs() < 0.001 * volume, "the cutter meshes as {meshed} mm³ against {volume}");

    let ring = read("neck-ring-band");
    let ring_volume = ring.volume(1e-6).unwrap();
    let cut = boolean_difference(ring, cutter).unwrap();
    assert!(cut.is_manifold_solid());
    let cut_volume = cut.volume(1e-6).unwrap();
    let (cut_meshed, open) = measure(&cut);
    assert_eq!(open, 0, "the cut ring meshes open");
    assert!((cut_meshed - cut_volume).abs() < 0.001 * cut_volume, "the cut ring meshes as {cut_meshed} mm³ against {cut_volume}");
    let removed = ring_volume - cut_volume;
    assert!((removed - 108.40).abs() < 0.1, "the cut removes {removed} mm³, not 108.40");
}

/// Plain stitching still works: the six faces of a cube, merged into one sheet body that shares
/// their edges but is no solid, stitch into the cube.
#[test]
fn cube_faces_stitch_into_the_cube() {
    thread::start();
    let mut cube = read("cube-faces");
    assert_eq!((cube.face_count(), cube.edge_count(), cube.vertex_count()), (6, 12, 8));
    assert!(!cube.is_manifold_solid());
    assert!(cube.stitch_into_solid().unwrap(), "the faces did not stitch into a solid");
    assert_eq!(cube.edge_count(), 12);
    assert_eq!(cube.vertex_count(), 8);
    assert!(cube.is_manifold_solid());
    let volume = cube.volume(1e-6).unwrap();
    assert!((volume.abs() - 1000.0).abs() < 1e-6, "cube volume {volume}");
    let (meshed, open) = measure(&cube);
    assert_eq!(open, 0, "the cube meshes open");
    assert!((meshed - volume).abs() < 1e-6 * volume.abs(), "the cube meshes as {meshed} against {volume}");
}
