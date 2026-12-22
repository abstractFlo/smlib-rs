// SPDX-License-Identifier: Apache-2.0
//! Calls that safe code can write but that make no sense: each ends with an error and leaves the
//! bodies as they were, where it once read freed or foreign memory.
#![forbid(unsafe_code)]

use smlib::{
    boolean_union, create_box, create_canonical_curve, create_line_segment, linear_sweep, merge_breps, thread, BooleanOp, Brep, CrossSection, EdgeHandle, FaceHandle, Point,
};
use std::sync::mpsc;

fn cube(corner: f64) -> Brep {
    create_box([corner; 3], 10.0, 10.0, 10.0).unwrap()
}

fn faces(body: &Brep) -> Vec<FaceHandle> {
    body.faces().iter().map(|face| face.handle()).collect()
}

fn edges(body: &Brep) -> Vec<EdgeHandle> {
    body.edges().iter().map(|edge| edge.handle()).collect()
}

fn assert_untouched(body: &Brep) {
    assert_eq!((body.face_count(), body.edge_count()), (6, 12));
    assert!((body.volume(1e-9).unwrap() - 1000.0).abs() < 1e-6);
}

fn refused<T>(outcome: smlib::Result<T>, operation: &str, why: &str) {
    let message = outcome.err().unwrap_or_else(|| panic!("{operation} took it")).message;
    assert!(message.starts_with(operation) && message.contains(why), "{message}");
}

#[test]
fn lists_of_different_lengths_are_refused() {
    thread::start();
    let mut body = cube(0.0);
    let (faces, edges) = (faces(&body), edges(&body));
    let (one, two) = ([1.0], [1.0, 1.0]);
    let round = [CrossSection::Circular; 2];

    let edge = &edges[..2];
    refused(body.fillet_edges_per_edge(edge, &one, &round, 1, 1.0), "fillet_edges_per_edge", "1 radii where 2");
    refused(body.fillet_edges_per_edge(edge, &two, &round[..1], 1, 1.0), "fillet_edges_per_edge", "1 cross sections where 2");
    refused(body.chamfer_two_distances(edge, &faces[..1], &two, &two), "chamfer_two_distances", "1 reference faces where 2");
    refused(body.chamfer_two_distances(edge, &faces[..2], &one, &two), "chamfer_two_distances", "1 first distances where 2");
    refused(body.chamfer_two_distances(edge, &faces[..2], &two, &one), "chamfer_two_distances", "1 second distances where 2");
    refused(body.fillet_two_distances(edge, &faces[..2], &two, &one, 1, 1.0), "fillet_two_distances", "1 second distances where 2");

    let points: [Point; 3] = [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 1.0, 0.0]];
    let operation = "create_canonical_curve";
    refused(create_canonical_curve(&points, &[0.0, 1.0], &[3], None, 2), operation, "1 multiplicities where 2");
    refused(create_canonical_curve(&points, &[0.0, 1.0], &[3, 3], Some(&two), 2), operation, "2 weights where 3");
    create_canonical_curve(&points, &[0.0, 1.0], &[3, 3], Some(&[1.0; 3]), 2).unwrap();
    assert_untouched(&body);
}

/// Every operation that takes handles, with a face and an edge `body` does not have.
fn refuses_all(body: &mut Brep, face: FaceHandle, edge: EdgeHandle) {
    let (own_face, own_edge) = (faces(body)[0], edges(body)[0]);
    let round = CrossSection::Circular;
    let (no_face, no_edge) = ("a face that is not", "an edge that is not");

    refused(body.fillet_edges(&[own_edge, edge], 1.0, round, 1, 1.0), "fillet_edges", no_edge);
    refused(body.fillet_edges_rolled(&[edge], 1.0, round, 1, 1.0), "fillet_edges_rolled", no_edge);
    refused(body.fillet_edges_setback(&[edge], 1.0, round, 1, 1.0, 1.0), "fillet_edges_setback", no_edge);
    refused(body.fillet_edges_per_edge(&[edge], &[1.0], &[round], 1, 1.0), "fillet_edges_per_edge", no_edge);
    refused(body.variable_radius_fillet(&[edge], 1.0, 2.0, round, 1), "variable_radius_fillet", no_edge);
    refused(body.chamfer_two_distances(&[edge], &[own_face], &[1.0], &[1.0]), "chamfer_two_distances", no_edge);
    refused(body.chamfer_two_distances(&[own_edge], &[face], &[1.0], &[1.0]), "chamfer_two_distances", no_face);
    refused(body.fillet_two_distances(&[edge], &[own_face], &[1.0], &[1.0], 1, 1.0), "fillet_two_distances", no_edge);
    refused(body.fillet_two_distances(&[own_edge], &[face], &[1.0], &[1.0], 1, 1.0), "fillet_two_distances", no_face);
    refused(body.replace_faces(&[face], 1.0, [0.0; 3]), "replace_faces", no_face);
    refused(body.squeeze_face(face, 1e-3), "squeeze_face", no_face);
    refused(body.delete_faces(&[face]), "delete_faces", no_face);
    refused(body.remove_fillet_faces(&[face]), "remove_fillet_faces", no_face);
    refused(body.unify_normals(face, 100), "unify_normals", no_face);
    refused(body.shell(-1.0, false, false, true, &[own_face, face]), "shell", no_face);
    assert_untouched(body);
}

