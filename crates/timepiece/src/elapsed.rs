// SPDX-License-Identifier: GPL-3.0-only

/// How long something ran, in milliseconds, whoever set the clock meanwhile. It goes by the `now` of an app, which goes
/// round, so it is settled each time that the app is called.
#[derive(Clone, Copy, Default, Debug)]
pub struct Elapsed {
    gone: u32,
    /// Up to when `gone` is right, while it runs.
    since: Option<u32>,
}

impl Elapsed {
    /// It stands still, with this much gone by already.
    pub const fn stopped_at(gone: u32) -> Self {
        Self { gone, since: None }
    }

    pub const fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// As it was when it was settled last.
    pub const fn gone(&self) -> u32 {
        self.gone
    }

    pub const fn start(&mut self, now: u32) {
        self.settle(now);
        self.since = Some(now);
    }

    /// It keeps the part of a second that had gone by.
    pub const fn stop(&mut self, now: u32) {
        self.settle(now);
        self.since = None;
    }

    pub const fn settle(&mut self, now: u32) {
        if let Some(since) = self.since {
            self.gone = self.gone.saturating_add(now.wrapping_sub(since));
            self.since = Some(now);
        }
    }

    /// When the next whole second is over, while it runs.
    pub const fn next_second(&self) -> Option<u32> {
        match self.since {
            Some(since) => Some(since.wrapping_add(1000 - self.gone % 1000)),
            None => None,
        }
    }
}
