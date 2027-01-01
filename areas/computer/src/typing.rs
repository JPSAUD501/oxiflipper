// SPDX-License-Identifier: GPL-3.0-only

//! The keyboard and the numbers: what each key of the picture is on the computer.

use oxiflipper_design::{
    Cap, Content, Does as Typed, Modifier, Name, Touch, Turn, Typewriter, TypewriterFace, TypewriterWords, View,
};
use oxiflipper_hid::{Key, Modifiers};
use oxiflipper_ui::{Both, Change, Choice, Shown, Sight, Stays};

use crate::{
    Remote,
    settings::{Options, System},
    work::{Does, Held, Keeps, Press},
};

#[derive(Clone, Stays)]
pub struct Typing {
    remote: Remote,
    typewriter: Typewriter,
    /// The signs that it was made for.
    signs: u128,
    /// The key of the computer that is down as long as OK is, with what is held beside it.
    down: Option<(Cap, Modifiers)>,
    /// Another modifier was just told to stay down.
    puts: bool,
    has_num_lock: bool,
}

impl Typing {
    pub fn new(remote: Remote, signs: u128) -> Self {
        let typewriter = match remote {
            Remote::Numbers => Typewriter::numbers(),
            _ => Typewriter::new("", |sign| signs & 1 << (sign as u32 % 128) != 0),
        };
        Self { remote, typewriter, signs, down: None, puts: false, has_num_lock: false }
    }

    /// Another layout has other signs, and then it begins again.
    pub fn knows(&mut self, signs: u128) -> bool {
        let is_other = self.remote == Remote::Keyboard && signs != self.signs;
        if is_other {
            self.signs = signs;
            self.let_go();
        }
        is_other
    }

    /// Whether the picture changed.
    pub fn set_num_lock(&mut self, is_on: bool) -> bool {
        self.typewriter.set_num_lock(is_on);
        core::mem::replace(&mut self.has_num_lock, is_on) != is_on && self.remote == Remote::Numbers
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let words = TypewriterWords {
            space: sight.say(Both("Space", "Espaço")),
            erase: sight.say(Both("Erase", "Apagar")),
            enter: "Enter",
            command: if sight.options.system == System::Mac { "Cmd" } else { "Win" },
        };
        let title = Name(sight.say(self.remote.words()));
        let content = Content::Typewriter(TypewriterFace::new(&self.typewriter, words));
        to.view(self.remote.key(), &View::new(title, content));
    }

    /// None is for Back.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, turn: Turn) -> Option<Change> {
        self.puts = false;
        Some(match self.typewriter.touch(touch, is_ok, turn) {
            Typed::Leaves => return None,
            Typed::Down(cap, with) => {
                let with = Modifier::ALL.into_iter().filter(|modifier| with.has(*modifier));
                self.down = Some((cap, with.map(of).fold(Modifiers::NONE, |all, one| all | one)));
                Change::Moved
            }
            Typed::Up(_) => {
                self.down = None;
                Change::Moved
            }
            Typed::Keeps(_) => {
                self.puts = true;
                Change::Sent
            }
            Typed::LetsGo(_) => Change::Moved,
            Typed::Nothing if matches!(touch, Touch::Release(_)) => Change::Stay,
            Typed::Nothing => Change::Moved,
        })
    }

    pub const fn is_held(&self) -> bool {
        self.down.is_some()
    }

    /// Lets go of the key, and says whether one was down.
    pub fn stop(&mut self) -> bool {
        self.puts = false;
        self.down.take().is_some()
    }

    pub const fn is_over(&mut self) {
        self.puts = false;
    }

    /// What was to stay down came up behind this screen. It begins again, so that no key says that it is down.
    pub fn let_go(&mut self) -> bool {
        let has_num_lock = self.has_num_lock;
        *self = Self::new(self.remote, self.signs);
        self.set_num_lock(has_num_lock);
        true
    }

    pub fn does(&self) -> Does {
        let kept = Modifier::ALL.into_iter().filter(|modifier| self.typewriter.modifiers().is_kept(*modifier));
        let keeps = Keeps::keys(kept.map(of).fold(Modifiers::NONE, |all, one| all | one));
        match self.down {
            Some((cap, with)) => Does::Holds { press: press(cap, with), keeps, how: Held::Down, for_ms: 0 },
            None if self.puts => Does::Puts(keeps),
            None => Does::Waits { keeps },
        }
    }
}

const fn of(modifier: Modifier) -> Modifiers {
    match modifier {
        Modifier::Shift => Modifiers::LEFT_SHIFT,
        Modifier::Control => Modifiers::LEFT_CTRL,
        Modifier::Alt => Modifiers::LEFT_ALT,
        Modifier::Command => Modifiers::LEFT_GUI,
    }
}

fn press(cap: Cap, with: Modifiers) -> Press {
    // The numbers are those of page 7 of USB's HID Usage Tables.
    const fn pad(usage: u8) -> Key {
        match Key::new(usage) {
            Some(key) => key,
            None => Key::NUM_LOCK,
        }
    }
    let key = match cap {
        // Which key it is depends on the layout of the computer.
        Cap::Sign(sign) => return Press::Sign(with, sign),
        Cap::Space => Key::SPACE,
        Cap::Erase => Key::BACKSPACE,
        Cap::Enter => Key::ENTER,
        Cap::Escape => Key::ESCAPE,
        Cap::Tab => Key::TAB,
        Cap::Delete => Key::DELETE,
        Cap::Home => Key::HOME,
        Cap::End => Key::END,
        Cap::PageUp => Key::PAGE_UP,
        Cap::PageDown => Key::PAGE_DOWN,
        Cap::Up => Key::UP,
        Cap::Down => Key::DOWN,
        Cap::Left => Key::LEFT,
        Cap::Right => Key::RIGHT,
        Cap::Function(number) => Key::function(number).unwrap_or(Key::F1),
        Cap::Pad('/') => pad(0x54),
        Cap::Pad('*') => pad(0x55),
        Cap::Pad('-') => pad(0x56),
        Cap::Pad('+') => pad(0x57),
        Cap::PadEnter => pad(0x58),
        Cap::Pad(sign) => match sign.to_digit(10) {
            Some(digit) => Key::keypad(digit as u8).unwrap_or(pad(0x63)),
            None => pad(0x63),
        },
        Cap::NumLock => Key::NUM_LOCK,
    };
    Press::Keys(with, key)
}
