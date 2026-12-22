// SPDX-License-Identifier: Apache-2.0
//! Which threads' SMLib contexts a body or curve may still point into. Every SMLib object keeps a
//! pointer to the context of the thread that made it, and a body used or changed by a thread can
//! hold objects of that thread's; so each body and curve holds a share of the context of every
//! thread that touched it, and a thread's context may go only when nobody else holds a share.

use std::cell::RefCell;
use std::sync::atomic::{fence, Ordering};
use std::sync::Arc;

thread_local! {
    /// Stands for the calling thread's context.
    static CURRENT: Arc<()> = Arc::new(());
}

/// The contexts one body or curve may point into, each once.
#[derive(Default)]
pub(crate) struct Contexts(RefCell<Vec<Arc<()>>>);

impl Contexts {
    /// The calling thread's context alone: what a new body or curve starts with.
    pub(crate) fn current() -> Contexts {
        let contexts = Contexts::default();
        contexts.touch();
        contexts
    }

    /// The calling thread is about to use the body or curve.
    pub(crate) fn touch(&self) {
        CURRENT.with(|current| self.hold(current));
    }

    /// Holds what `other` holds too: a body made out of another may keep parts of it.
    pub(crate) fn join(&self, other: &Contexts) {
        for context in other.0.borrow().iter() {
            self.hold(context);
        }
    }

    fn hold(&self, context: &Arc<()>) {
        let mut held = self.0.borrow_mut();
        if !held.iter().any(|one| Arc::ptr_eq(one, context)) {
            held.push(Arc::clone(context));
        }
    }
}

/// How many bodies and curves, in any thread, may point into the calling thread's context.
pub(crate) fn holders_of_current() -> usize {
    let holders = CURRENT.with(Arc::strong_count) - 1;
    // the threads that gave their shares back freed the objects before that: see it all from here on
    fence(Ordering::Acquire);
    holders
}