#[test]
fn faces_and_edges_of_another_body_are_refused() {
    thread::start();
    let (mut body, other) = (cube(0.0), cube(20.0));
    refuses_all(&mut body, faces(&other)[0], edges(&other)[0]);
    assert_untouched(&other);
}

#[test]
fn faces_and_edges_of_a_body_that_is_gone_are_refused() {
    thread::start();
    let (mut body, other) = (cube(0.0), cube(20.0));
    let (face, edge) = (faces(&other)[0], edges(&other)[0]);
    drop(other);
    refuses_all(&mut body, face, edge);
}

#[test]
fn a_thread_ends_only_when_its_bodies_are_gone() {
    // on a thread of its own: with one test thread all tests share it, and its context
    std::thread::spawn(|| {
        thread::start();
        let body = cube(0.0);
        refused(thread::end(), "thread::end", "1 bodies or curves");
        assert_untouched(&body);
        assert_untouched(&body.copy().unwrap());

        let line = create_line_segment([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
        drop(body);
        refused(thread::end(), "thread::end", "1 bodies or curves");
        drop(line);
        thread::end().unwrap();

        // a new context comes with the next call
        thread::start();
        let body = cube(0.0);
        assert_untouched(&body);
        drop(body);
        thread::end().unwrap();
    })
    .join()
    .unwrap();
}

#[test]
fn bodies_used_up_no_longer_hold_their_thread() {
    std::thread::spawn(|| {
        thread::start();
        let union = boolean_union(cube(0.0), cube(5.0)).unwrap();
        let merged = merge_breps(vec![union, cube(20.0)], BooleanOp::Union).unwrap();
        refused(thread::end(), "thread::end", "1 bodies or curves");
        drop(merged);
        thread::end().unwrap();
    })
    .join()
    .unwrap();
}

#[test]
fn a_body_in_another_thread_holds_the_threads_that_touched_it() {
    let (send, receive) = mpsc::channel::<Brep>();
    let (used, wait_until_used) = mpsc::channel::<()>();
    let (checked, wait_until_checked) = mpsc::channel::<()>();
    let (gone, wait_until_gone) = mpsc::channel::<()>();
    let builder = std::thread::spawn(move || {
        thread::start();
        send.send(cube(0.0)).unwrap();
        wait_until_used.recv().unwrap();
        // the other thread made it part of a body of its own
        refused(thread::end(), "thread::end", "1 bodies or curves");
        checked.send(()).unwrap();
        wait_until_gone.recv().unwrap();
        thread::end().unwrap();
    });
    thread::start();
    let union = boolean_union(receive.recv().unwrap(), cube(5.0)).unwrap();
    assert!((union.volume(1e-9).unwrap() - 1875.0).abs() < 1e-6);
    used.send(()).unwrap();
    wait_until_checked.recv().unwrap();
    drop(union);
    gone.send(()).unwrap();
    builder.join().unwrap();
}

#[test]
fn a_sweep_holds_the_thread_its_curves_came_from() {
    let curves = std::thread::spawn(|| {
        thread::start();
        let corners: [Point; 4] = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        (0..4).map(|index| create_line_segment(corners[index], corners[(index + 1) % 4]).unwrap()).collect::<Vec<_>>()
    })
    .join()
    .unwrap();
    std::thread::spawn(move || {
        thread::start();
        let body = linear_sweep(&curves, [0.0, 0.0, 1.0], 2.0, true).unwrap();
        assert!((body.volume(1e-9).unwrap() - 2.0).abs() < 1e-9);
        refused(thread::end(), "thread::end", "5 bodies or curves");
    })
    .join()
    .unwrap();
}
