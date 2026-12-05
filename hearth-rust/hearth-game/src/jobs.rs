//! Work spread over the computer's cores: `par_map` for the same work on many items, and `Graph` for different
//! jobs where some must wait for others (AZ::TaskGraph): each job starts as soon as the ones it waits for are done,
//! as many at once as there are cores.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Condvar, Mutex};

/// `f` on every item, spread over the cores; the results in the same order. A panic in `f` comes back out here
/// (never a shorter list).
pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(items.len().max(1));
    if cores <= 1 || items.len() < 2 {
        return items.iter().map(&f).collect();
    }
    let chunk = items.len().div_ceil(cores);
    std::thread::scope(|s| {
        let handles: Vec<_> = items.chunks(chunk).map(|part| s.spawn(|| crate::profile::timed("work spread over cores", || part.iter().map(&f).collect::<Vec<R>>()))).collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))).collect()
    })
}

/// How many cores there are to use.
pub fn cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

/// A job in a `Graph`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct JobId(usize);

type Work<'a> = Box<dyn FnOnce() + Send + 'a>;

struct Job<'a> {
    name: String,
    waits_for: Vec<usize>,
    work: Option<Work<'a>>,
}

/// Jobs and what each waits for (only jobs added before it, so it never waits in a circle).
#[derive(Default)]
pub struct Graph<'a> {
    jobs: Vec<Job<'a>>,
}

/// How a graph's run went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    /// The jobs that finished, in the order they did.
    pub finished: Vec<String>,
    /// The jobs that went wrong (panicked), and why.
    pub failed: Vec<(String, String)>,
    /// The jobs not run because one they waited for went wrong.
    pub skipped: Vec<String>,
}

impl Ran {
    pub fn ok(&self) -> bool {
        self.failed.is_empty() && self.skipped.is_empty()
    }
}

struct State<'a> {
    work: Vec<Option<Work<'a>>>,
    waiting: Vec<usize>,
    blocked: Vec<bool>,
    ready: Vec<usize>,
    left: usize,
    ran: Ran,
}

impl<'a> Graph<'a> {
    pub fn new() -> Graph<'a> {
        Graph::default()
    }

    /// Adds a job that starts once every job in `waits_for` has finished.
    pub fn add(&mut self, name: &str, waits_for: &[JobId], work: impl FnOnce() + Send + 'a) -> JobId {
        let n = self.jobs.len();
        self.jobs.push(Job { name: name.to_string(), waits_for: waits_for.iter().map(|j| j.0).filter(|&j| j < n).collect(), work: Some(Box::new(work)) });
        JobId(self.jobs.len() - 1)
    }

    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// Runs every job on up to `threads` threads (`cores()` for all of them) and waits for them all.
    pub fn run(self, threads: usize) -> Ran {
        let n = self.jobs.len();
        let names: Vec<String> = self.jobs.iter().map(|j| j.name.clone()).collect();
        let mut after: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, j) in self.jobs.iter().enumerate() {
            for &w in &j.waits_for {
                after[w].push(i);
            }
        }
        let waiting: Vec<usize> = self.jobs.iter().map(|j| j.waits_for.len()).collect();
        let ready: Vec<usize> = (0..n).rev().filter(|&i| waiting[i] == 0).collect();
        let state = Mutex::new(State { work: self.jobs.into_iter().map(|j| j.work).collect(), waiting, blocked: vec![false; n], ready, left: n, ran: Ran::default() });
        let wake = Condvar::new();
        let worker = || loop {
            let (i, work) = {
                let mut st = state.lock().unwrap_or_else(|p| p.into_inner());
                loop {
                    if st.left == 0 {
                        return;
                    }
                    if let Some(i) = st.ready.pop() {
                        let w = st.work[i].take();
                        break (i, w);
                    }
                    st = wake.wait(st).unwrap_or_else(|p| p.into_inner());
                }
            };
            let result = match work {
                Some(w) => crate::profile::timed(&names[i], || catch_unwind(AssertUnwindSafe(w))).map_err(|p| p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "it panicked".into())),
                None => Ok(()),
            };
            let mut st = state.lock().unwrap_or_else(|p| p.into_inner());
            st.left -= 1;
            let failed = match result {
                Ok(()) => {
                    st.ran.finished.push(names[i].clone());
                    false
                }
                Err(why) => {
                    st.ran.failed.push((names[i].clone(), why));
                    true
                }
            };
            // What waited for it: ready now, or skipped (and what waited for those) if it went wrong.
            let mut freed = vec![(i, failed)];
            while let Some((done, bad)) = freed.pop() {
                for &d in &after[done] {
                    st.blocked[d] |= bad;
                    st.waiting[d] -= 1;
                    if st.waiting[d] == 0 {
                        if st.blocked[d] {
                            st.left -= 1;
                            st.work[d] = None;
                            st.ran.skipped.push(names[d].clone());
                            freed.push((d, true));
                        } else {
                            st.ready.push(d);
                        }
                    }
                }
            }
            drop(st);
            wake.notify_all();
        };
        if n > 0 {
            std::thread::scope(|s| {
                for _ in 0..threads.clamp(1, n) {
                    s.spawn(worker);
                }
            });
        }
        state.into_inner().unwrap_or_else(|p| p.into_inner()).ran
    }
}
