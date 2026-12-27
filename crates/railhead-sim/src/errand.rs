//! Long searches done a bit at a time, so that whoever waits for one can draw a picture in between.
//! What they find does not depend on how they are cut up.

use std::fmt;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

/// A search on its way.
pub struct Errand<T>(Pin<Box<dyn Future<Output = T>>>);

impl<T> fmt::Debug for Errand<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Errand")
    }
}

impl<T> Errand<T> {
    pub(crate) fn new(work: impl Future<Output = T> + 'static) -> Self {
        Self(Box::pin(work))
    }

    /// Does the next bit. What was found, once it is done; it must not go on after that.
    pub fn go_on(&mut self) -> Option<T> {
        match self
            .0
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(found) => Some(found),
            Poll::Pending => None,
        }
    }
}

/// Ends one bit of a search.
pub(crate) async fn pause() {
    let mut is_paused = false;
    std::future::poll_fn(|_| {
        if std::mem::replace(&mut is_paused, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

/// Does a search in one go.
pub(crate) fn at_once<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(found) = work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return found;
        }
    }
}
