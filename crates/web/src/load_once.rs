//! A value that is loaded once, however many callers ask for it at the same time.

use futures::lock::Mutex;
use std::cell::{Ref, RefCell};

/// Holds a value, or the turn of the caller that loads it. The others wait for that load instead of
/// starting their own. After a failure the next caller tries again.
pub struct LoadOnce<T> {
    value: RefCell<Option<T>>,
    /// Held while a load runs. Dropping the load frees it, so a page that goes away blocks nobody.
    turn: Mutex<()>,
}

impl<T> Default for LoadOnce<T> {
    fn default() -> Self {
        Self::new(None)
    }
}

impl<T> LoadOnce<T> {
    /// `value` is what a caller has loaded already.
    pub fn new(value: Option<T>) -> Self {
        Self {
            value: RefCell::new(value),
            turn: Mutex::new(()),
        }
    }

    /// The value, if it is loaded.
    pub fn borrow(&self) -> Ref<'_, Option<T>> {
        self.value.borrow()
    }
}

impl<T: Clone> LoadOnce<T> {
    /// The value. `load` runs only when there is none and no other caller is loading it.
    pub async fn get<E>(&self, load: impl Future<Output = Result<T, E>>) -> Result<T, E> {
        if let Some(value) = self.value.borrow().clone() {
            return Ok(value);
        }
        let _turn = self.turn.lock().await;
        // Whoever had the turn before may have loaded it.
        if let Some(value) = self.value.borrow().clone() {
            return Ok(value);
        }
        let value = load.await?;
        *self.value.borrow_mut() = Some(value.clone());
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::channel::oneshot;
    use futures::executor::block_on;
    use futures::future::{FutureExt, join3};
    use std::cell::Cell;

    #[test]
    fn callers_during_a_load_share_it() {
        let slot = LoadOnce::default();
        let loads = Cell::new(0);
        let (answer, file) = oneshot::channel::<u8>();
        let load = async {
            loads.set(loads.get() + 1);
            file.await.map_err(|_| "gone")
        };
        let second = async { Err::<u8, _>("the second caller loads for itself") };
        let send = async { answer.send(7).unwrap() };
        let (a, b, ()) = block_on(join3(slot.get(load), slot.get(second), send));
        assert_eq!((a, b), (Ok(7), Ok(7)));
        assert_eq!(loads.get(), 1);
        assert_eq!(*slot.borrow(), Some(7));
    }

    #[test]
    fn a_failure_is_not_kept() {
        let slot = LoadOnce::default();
        assert_eq!(
            block_on(slot.get(async { Err::<u8, _>("damaged") })),
            Err("damaged")
        );
        assert_eq!(*slot.borrow(), None);
        assert_eq!(block_on(slot.get(async { Ok::<_, &str>(1) })), Ok(1));
        // What is loaded stays.
        assert_eq!(block_on(slot.get(async { Err("not asked") })), Ok(1));
    }

    #[test]
    fn a_caller_that_goes_away_leaves_the_turn_to_the_next() {
        let slot = LoadOnce::default();
        let mut first = Box::pin(slot.get(futures::future::pending::<Result<u8, &str>>()));
        assert!(first.as_mut().now_or_never().is_none());
        let mut next = Box::pin(slot.get(async { Ok::<_, &str>(2) }));
        assert!(next.as_mut().now_or_never().is_none());
        drop(first);
        assert_eq!(block_on(next), Ok(2));
    }
}
