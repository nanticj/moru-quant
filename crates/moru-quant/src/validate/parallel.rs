//! Counting over a range of work items on several threads, with the same
//! result for every thread count.

use std::num::NonZeroUsize;

use crate::error::Error;

/// The sum of `count(start, end)` over consecutive ranges that cover
/// `0..total`, one range per thread, at most `threads` threads and no more
/// than `total`.
///
/// Integer counts add exactly, so the result is the same for every
/// `threads`; so is the error returned: the first range's, in range order.
/// A range whose thread the system cannot start runs on the calling
/// thread, with the same result, only later.
pub(super) fn count_in_parallel<F>(
    total: usize,
    threads: NonZeroUsize,
    count: F,
) -> Result<usize, Error>
where
    F: Fn(usize, usize) -> Result<usize, Error> + Sync,
{
    let workers = threads.get().min(total).max(1);
    // Ranges of `total / workers` items, the first `total % workers` of
    // them one longer: no product, so no overflow for any `total`.
    let (size, longer) = (total / workers, total % workers);
    let range = |worker: usize| {
        let start = size * worker + worker.min(longer);
        (start, start + size + usize::from(worker < longer))
    };
    let counts: Vec<Result<usize, Error>> = if workers == 1 {
        vec![count(0, total)]
    } else {
        std::thread::scope(|scope| {
            let count = &count;
            let started: Vec<_> = (0..workers)
                .map(|worker| {
                    let (start, end) = range(worker);
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || count(start, end))
                        .map_err(|_| (start, end))
                })
                .collect();
            started
                .into_iter()
                .map(|thread| match thread {
                    Ok(handle) => handle
                        .join()
                        .unwrap_or_else(|payload| std::panic::resume_unwind(payload)),
                    Err((start, end)) => count(start, end),
                })
                .collect()
        })
    };
    let mut sum = 0;
    for part in counts {
        // Each part counts items of its own range: the sum is at most
        // `total`.
        sum += part?;
    }
    Ok(sum)
}
