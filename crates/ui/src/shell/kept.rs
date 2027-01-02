// SPDX-License-Identifier: GPL-3.0-only

//! All settings as one list, of the device and of its areas: a program reads and changes them there, and whoever keeps
//! them in a file goes through the same.

use oxiflipper_protocol::oxi::ProblemCode;

use super::{Digest, Scene, Shell};
use crate::{
    app::App,
    options::{self, Groups, Known, Setting, Unset, Walk, Words},
    settings::Settings,
    work::By,
};

/// How long after a key the settings are kept, in milliseconds. Whoever goes through the values of one writes it once.
pub(super) const SETTLED: u32 = 2_000;

impl<A: App> Shell<A> {
    /// Gives each setting with the name of its group.
    pub fn each_setting(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>)) {
        self.settings.each(give);
        self.app.options().each(give);
    }

    /// Gives the setting with this name, such as "lock.after". Nobody goes over all of them for one.
    pub fn find_setting(&self, name: &str, give: &mut dyn FnMut(&Setting<'_>)) {
        self.settings.find(name, give);
        self.app.options().find(name, give);
    }

    /// What the person reads for the setting with this name: see [`options::words`].
    pub fn words_of(name: &str) -> Option<&'static Words> {
        options::words::<Settings>(name).or_else(|| A::words_of(name))
    }

    /// Changes a setting for a program, by its whole name: "lock.after". Without a value it gets its first one back. The
    /// display shows that a program did something, as with all that one does.
    pub fn change_for_program(&mut self, name: &str, to: Option<&str>) -> Result<(), Unchanged> {
        self.admit(0).map_err(Unchanged::NotNow)?;
        self.set(name, to, By::Agent).map_err(Unchanged::Unset)?;
        self.acts();
        self.changes = Some(self.now);
        Ok(())
    }

    /// The device changed one of its settings by itself, such as an alarm that rings only once. Whoever keeps them hears
    /// of it as after a key.
    pub fn changed_by_itself(&mut self) {
        (self.changes, self.is_stale) = (Some(self.now), true);
    }

    fn set(&mut self, name: &str, to: Option<&str>, by: By) -> Result<(), Unset> {
        match (self.settings.set(name, to, by), self.app.options_mut()) {
            (Err(Unset::NotFound), Some(options)) => options.set(name, to, by),
            (done, _) => done,
        }
    }

    /// Gives a setting a value that was kept, by its whole name. One that this version does not know, or whose value it no
    /// longer has, changes nothing. It is as the person chose it, so what was kept can be what only the person may change.
    pub fn bring_back(&mut self, name: &str, value: &str) {
        let _ = self.set(name, Some(value), By::Person);
        self.is_stale = true;
    }

    /// Goes over what is known of each, in the order of [`Shell::each_setting`].
    pub fn walk(&self) -> Walk {
        Walk::new([self.settings.groups(), self.app.options().groups()])
    }

    /// As [`Shell::bring_back`], for whoever came to it on a [`Shell::walk`].
    pub fn bring_back_known(&mut self, known: &Known, value: &str) {
        let of: Option<&mut dyn Groups> =
            if known.list == 0 { Some(&mut self.settings) } else { self.app.options_mut() };
        if let Some(of) = of {
            let _ = of.put(known.place, Some(value), By::Person);
        }
        self.is_stale = true;
    }

    /// Whether the settings are to be kept now, which is so when one of them is not as it was kept last, a moment after the
    /// last key and before the device locks or turns off. It gives what to say to [`Shell::settings_are_kept`] when that is
    /// done.
    pub fn has_settings_to_keep(&mut self) -> Option<u32> {
        let since = self.changes.filter(|_| !self.keeper.is_erasing())?;
        let is_leaving = self.is_locked() || matches!(self.scene, Some((Scene::Off, _)));
        if !is_leaving && (self.now.wrapping_sub(since) < SETTLED || self.fingers.keys.is_down()) {
            return None;
        }
        self.settings_to_keep_now()
    }

    /// The same for somebody who waits for it, such as a copy of the settings, so no key keeps it back.
    pub fn settings_to_keep_now(&mut self) -> Option<u32> {
        self.changes.filter(|_| !self.keeper.is_erasing())?;
        let now = self.settings_in_short();
        if now == self.kept {
            self.changes = None;
        }
        self.changes.map(|_| now)
    }

    /// `kept` is from before the first line was read, so a change that came meanwhile is kept next.
    pub fn settings_are_kept(&mut self, kept: u32) {
        self.kept = kept;
    }

    /// All that the settings are now, for [`Shell::settings_are_kept`].
    pub fn settings_in_short(&self) -> u32 {
        let mut digest = Digest::new();
        self.each_setting(&mut |group, setting| {
            [group, setting.key, setting.now].into_iter().for_each(|text| digest.add(text.as_bytes()));
        });
        digest.sum()
    }
}

/// Why a setting stays as it was for a program.
#[derive(Clone, Copy, Debug)]
pub enum Unchanged {
    /// No program may do anything right now.
    NotNow(ProblemCode),
    Unset(Unset),
}
