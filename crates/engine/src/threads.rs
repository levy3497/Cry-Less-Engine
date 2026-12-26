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

/// How many cores to split `items` between when `on`, for at least `least` each:
/// starting a core costs more than a little work.
pub(crate) fn cores(on: bool, items: usize, least: usize) -> usize {
    match on {
        true => std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(items / least)
            .max(1),
        false => 1,
    }
}

/// `work` of equal runs of the items, in order, each with one of `states` on a core
/// of its own.
pub(crate) fn split<T: Sync, S: Send>(
    items: &[T],
    states: &mut [S],
    work: impl Fn(&[T], &mut S) + Sync,
) {
    let Some((mine, others)) = states.split_first_mut() else {
        return;
    };
    let share = items.len().div_ceil(others.len() + 1).max(1);
    let mut runs = items.chunks(share);
    let first = runs.next().unwrap_or(&[]);
    std::thread::scope(|s| {
        for (state, run) in others.iter_mut().zip(runs) {
            let work = &work;
            s.spawn(move || work(run, state));
        }
        work(first, mine);
    });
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

    #[test]
    fn runs_split_between_states_join_in_order() {
        for (items, states) in [(0, 3), (2, 5), (1000, 1), (1000, 7)] {
            let items: Vec<u64> = (0..items).collect();
            let mut states = vec![vec![]; states];
            split(&items, &mut states, |run, state: &mut Vec<u64>| {
                state.extend(run)
            });
            assert_eq!(states.concat(), items);
        }
        assert_eq!(cores(false, 1000, 1), 1);
        assert_eq!(cores(true, 10, 1000), 1);
    }
}
