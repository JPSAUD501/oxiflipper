// SPDX-License-Identifier: GPL-3.0-only

use crate::{Around, Commands, Effect, Ends, Hears, Next, Operation, Shell, Wrong};

/// What the [`Shell`] has to know of a command whose arguments are read. All of it can change with each piece that the
/// command does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Called {
    pub effect: Effect,
    /// What the person is asked for on the display each time, whatever they allowed before.
    pub needs_yes: Option<Operation>,
    pub hears: Hears,
    pub ends: Ends,
}

impl Called {
    /// A line that nothing comes of.
    pub const NOTHING: Self = Self { effect: Effect::Open, needs_yes: None, hears: Hears::Stop, ends: Ends::WithPort };

    pub fn of<C: Commands>(run: &C::Run) -> Self {
        Self { effect: C::effect(run), needs_yes: C::needs_yes(run), hears: C::hears(run), ends: C::ends(run) }
    }
}

/// What the [`Shell`] wants done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Read what was [typed](Shell::typed), and say with [`Shell::started`] what came of it. Nothing begins yet, because it
    /// may not be allowed.
    Start,
    /// Do the next short piece of the command [with this](Shell::around), and say with [`Shell::went`] how it went on.
    Next,
    /// The command was stopped, or nobody is there to read. What it turned on goes off.
    Stop,
    /// What a command left on goes off, and what is there for the next one goes: see [`Commands::release`].
    Release,
    /// Nobody is there any more: see [`Commands::leave`].
    Leave,
    /// Give back the [line](Shell::lend_line), which whoever did a piece still had when that was dropped.
    GiveBack,
}

/// Whoever has the commands, and the one of them that runs.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Runner {
    /// Can be dropped where it waits. Nothing began then that [`Act::Stop`] does not end, and what ends something is asked
    /// for again.
    async fn act(&mut self, act: Act, shell: &mut Shell, now: u64);

    /// See [`Commands::rest`].
    fn rest(&mut self, _now: u64) -> Option<u64> {
        None
    }
}

/// The [`Commands`] of an area as a [`Runner`].
pub struct Running<C: Commands> {
    pub commands: C,
    run: Option<C::Run>,
}

impl<C: Commands> Running<C> {
    pub const fn new(commands: C) -> Self {
        Self { commands, run: None }
    }
}

impl<C: Commands> Runner for Running<C> {
    async fn act(&mut self, act: Act, shell: &mut Shell, now: u64) {
        let Self { commands, run } = self;
        match act {
            Act::Start => {
                // What it has is free before the next one asks for it.
                *run = None;
                let (command, mut arguments) = shell.typed();
                let started = match command {
                    Some(command) => commands.start(command, &mut arguments).await,
                    None => {
                        let line = arguments.rest();
                        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
                        commands.other(name, oxiflipper_terminal::trim(rest)).ok_or(Wrong::Unknown)
                    }
                };
                let left = arguments.rest().len();
                let called = started.map(|started| Called::of::<C>(run.insert(started)));
                return shell.started(called, left, now);
            }
            Act::Next => {
                let Some(run) = run else { return };
                let (heard, mut page) = shell.around();
                let next = commands.next(run, Around { now, heard, page: &mut page }).await;
                let length = page.len();
                shell.went(next, Called::of::<C>(run), length);
                if !matches!(next, Next::Done | Next::Keeps) {
                    return;
                }
            }
            Act::Stop => {
                if let Some(run) = run {
                    commands.stop(run).await;
                }
            }
            Act::Release => return commands.release().await,
            Act::GiveBack => return,
            Act::Leave => commands.leave().await,
        }
        *run = None;
    }

    fn rest(&mut self, now: u64) -> Option<u64> {
        // The person may have said no to it.
        self.run = None;
        self.commands.rest(now)
    }
}
