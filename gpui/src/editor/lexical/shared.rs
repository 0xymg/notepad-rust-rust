//! Values made once for the whole process, such as the compiled queries of a grammar.
//!
//! Compiling those takes from microseconds to 100 ms, depending on the language. A key or a
//! frame says until when it can wait for one, a background parse waits until it is there.
//! Included by the staged GPUI Component as well, see scripts/gpui-highlighter.py.
use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

pub struct Shared<T: 'static> {
    slots: LazyLock<Mutex<Slots<T>>>,
}

struct Slots<T> {
    /// Of the definitions that the values are made from.
    generation: u64,
    by_name: HashMap<String, Arc<Slot<T>>>,
}

struct Slot<T> {
    /// `None` until made, `Some(None)` if that was not possible.
    value: Mutex<Option<Option<Arc<T>>>>,
    made: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: Send + Sync + 'static> Shared<T> {
    pub const fn new() -> Self {
        Self {
            slots: LazyLock::new(|| {
                Mutex::new(Slots {
                    generation: 0,
                    by_name: HashMap::new(),
                })
            }),
        }
    }

    /// What `make` returned for `name`. The first caller has it made, on another thread if
    /// there is a deadline, and later ones get the same value. `None` if it is not there by
    /// the deadline. A new generation makes everything again.
    pub fn get(
        &self,
        name: &str,
        generation: u64,
        deadline: Option<Instant>,
        make: impl FnOnce() -> Option<T> + Send + 'static,
    ) -> Option<Option<Arc<T>>> {
        let (slot, first) = {
            let mut slots = lock(&self.slots);
            if slots.generation != generation {
                slots.generation = generation;
                slots.by_name.clear();
            }
            match slots.by_name.get(name) {
                Some(slot) => (slot.clone(), false),
                None => {
                    let slot = Arc::new(Slot {
                        value: Mutex::new(None),
                        made: Condvar::new(),
                    });
                    slots.by_name.insert(name.to_owned(), slot.clone());
                    (slot, true)
                }
            }
        };
        if first {
            let slot = slot.clone();
            // Whoever waits has to be told about a panic as well.
            let fill = move || {
                let value = catch_unwind(AssertUnwindSafe(make)).unwrap_or(None);
                *lock(&slot.value) = Some(value.map(Arc::new));
                slot.made.notify_all();
            };
            if deadline.is_some() {
                std::thread::spawn(fill);
            } else {
                fill();
            }
        }
        slot.wait(deadline)
    }
}

impl<T> Slot<T> {
    fn wait(&self, deadline: Option<Instant>) -> Option<Option<Arc<T>>> {
        let mut value = lock(&self.value);
        loop {
            if let Some(value) = &*value {
                return Some(value.clone());
            }
            value = match deadline {
                None => self
                    .made
                    .wait(value)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(deadline) => {
                    let left = deadline.checked_duration_since(Instant::now())?;
                    let (value, wait) = self
                        .made
                        .wait_timeout(value, left)
                        .unwrap_or_else(PoisonError::into_inner);
                    if wait.timed_out() && value.is_none() {
                        return None;
                    }
                    value
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc::channel,
        },
        time::Duration,
    };

    #[test]
    fn a_value_is_made_once_and_never_on_a_thread_that_cannot_wait() {
        static VALUES: Shared<usize> = Shared::new();
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let (finish, wait) = channel();
        let caller = std::thread::current().id();
        let started = Instant::now();
        let get = VALUES.get("slow", 0, Some(started), move || {
            assert_ne!(std::thread::current().id(), caller);
            wait.recv().unwrap();
            Some(MADE.fetch_add(1, Ordering::Relaxed))
        });
        assert!(get.is_none(), "it cannot be there yet");
        let unused = || -> Option<usize> { panic!("made twice") };
        let soon = Some(Instant::now() + Duration::from_millis(5));
        assert!(VALUES.get("slow", 0, soon, unused).is_none());

        // Another value does not wait for this one.
        assert_eq!(
            VALUES.get("fast", 0, None, || Some(7)),
            Some(Some(Arc::new(7)))
        );

        let waiting = std::thread::spawn(move || VALUES.get("slow", 0, None, unused));
        finish.send(()).unwrap();
        let value = waiting.join().unwrap().unwrap().unwrap();
        let again = VALUES.get("slow", 0, Some(started), unused);
        assert!(Arc::ptr_eq(&value, &again.unwrap().unwrap()));
        assert_eq!(MADE.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_new_generation_makes_a_value_again() {
        static VALUES: Shared<u32> = Shared::new();
        let get = |generation, value| VALUES.get("name", generation, None, move || Some(value));
        assert_eq!(get(1, 1), Some(Some(Arc::new(1))));
        assert_eq!(get(1, 2), Some(Some(Arc::new(1))));
        assert_eq!(get(2, 3), Some(Some(Arc::new(3))));
    }

    #[test]
    fn those_who_wait_hear_about_a_value_that_cannot_be_made() {
        static VALUES: Shared<u32> = Shared::new();
        assert_eq!(VALUES.get("bad", 0, None, || None), Some(None));
        assert_eq!(VALUES.get("bad", 0, None, || Some(1)), Some(None));
        let deadline = Some(Instant::now() + Duration::from_secs(60));
        let panics = VALUES.get("panics", 0, deadline, || panic!("expected by this test"));
        assert_eq!(panics, Some(None));
    }
}
