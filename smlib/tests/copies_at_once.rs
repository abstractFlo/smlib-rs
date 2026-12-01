// Copies of related bodies taken in several threads at once: steps of a model, each built from a
// copy of the one before, as a kernel keeps them. Before 0.1.10 they shared the shell's
// attributes and the copies all changed their unguarded lists of users; ThreadSanitizer reports
// that on every run (tools/threads/run.sh tsan has the same case), a release build crashed now
// and then.
use smlib::*;

fn edges_at_height(body: &Brep, height: f64) -> Vec<EdgeHandle> {
    body.edges()
        .iter()
        .filter(|edge| {
            let (start, end) = (edge.start_vertex().unwrap().point().unwrap(), edge.end_vertex().unwrap().point().unwrap());
            (start[2] - height).abs() < 1e-6 && (end[2] - height).abs() < 1e-6
        })
        .map(|edge| edge.handle())
        .collect()
}

fn faces_at_height(body: &Brep, height: f64) -> Vec<FaceHandle> {
    body.faces()
        .iter()
        .filter(|face| {
            let (low, high) = face.bounding_box(false).unwrap();
            (low[2] - height).abs() < 1e-6 && (high[2] - height).abs() < 1e-6
        })
        .map(|face| face.handle())
        .collect()
}

/// A rounded box shelled open at the bottom, then bosses with holes, each step on a copy of the
/// one before.
fn steps() -> Vec<Brep> {
    let mut rounded = create_box([-70.0, -45.0, 0.0], 140.0, 90.0, 45.0).unwrap();
    let top = edges_at_height(&rounded, 45.0);
    rounded.fillet_edges(&top, 4.0, CrossSection::Circular, 1, 1.0).unwrap();
    let bottom = faces_at_height(&rounded, 0.0);
    let shelled = rounded.copy().unwrap().shell(-2.4, true, true, true, &bottom).unwrap();
    let mut steps = vec![rounded, shelled];
    for (x, y) in [(-60.0, -35.0), (0.0, -35.0), (60.0, 35.0)] {
        let joined = boolean_union(steps.last().unwrap().copy().unwrap(), create_cylinder([x, y, 0.0], 4.5, 42.6).unwrap()).unwrap();
        steps.push(boolean_difference(joined, create_cylinder([x, y, -1.0], 1.4, 39.6).unwrap()).unwrap());
    }
    steps
}

#[test]
fn copies_of_related_bodies_at_once() {
    thread::start();
    let steps = steps();
    let faces: Vec<usize> = steps.iter().map(Brep::face_count).collect();
    // each step goes to a thread of its own and comes back: no body is read by two threads
    let steps = std::thread::scope(|scope| {
        let copiers: Vec<_> = steps
            .into_iter()
            .map(|body| {
                scope.spawn(move || {
                    thread::start();
                    for _ in 0..40 {
                        let copies: Vec<Brep> = (0..4).map(|_| body.copy().unwrap()).collect();
                        assert!(copies.iter().all(|copy| copy.face_count() == body.face_count()));
                    }
                    thread::bury();
                    body
                })
            })
            .collect();
        copiers.into_iter().map(|copier| copier.join().unwrap()).collect::<Vec<Brep>>()
    });
    assert_eq!(steps.iter().map(Brep::face_count).collect::<Vec<_>>(), faces);
}
