// SPDX-License-Identifier: Apache-2.0
//! Many threads whose first calls into SMLib come at the same moment. A test program of its own, as
//! only the first calls of a process set up SMLib's thread-local storage: on Windows two of them
//! could each take a slot for it, and a thread that had written one read the other and crashed.

use std::sync::Barrier;

#[test]
fn threads_that_start_at_once_each_get_a_context() {
    const THREADS: usize = 64;
    let barrier = Barrier::new(THREADS);
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                barrier.wait();
                smlib::thread::start();
                let body = smlib::create_box([0.0; 3], 1.0, 2.0, 3.0).expect("a box");
                assert_eq!(body.faces().len(), 6);
            });
        }
    });
}
