// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::{Loan, Needs, Runner, Running, Tell};
use oxiflipper_ports::Clock;

use crate::{future, wait};

type Jobs = Runner<Work, u32, 4>;
type Job<'r> = Running<'r, Work, u32, 4>;

pub fn call() {
    // There is one, for all areas.
    resident![Jobs];
    keep![Needs::and, Jobs::new, Jobs::default, Jobs::start, Jobs::front, Jobs::stop, Jobs::lend, drop::<Loan<'_>>];
    keep![news, Jobs::poll_news, next, Job::stop, Job::tell::<u32>, run, drop::<Job<'_>>];
    keep![fact, Tell::<u32>::progress];
}

fn news(jobs: &Jobs) {
    future(jobs.news());
}

fn next(jobs: &Jobs) {
    future(jobs.next());
}

fn run(job: &Job<'_>, clock: &dyn Clock) {
    future(job.run(clock, || wait(())));
}

fn fact(tell: &Tell<'_, u32>, fact: u32) {
    future(tell.fact(fact));
}

/// Which button of which remote.
struct Work(#[expect(dead_code, reason = "it only has to have a size")] [u32; 2]);
