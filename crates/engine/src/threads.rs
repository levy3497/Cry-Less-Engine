//! Work split between the cores, for work that only reads. The results keep the order
//! of the items, so a game plays the same with one core or with many.

use std::sync::atomic::{AtomicUsize, Ordering};

/// `work` of every item, on every core when `on`.
pub(crate) fn map<T: Sync, R: Send>(
    on: bool,
    items: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let cores = if on {
        std::thread::available_parallelism().map_or(1, usize::from)
    } else {
        1
    };
    let cores = cores.min(items.len());
    if cores <= 1 {
        return items.iter().map(work).collect();
    }
    // Items cost unlike amounts: each core takes the next one when it is free.
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = vec![];
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(i) else {
                return done;
            };
            done.push((i, work(item)));
        }
    };
    let mut done: Vec<(usize, R)> = std::thread::scope(|s| {
        let others: Vec<_> = (1..cores).map(|_| s.spawn(take)).collect();
        let mut done = take();
        for other in others {
            match other.join() {
                Ok(more) => done.extend(more),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        done
    });
    done.sort_unstable_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_keep_the_order_of_the_items() {
        let items: Vec<u64> = (0..1000).collect();
        let double = |i: &u64| i * 2;
        assert_eq!(map(true, &items, double), map(false, &items, double));
        assert!(map(true, &[], double).is_empty());
    }
}
