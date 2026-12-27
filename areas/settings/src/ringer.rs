// SPDX-License-Identifier: GPL-3.0-only

//! When an alarm rings, and what comes of it. The screen that rings is of the shell, and the clock is of whoever has it.

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{
    App, Arrival, Guest, Reply, Shell,
    settings::{Alarm, Alarms, Days},
};

use crate::say;

/// How long one that was put off is quiet, in minutes. As in Momentum.
const LATER: u32 = 9;
const MINUTE: u32 = 60_000;

/// Rings the alarms of the device. There is one of it, and it hears of the time as often as the shell does.
pub struct Ringer {
    guest: &'static dyn Guest,
    /// The last minute that it looked at, so that no alarm rings twice in it.
    looked: Option<Stamp>,
    rings: Option<Rings>,
    /// Those that were put off, as the settings have them, and when each one rings again. That is an instant, so nothing
    /// that somebody does to the clock changes how long it is quiet. One that was changed or deleted is not found there
    /// any more, and does not ring.
    quiet: [Option<(Alarm, u32)>; Alarms::MOST],
}

struct Rings {
    alarm: Alarm,
    /// The time that its screen says.
    at: (u8, u8),
    /// There is none while too much else waits for the person.
    number: Option<u32>,
}

/// The time of day, in minutes.
fn minute_of(now: Stamp) -> u32 {
    u32::from(now.hour) * 60 + u32::from(now.minute)
}

impl Ringer {
    /// With the screen that it rings on.
    pub const fn new(guest: &'static dyn Guest) -> Self {
        Self { guest, looked: None, rings: None, quiet: [None; Alarms::MOST] }
    }

    /// Call it after every [`Shell::tick`], with what the clock of the person says, and not before that clock was set.
    pub fn tick<A: App>(&mut self, shell: &mut Shell<A>, now: Stamp) {
        self.hear(shell, now);
        self.follow_clock(shell, now);
        let minute = Stamp { second: 0, ..now };
        let is_new = self.looked.replace(minute) != Some(minute);
        let today = say::weekday(now);
        let is_due = |alarm: &Alarm| {
            is_new
                && alarm.is_on
                && (alarm.hour(), alarm.minute()) == (now.hour, now.minute)
                && (alarm.days == Days::NONE || alarm.days.has(today))
        };
        let due = shell.settings.alarms.iter().find(is_due).map(|alarm| (alarm, (alarm.hour(), alarm.minute())));
        if let Some((alarm, at)) = due.or_else(|| self.wake(shell)) {
            // The one before had its time, and the display says one time.
            if let Some(before) = self.rings.take() {
                before.number.into_iter().for_each(|number| shell.withdraw(number));
                rest(shell, before.alarm);
            }
            self.rings = Some(Rings { alarm: alarm.put_off(None), at, number: None });
        }
        if let Some(Rings { at: (hour, minute), number: number @ None, .. }) = &mut self.rings {
            let time = say::time(*hour, *minute, &shell.settings.clock);
            let arrival = Arrival::new(self.guest).about(time.as_str());
            *number = arrival.and_then(|arrival| shell.come(arrival).ok());
        }
    }

    /// The time that the one that rings now was set to, for the programs that follow what changes.
    pub fn rings(&self) -> Option<(u8, u8)> {
        self.rings.as_ref().map(|rings| rings.at)
    }

    /// Stops the one that rings, or puts it off, for a program. Gives how many minutes there are until it rings again.
    pub(crate) fn answer<A: App>(
        &mut self,
        shell: &mut Shell<A>,
        is_later: bool,
        now: Stamp,
    ) -> Result<u32, ProblemCode> {
        // What the person said by now counts more.
        self.hear(shell, now);
        let number = self.rings.as_ref().and_then(|rings| rings.number).ok_or(ProblemCode::NotFound)?;
        shell.withdraw_for_program(number)?;
        Ok(if self.end(shell, is_later, now) { LATER } else { 0 })
    }

    fn hear<A: App>(&mut self, shell: &mut Shell<A>, now: Stamp) {
        let Some(number) = self.rings.as_ref().and_then(|rings| rings.number) else { return };
        if let Some((_, reply)) = shell.reply(|one| one == number) {
            self.end(shell, reply == Reply::No, now);
        }
    }

    /// It rings no more. Gives whether it will again.
    fn end<A: App>(&mut self, shell: &mut Shell<A>, is_later: bool, now: Stamp) -> bool {
        let Some(Rings { alarm, .. }) = self.rings.take() else { return false };
        let is_put_off = is_later && self.put_off(shell, alarm, now);
        rest(shell, alarm);
        is_put_off
    }

    fn put_off<A: App>(&mut self, shell: &mut Shell<A>, alarm: Alarm, now: Stamp) -> bool {
        let to = alarm.put_off(Some(((minute_of(now) + LATER) % say::DAY) as u16));
        let Some(place) = self.quiet.iter_mut().find(|place| place.is_none()) else { return false };
        // Somebody may have deleted it while it rang.
        let is_there = change(shell, alarm, to);
        if is_there {
            *place = Some((to, shell.now().wrapping_add(LATER * MINUTE)));
        }
        is_there
    }

    /// One whose quiet is over, with the time that it said.
    fn wake<A: App>(&mut self, shell: &mut Shell<A>) -> Option<(Alarm, (u8, u8))> {
        let now = shell.now();
        let is_over = |place: &&mut Option<(Alarm, u32)>| {
            place.is_some_and(|(_, until)| until.wrapping_sub(now).cast_signed() <= 0)
        };
        let (alarm, _) = self.quiet.iter_mut().find(is_over)?.take()?;
        change(shell, alarm, alarm.put_off(None));
        Some((alarm, alarm.again()?))
    }

    /// Forgets those that are not there as they were, and says the right time for the others when somebody set the clock.
    fn follow_clock<A: App>(&mut self, shell: &mut Shell<A>, now: Stamp) {
        for place in &mut self.quiet {
            let Some((alarm, until)) = *place else { continue };
            if !shell.settings.alarms.iter().any(|one| one == alarm) {
                *place = None;
                continue;
            }
            let left = until.wrapping_sub(shell.now()).cast_signed().max(0).cast_unsigned();
            // The clock says whole seconds, so up to one of them is missing.
            let at = (minute_of(now) + (u32::from(now.second) * 1_000 + left + 999) / MINUTE) % say::DAY;
            let said = alarm.again().map_or(at, |(hour, minute)| u32::from(hour) * 60 + u32::from(minute));
            // The two do not beat together, so one minute is no other time.
            if (at + say::DAY - said + 1) % say::DAY > 2 {
                let to = alarm.put_off(Some(at as u16));
                change(shell, alarm, to);
                *place = Some((to, until));
            }
        }
    }
}

/// Puts another one in its place, if it is still there.
fn change<A: App>(shell: &mut Shell<A>, alarm: Alarm, to: Alarm) -> bool {
    let alarms = &mut shell.settings.alarms;
    let at = alarms.iter().position(|one| one == alarm);
    at.and_then(|at| alarms.put(Some(at), to)).is_some()
}

/// Turns off what rings only once and has done so. More than one can be for the same time.
fn rest<A: App>(shell: &mut Shell<A>, alarm: Alarm) {
    let is_over = |one: &Alarm| {
        one.is_on
            && one.days == Days::NONE
            && one.again().is_none()
            && (one.hour(), one.minute()) == (alarm.hour(), alarm.minute())
    };
    let alarms = shell.settings.alarms;
    for one in alarms.iter().filter(is_over) {
        change(shell, one, one.turned());
        shell.changed_by_itself();
    }
}
