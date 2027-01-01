// SPDX-License-Identifier: GPL-3.0-only

//! Which settings are other ones, for the programs that follow what changes. The pages of each area write their settings
//! as fields, so nobody else knows it.

use oxiflipper_design::Text;
use oxiflipper_ui::{App, Shell};

/// The alarms have operations of their own, and what they are kept as says nothing to anybody.
pub(crate) const ALARMS: &str = "alarms";
/// Longer than the name of any setting with its group.
pub(crate) type Key = Text<48>;

pub enum Changed<'a> {
    /// With its value now.
    Setting { key: &'a str, value: &'a str },
    /// The list of them.
    Alarms,
}

/// All settings as they were when somebody last looked, each in short.
pub struct News {
    known: [u32; Self::MOST],
}

impl News {
    /// More than all areas have together, and `crates/catalog` proves it.
    pub const MOST: usize = 208;

    /// They are news from here on. Make it once the settings of the person are there.
    pub fn new<A: App>(shell: &Shell<A>) -> Self {
        let mut news = Self { known: [0; Self::MOST] };
        news.look(shell, &mut |_| {});
        news
    }

    /// Tells what is another one since the last time. Going over all of them takes a moment, so call it whenever
    /// [`Shell::has_settings_to_keep`] says that they changed. A person who goes through the values of one is done then.
    pub fn look<A: App>(&mut self, shell: &Shell<A>, tell: &mut dyn FnMut(Changed<'_>)) {
        let mut places = self.known.iter_mut();
        let mut has_other_alarms = false;
        shell.each_setting(&mut |group, setting| {
            let Some(known) = places.next() else { return };
            let now = in_short(setting.now);
            if core::mem::replace(known, now) == now {
                return;
            }
            if group == ALARMS {
                has_other_alarms = true;
            } else {
                let key = Key::from_format(format_args!("{group}.{}", setting.key));
                tell(Changed::Setting { key: key.as_str(), value: setting.now });
            }
        });
        if has_other_alarms {
            tell(Changed::Alarms);
        }
    }
}

/// FNV-1a.
fn in_short(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |sum, byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}
