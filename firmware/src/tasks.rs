// SPDX-License-Identifier: GPL-3.0-only

//! Which tasks there are, and what each one takes of the processor. The executor says when one begins and ends its turn.
//!
//! An example without this file gets functions that do nothing in its place, from `memory.x`.

use cortex_m::peripheral::DWT;
use embassy_executor::{
    ExecutorId, TaskId,
    raw::{TaskRef, trace::Trace},
    trace_impl,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::{Duration, Instant};

/// More than there are. One more would run like all the others, and only be missing here.
const MOST: usize = 24;
/// The part of the processor is that of the last one of these.
const WINDOW: Duration = Duration::from_secs(1);
/// The core counts so many cycles in a microsecond, and none while it sleeps.
const MICROSECOND: u64 = 64;

/// One task, as it was in the last second.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Task {
    pub name: &'static str,
    /// Who asks is always this one.
    pub is_running: bool,
    /// In tenths of a percent.
    pub processor: u16,
}

#[derive(Clone, Copy)]
struct Known {
    id: TaskId,
    name: &'static str,
    /// In cycles, since the window began.
    busy: u32,
    processor: u16,
}

struct Table {
    /// In the order in which they started.
    tasks: [Option<Known>; MOST],
    running: Option<TaskId>,
    /// When its turn began, by the counter of cycles.
    since: u32,
    began: Instant,
}

static TABLE: CriticalSectionMutex<Table> =
    CriticalSectionMutex::new(Table { tasks: [None; MOST], running: None, since: 0, began: Instant::MIN });

/// The tasks by the order in which they started, and none after the last.
pub fn task(at: usize) -> Option<Task> {
    TABLE.lock(|table| {
        let known = (*table.tasks.get(at)?)?;
        let Known { id, name, processor, .. } = known;
        Some(Task { name, is_running: table.running == Some(id), processor })
    })
}

/// For how much of the last second no task ran, in tenths of a percent.
pub fn idle() -> u16 {
    let busy = TABLE.lock(|table| table.tasks.iter().flatten().map(|task| task.processor).sum::<u16>());
    1000_u16.saturating_sub(busy)
}

struct Counts;

impl Trace for Counts {
    fn poll_start(_: ExecutorId) {
        let now = Instant::now();
        TABLE.lock(|table| {
            let passed = now.saturating_duration_since(table.began);
            if passed < WINDOW {
                return;
            }
            table.began = now;
            for task in table.tasks.iter_mut().flatten() {
                let part = u64::from(task.busy) * 1000 / (passed.as_micros() * MICROSECOND);
                (task.busy, task.processor) = (0, part.min(1000) as u16);
            }
        });
    }

    fn task_new(_: ExecutorId, task: TaskRef) {
        let name = task.metadata().name().unwrap_or_default();
        TABLE.lock(|table| {
            if let Some(place) = table.tasks.iter_mut().find(|place| place.is_none()) {
                *place = Some(Known { id: task.id(), name, busy: 0, processor: 0 });
            }
        });
    }

    fn task_end(_: ExecutorId, task: TaskRef) {
        TABLE.lock(|table| {
            let ended = |place: &Option<Known>| place.is_some_and(|known| known.id == task.id());
            if let Some(at) = table.tasks.iter().position(ended) {
                table.tasks[at..].rotate_left(1);
                table.tasks[MOST - 1] = None;
            }
        });
    }

    fn task_exec_begin(_: ExecutorId, task: TaskRef) {
        TABLE.lock(|table| (table.running, table.since) = (Some(task.id()), DWT::cycle_count()));
    }

    fn task_exec_end(_: ExecutorId, task: TaskRef) {
        TABLE.lock(|table| {
            table.running = None;
            let took = DWT::cycle_count().wrapping_sub(table.since);
            if let Some(known) = table.tasks.iter_mut().flatten().find(|known| known.id == task.id()) {
                known.busy = known.busy.saturating_add(took);
            }
        });
    }

    fn task_ready_begin(_: ExecutorId, _: TaskRef) {}
    fn executor_idle(_: ExecutorId) {}
    fn idle() {}
    fn task_name_set(_: TaskRef, _: &'static str) {}
    fn task_priority_set(_: TaskRef, _: u8) {}
    fn task_deadline_set(_: TaskRef, _: u64) {}
}

trace_impl!(Counts);
