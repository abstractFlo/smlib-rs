// SPDX-License-Identifier: Apache-2.0
//! Unhealed bodies the healer once broke on reading (see heal/README.md).

use smlib::{thread, Brep};
use std::path::PathBuf;

/// The faces, edges and vertices of `heal/<name>.smb`, read (and so healed) with its UV trim curves
/// rebuilt, and whether it is a manifold solid.
fn read_case(name: &str) -> ((usize, usize, usize), bool) {
    thread::start();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/heal/{name}.smb"));
    let body = Brep::read_from_file_rebuilding(path.to_str().unwrap(), true, true).unwrap();
    let read = ((body.face_count(), body.edge_count(), body.vertex_count()), body.is_manifold_solid());
    drop(body);
    thread::bury();
    read
}

#[test]
fn heal_sliver_strip_of_a_fillet_corner() {
    // two vertices of the strip within the zone tolerance of each other were merged: 22 edges, 17 vertices
    let (counts, _) = read_case("heal-sliver-strip-of-a-fillet-corner");
    assert_eq!(counts, (6, 24, 19));
}

#[test]
fn heal_cone_with_a_touching_pocket() {
    // the seams of the two cone faces went through a corner where the pocket touches the circle,
    // and no seam edge was inserted: 280 edges, 196 vertices
    let (counts, solid) = read_case("heal-cone-with-a-touching-pocket");
    assert_eq!(counts, (109, 286, 200));
    assert!(solid);
}

#[test]
fn heal_hole_corner_on_a_seam() {
    // the cylinder face whose hole has a corner on the seam got no seam edge: 595 edges
    let (counts, solid) = read_case("heal-hole-corner-on-a-seam");
    assert_eq!(counts, (228, 596, 405));
    assert!(solid);
}
