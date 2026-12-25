// SPDX-License-Identifier: GPL-3.0-only

//! How jobs start and end, with jobs that do nothing but wait and tell.

use std::cell::Cell;
use std::future::pending;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{End, InUse, Job, Needs, News, Progress, Runner, Why};
use oxiflipper_ports::Clock;
use oxiflipper_pretend::{Clock as Hands, Device, Tasks};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Work {
    /// Waits until it is told to stop, and ends then.
    Listen,
    /// Does not look at the stop.
    Deaf,
    /// Tells these numbers.
    Count(u32),
    /// Looks at the stop only every 300 milliseconds, and then it needs another 300.
    Write,
}

type Jobs = Runner<Work, u32, 2>;

fn job(number: u32, work: Work) -> Job<Work> {
    let effect = if work == Work::Write { Effect::WritesTag } else { Effect::Listens };
    Job { number, effect, needs: Needs::NFC, work }
}

async fn work(jobs: &Jobs, clock: &Hands) {
    let clock: &dyn Clock = clock;
    loop {
        let (running, work) = jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell::<u32>());
        running
            .run(clock, async || match work {
                Work::Listen => {
                    let _ = stop.race(pending::<()>).await;
                    tell.fact(99).await;
                }
                Work::Deaf => pending().await,
                Work::Count(most) => {
                    for number in 0..most {
                        tell.progress(number, most);
                        tell.fact(number).await;
                    }
                }
                Work::Write => {
                    while !stop.is_stopped() {
                        clock.sleep(300).await;
                    }
                    clock.sleep(300).await;
                }
            })
            .await;
    }
}

fn news(jobs: &Jobs) -> Vec<(u32, News<u32>)> {
    let mut all = Vec::new();
    while let Poll::Ready(news) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
        all.push(news);
    }
    all
}

fn ended(why: Option<Why>, is_whole: bool) -> News<u32> {
    News::Ended(End { why, is_whole })
}

#[test]
fn facts_wait_for_who_reads_them_and_none_is_lost() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));
    jobs.start(job(1, Work::Count(5))).expect("it is free");
    let mut all = Vec::new();
    while jobs.front().is_some() {
        tasks.settle();
        all.extend(news(&jobs));
    }
    let facts: Vec<News<u32>> =
        all.iter().map(|(_, news)| *news).filter(|news| matches!(news, News::Fact(_))).collect();
    assert_eq!(facts, [0, 1, 2, 3, 4].map(News::Fact));
    assert_eq!(all.last(), Some(&(1, ended(None, true))));
    // Only the last that was true when somebody looked.
    assert!(all.contains(&(1, News::Progress(Progress { done: 4, total: 5 }))));
}

#[test]
fn the_next_job_starts_only_after_the_end_of_the_last_was_told() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));
    jobs.start(job(1, Work::Listen)).expect("it is free");
    tasks.settle();
    assert_eq!(jobs.start(job(2, Work::Listen)), Err(InUse::ByJob(1)));
    assert!(jobs.stop(1, Why::Person));
    tasks.settle();
    assert_eq!(jobs.start(job(2, Work::Listen)), Err(InUse::ByJob(1)));
    assert_eq!(news(&jobs), [(1, News::Fact(99)), (1, ended(Some(Why::Person), true))]);

    // A stop that comes late is not about the next one.
    jobs.start(job(2, Work::Listen)).expect("it is free");
    tasks.settle();
    assert!(!jobs.stop(1, Why::Person));
    tasks.settle();
    assert_eq!(news(&jobs), []);
}

#[test]
fn a_job_that_does_not_stop_is_dropped_after_a_moment() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));
    // It gets to the end of what it writes, and the other one has none.
    for (number, work, end) in [(1, Work::Write, true), (2, Work::Deaf, false)] {
        jobs.start(job(number, work)).expect("it is free");
        tasks.run_for(&clock, 10);
        jobs.stop(number, Why::Person);
        tasks.run_for(&clock, 500);
        assert_eq!(news(&jobs), []);
        tasks.run_for(&clock, 500);
        assert_eq!(news(&jobs), [(number, ended(Some(Why::Person), end))]);
    }
}

#[test]
fn a_critical_job_goes_on_whatever_anybody_says() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));
    jobs.start(Job { effect: Effect::Critical, ..job(1, Work::Listen) }).expect("it is free");
    tasks.settle();
    for why in [Why::Person, Why::LetGo, Why::Link(ProblemCode::Stopped)] {
        assert!(!jobs.stop(1, why));
    }
    tasks.run_for(&clock, 10_000);
    assert_eq!(jobs.front(), Some(1));
}

#[test]
fn a_service_and_a_job_do_not_have_the_same_part() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let with_gps = Needs::SUBGHZ.and(Needs::SERIAL).expect("they share nothing");
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));

    let expansion = jobs.lend(Needs::SERIAL).expect("it is free");
    jobs.start(job(1, Work::Listen)).expect("NFC does not use the header");
    tasks.settle();
    assert_eq!(jobs.lend(Needs::IBUTTON).err(), Some(InUse::ByJob(1)));
    jobs.stop(1, Why::Person);
    tasks.settle();
    news(&jobs);
    assert_eq!(jobs.start(Job { needs: with_gps, ..job(2, Work::Listen) }), Err(InUse::ByService));
    drop(expansion);
    jobs.start(Job { needs: with_gps, ..job(2, Work::Listen) }).expect("it was given back");
}

#[test]
fn a_task_that_is_dropped_gives_everything_back_first() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let is_held = Cell::new(false);
    struct Driver<'h>(&'h Cell<bool>);
    impl Drop for Driver<'_> {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }
    let mut tasks = Tasks::new();
    let worker = tasks.add(async {
        let (running, _) = jobs.next().await;
        let _driver = Driver(&is_held);
        is_held.set(true);
        running.run(&clock, pending::<()>).await;
    });
    jobs.start(job(1, Work::Deaf)).expect("it is free");
    tasks.settle();
    assert!(is_held.get());
    assert_eq!(news(&jobs), []);
    tasks.drop(worker);
    assert!(!is_held.get());
    assert_eq!(news(&jobs), [(1, ended(None, false))]);
}
