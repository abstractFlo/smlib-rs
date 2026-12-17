// SPDX-License-Identifier: Apache-2.0
//! A face's tag keeps all its 64 bits on every target, through every operation that keeps the face.
//! Where a C `long` has 32 bits (WebAssembly, Windows) the upper half was once lost without an error.

use smlib::{boolean_difference, boolean_union, create_box, create_cylinder, thread, Brep, CrossSection};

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
