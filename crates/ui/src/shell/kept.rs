// SPDX-License-Identifier: GPL-3.0-only

//! All settings as one list, of the device and of its areas: a program reads and changes them there, and whoever keeps
//! them in a file goes through the same.

use oxiflipper_design::Text;
use oxiflipper_files::{Data, Field, Line, Writer};
use oxiflipper_protocol::oxi::ProblemCode;

use super::{Digest, Scene, Shell};
use crate::{
    app::App,
    options::{Groups as _, LONGEST, Setting, Unset},
    work::By,
};

/// How long after a key the settings are kept, in milliseconds. Whoever goes through the values of one writes it once.
const SETTLED: u32 = 2_000;
/// The name of a setting with that of its group, in bytes.
const NAME: usize = 48;
/// A line of the file, with the colon and its end.
const LINE: usize = NAME + LONGEST + 4;

impl<A: App> Shell<A> {
    /// Gives each setting with the name of its group.
    pub fn each_setting(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>)) {
        self.settings.each(give);
        self.app.options().each(give);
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

    /// A line of the file where they are kept, or nothing after the last. Only what is not as it came is in there, so that
    /// a better first value in a later version gets to whoever never touched it.
    pub fn setting_to_keep(&self, at: usize) -> Option<Text<LINE>> {
        let (mut count, mut found) = (0, None);
        self.each_setting(&mut |group, setting| {
            if setting.now == setting.first {
                return;
            }
            if count == at {
                let name = Text::<NAME>::from_format(format_args!("{group}.{}", setting.key));
                let mut bytes = [0; LINE];
                let length = Writer::new([Line::Field(name.as_str(), Data::Text(setting.now))]).fill(&mut bytes);
                found = str::from_utf8(&bytes[..length]).ok().and_then(Text::whole);
            }
            count += 1;
        });
        found
    }

    /// Takes a line of that file back, when the device starts. One that this version does not know, or whose value it no
    /// longer has, changes nothing.
    pub fn bring_back(&mut self, field: &Field<'_>) {
        if let Ok(value) = field.value.text() {
            let _ = self.set(field.key, Some(value), By::Person);
            self.is_stale = true;
        }
        self.kept = self.settings_in_short();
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

    pub(super) fn settings_in_short(&self) -> u32 {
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
