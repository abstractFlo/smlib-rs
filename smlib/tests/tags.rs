// SPDX-License-Identifier: Apache-2.0
//! A face's tag keeps all its 64 bits on every target, through every operation that keeps the face, and
//! of faces made into one the smaller tag stays.
//! Where a C `long` has 32 bits (WebAssembly, Windows) the upper half was once lost without an error.

use smlib::{
    boolean_difference, boolean_union, create_box, create_cylinder, create_line_segment, linear_sweep, thread, Brep, CrossSection,
};

/// One per face of a box: past 32 bits, negative, the ends of the range, and zero.
const TAGS: [i64; 6] = [7 << 32, -3, i64::MAX, i64::MIN, 0, 0x1234_5678_9ABC_DEF0];

fn tagged_box() -> Brep {
    thread::start();
    let body = create_box([0.0; 3], 10.0, 10.0, 10.0).unwrap();
    for (face, tag) in body.faces().iter().zip(TAGS) {
        face.set_tag(tag).unwrap();
    }
    body
}

/// The tags on the body's faces in ascending order, each once.
fn tags(body: &Brep) -> Vec<i64> {
    let mut found: Vec<i64> = body.faces().iter().filter_map(|face| face.tag()).collect();
    found.sort();
    found.dedup();
    found
}

fn all_tags() -> Vec<i64> {
    let mut all = TAGS.to_vec();
    all.sort();
    all
}

#[test]
fn set_and_read() {
    let body = tagged_box();
    let found: Vec<Option<i64>> = body.faces().iter().map(|face| face.tag()).collect();
    assert_eq!(found, TAGS.map(Some));
}

#[test]
fn set_again() {
    let body = tagged_box();
    let faces = body.faces();
    faces[0].set_tag(-(9 << 40)).unwrap();
    assert_eq!(faces[0].tag(), Some(-(9 << 40)));
}

#[test]
fn never_set() {
    thread::start();
    let body = create_box([0.0; 3], 1.0, 1.0, 1.0).unwrap();
    assert_eq!(tags(&body), []);
}

#[test]
fn kept_by_copy() {
    assert_eq!(tags(&tagged_box().copy().unwrap()), all_tags());
}

#[test]
fn kept_by_cut() {
    let body = tagged_box();
    let drill = create_cylinder([5.0, 5.0, -1.0], 2.0, 12.0).unwrap();
    let part = boolean_difference(body, drill).unwrap();
    assert_eq!(part.face_count(), 7);
    assert_eq!(tags(&part), all_tags());
}

#[test]
fn kept_by_union() {
    let body = tagged_box();
    let other = create_box([5.0; 3], 10.0, 10.0, 10.0).unwrap();
    assert_eq!(tags(&boolean_union(body, other).unwrap()), all_tags());
}

#[test]
fn kept_by_fillet() {
    let mut body = tagged_box();
    let edge = body.edges()[0].handle();
    body.fillet_edges(&[edge], 1.0, CrossSection::Circular, 1, 1.0).unwrap();
    assert_eq!(body.face_count(), 7);
    assert_eq!(tags(&body), all_tags());
}

#[test]
fn kept_by_shell() {
    let body = tagged_box();
    let hollow = body.shell(-1.0, true, false, true, &[]).unwrap();
    assert_eq!(tags(&hollow), all_tags());
}

/// A plate, and a block beside it whose bottom lies partly under the plate's: the two bottoms become one
/// face, and which one SMLib kept went by where they lay in memory.
fn plate_and_block() -> [Brep; 2] {
    thread::start();
    let plate = create_box([0.0; 3], 30.0, 20.0, 12.0).unwrap();
    let block = create_box([8.0, 16.0, 0.0], 6.0, 12.0, 8.0).unwrap();
    for (body, first) in [(&plate, 10), (&block, 20)] {
        for (face, tag) in body.faces().iter().zip(first..) {
            face.set_tag(tag).unwrap();
        }
    }
    [plate, block]
}

/// The tag of the one face the body stands on.
fn bottom(body: &Brep) -> i64 {
    let faces = body.faces();
    let mut down = faces.iter().filter(|face| face.bounding_box(true).unwrap().1[2].abs() < 1e-6);
    let tag = down.next().unwrap().tag().unwrap();
    assert!(down.next().is_none());
    tag
}

/// Made often, with the memory in between in ever different use.
#[test]
fn merged_faces_keep_the_smaller() {
    let expected = bottom(&plate_and_block()[0]);
    let mut kept: Vec<Vec<u8>> = Vec::new();
    for round in 0..300usize {
        kept.extend((0..7).map(|step| vec![1; 16 + (round * 7 + step) * 977 % 2000]));
        if kept.len() > 400 {
            kept.drain(..round % 300);
        }
        let [plate, block] = plate_and_block();
        let (first, second) = if round % 2 == 0 { (plate, block) } else { (block, plate) };
        assert_eq!(bottom(&boolean_union(first, second).unwrap()), expected, "round {round}");
    }
}

/// An outline with a point in the middle of a straight side gives two side faces in one plane. A
/// chamfer or a round leaves both, whichever edge it is on: it once made them one anywhere in the body.
#[test]
fn faces_in_one_plane_kept_by_chamfer_and_fillet() {
    thread::start();
    let corners = [[0.0, 0.0], [15.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]].map(|[x, y]| [x, y, 0.0]);
    let outline: Vec<_> = (0..5).map(|at| create_line_segment(corners[at], corners[(at + 1) % 5]).unwrap()).collect();
    let plate = linear_sweep(&outline, [0.0, 0.0, 1.0], 10.0, true).unwrap();
    for (face, tag) in plate.faces().iter().zip(0..) {
        face.set_tag(tag).unwrap();
    }
    assert_eq!(plate.edge_count(), 15);
    for at in 0..15 {
        let edges = plate.edges();
        let (from, to) = edges[at].vertices();
        let ends = [from, to].map(|end| end.unwrap().point().unwrap());
        if ends.iter().all(|[x, y, _]| *x == 15.0 && *y == 0.0) {
            continue; // between the two faces in one plane
        }
        // a strip that ends beside the other of the two faces is closed by a face of its own
        let in_the_middle = ends.iter().filter(|[x, y, _]| *x == 15.0 && *y == 0.0).count();
        let length = edges[at].length(1e-9).unwrap();
        for (round, section) in [(false, 0.5), (true, 1.0 - std::f64::consts::FRAC_PI_4)] {
            let mut body = plate.copy().unwrap();
            let edge = body.edges()[at].handle();
            let beside = body.edges()[at].faces()[0].handle();
            if round {
                body.fillet_edges(&[edge], 1.0, CrossSection::Circular, 1, 1.0).unwrap();
            } else {
                body.chamfer_two_distances(&[edge], &[beside], &[1.0], &[1.0]).unwrap();
            }
            assert_eq!(tags(&body), [0, 1, 2, 3, 4, 5, 6], "edge {at}");
            assert_eq!(body.face_count(), 8 + in_the_middle, "edge {at}");
            let volume = body.volume(1e-6).unwrap();
            assert!((volume - (8000.0 - section * length)).abs() < 1e-3, "edge {at}: {volume}");
        }
    }
}
