// SPDX-License-Identifier: GPL-3.0-only

//! How jobs start and end, with jobs that do nothing but wait and tell.

use std::cell::Cell;
use std::future::pending;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{By, End, InUse, Job, Needs, News, Progress, Reach, Runner, Why};
use oxiflipper_ports::Clock;
use oxiflipper_pretend::{Clock as Hands, Device, Tasks};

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
    let reach = if work == Work::Write { Reach::Writes } else { Reach::Reads };
    Job { number, by: By::Person, reach, needs: Needs::NFC, work }
}

async fn work(jobs: &Jobs, clock: &Hands) {
    let clock: &dyn Clock = clock;
    loop {
        let running = jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell::<u32>());
        running
            .run(clock, async || match running.job().work {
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
    assert!(jobs.stop(1, Why::Back));
    tasks.settle();
    assert_eq!(jobs.start(job(2, Work::Listen)), Err(InUse::ByJob(1)));
    assert_eq!(news(&jobs), [(1, News::Fact(99)), (1, ended(Some(Why::Back), true))]);

    // A stop that comes late is not about the next one.
    jobs.start(job(2, Work::Listen)).expect("it is free");
    tasks.settle();
    assert!(!jobs.stop(1, Why::Back));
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
        jobs.stop(number, Why::Back);
        tasks.run_for(&clock, 500);
        assert_eq!(news(&jobs), []);
        tasks.run_for(&clock, 500);
        assert_eq!(news(&jobs), [(number, ended(Some(Why::Back), end))]);
    }
}

#[test]
fn a_critical_job_goes_on_whatever_anybody_says() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));
    jobs.start(Job { reach: Reach::Critical, ..job(1, Work::Listen) }).expect("it is free");
    tasks.settle();
    for why in [Why::Back, Why::LetGo, Why::Left, Why::Locked, Why::LinkLost, Why::Told, Why::TooLong] {
        assert!(!jobs.stop(1, why));
    }
    assert!(!jobs.wants(None));
    tasks.run_for(&clock, 10_000);
    assert_eq!(jobs.front(), Some(1));
}

#[test]
fn what_the_person_wants_is_what_goes_on() {
    let (jobs, clock) = (Jobs::new(), Device::new().clock);
    let mut tasks = Tasks::new();
    tasks.add(work(&jobs, &clock));
    assert!(!jobs.wants(None));
    assert!(jobs.wants(Some(&Work::Listen)));
    jobs.start(job(1, Work::Listen)).expect("it is free");
    tasks.settle();
    assert!(!jobs.wants(Some(&Work::Listen)));
    tasks.settle();
    assert_eq!(news(&jobs), []);

    // Another one has to wait until the first is over, and the first is not started again.
    assert!(!jobs.wants(Some(&Work::Deaf)));
    tasks.settle();
    assert!(!jobs.wants(Some(&Work::Listen)));
    assert_eq!(news(&jobs).last(), Some(&(1, ended(Some(Why::Left), true))));
    assert!(jobs.wants(Some(&Work::Deaf)));

    // What a program does is not of the person to want.
    jobs.start(Job { by: By::Program, ..job(2, Work::Listen) }).expect("it is free");
    tasks.settle();
    assert!(!jobs.wants(Some(&Work::Deaf)));
    assert!(!jobs.wants(None));
    tasks.settle();
    assert_eq!(news(&jobs), []);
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
    jobs.stop(1, Why::Back);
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
        let running = jobs.next().await;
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
