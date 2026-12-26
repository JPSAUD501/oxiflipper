// SPDX-License-Identifier: GPL-3.0-only

//! The keyboards that a computer can have: those of the firmware, by the name that people know them by, and those that
//! somebody put on the card.

use core::cmp::Ordering;
use oxiflipper_ui::Stays;

use oxiflipper_badusb::BuiltIn;
use oxiflipper_design::Text;
use oxiflipper_ui::{Both, Language};

/// The name of a layout is the name of its file, without the end: "pt-BR".
pub type LayoutName = Text<48>;

const COUNT: usize = BuiltIn::ALL.len();

/// In the order of [`BuiltIn::ALL`].
const NAMES: [Both; COUNT] = [
    Both("US", "US"),
    Both("British", "Britânico"),
    Both("BR-ABNT2", "BR-ABNT2"),
    Both("Portuguese", "Português"),
    Both("Spanish", "Espanhol"),
    Both("Latin", "Latino"),
    Both("French", "Francês"),
    Both("French Mac", "Francês Mac"),
    Both("Belgian", "Belga"),
    Both("Canadian", "Canadense"),
    Both("Swiss FR", "Suíço FR"),
    Both("Swiss DE", "Suíço DE"),
    Both("German", "Alemão"),
    Both("German Mac", "Alemão Mac"),
    Both("Italian", "Italiano"),
    Both("Italian Mac", "Italiano Mac"),
    Both("Dutch", "Holandês"),
    Both("Danish", "Danês"),
    Both("Norwegian", "Norueguês"),
    Both("Swedish", "Sueco"),
    Both("Finnish", "Finlandês"),
    Both("Czech", "Tcheco"),
    Both("Slovak", "Eslovaco"),
    Both("Slovenian", "Esloveno"),
    Both("Croatian", "Croata"),
    Both("Bosnian", "Bósnio"),
    Both("Hungarian", "Húngaro"),
    Both("Turkish", "Turco"),
    Both("Dvorak", "Dvorak"),
    Both("Colemak", "Colemak"),
];

/// What the person calls it. One from the card has only the name of its file.
pub fn called(layout: &str, language: Language) -> &str {
    let layout = if layout.is_empty() { "en-US" } else { layout };
    let ours = BuiltIn::ALL.iter().position(|one| one.name.eq_ignore_ascii_case(layout));
    ours.and_then(|at| NAMES.get(at)).map_or(layout, |name| name.of(language))
}

pub fn is_ours(layout: &str) -> bool {
    layout.is_empty() || BuiltIn::find(layout).is_some()
}

/// Those of the firmware, in the order of their names.
pub fn sorted(language: Language) -> [&'static BuiltIn; COUNT] {
    let mut all = core::array::from_fn(|at| &BuiltIn::ALL[at]);
    all.sort_unstable_by(|one, other| compare(called(one.name, language), called(other.name, language)));
    all
}

fn compare(one: &str, other: &str) -> Ordering {
    one.chars().map(plain).cmp(other.chars().map(plain))
}

/// Without its accent, and small.
fn plain(letter: char) -> char {
    match letter {
        'ã' | 'â' | 'á' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' => 'o',
        'ú' => 'u',
        'ç' => 'c',
        letter => letter.to_ascii_lowercase(),
    }
}

/// Those that are on the card, one to a line, as many as there is room for.
#[derive(Clone, Default, Stays)]
pub struct OnCard {
    whole: Text<256>,
    damaged: Text<96>,
    is_cut: bool,
}

impl OnCard {
    pub fn push(&mut self, name: &str, is_whole: bool) {
        // Those that Momentum puts there are in the firmware.
        if is_ours(name) || self.get().any(|(other, _)| other == name) {
            return;
        }
        let has_room = if is_whole { add(&mut self.whole, name) } else { add(&mut self.damaged, name) };
        self.is_cut |= !has_room;
    }

    /// Each with whether it is a keyboard.
    pub fn get(&self) -> impl Iterator<Item = (&str, bool)> {
        let whole = self.whole.as_str().lines().map(|name| (name, true));
        whole.chain(self.damaged.as_str().lines().map(|name| (name, false)))
    }

    pub fn whole(&self) -> &str {
        self.whole.as_str()
    }

    pub fn damaged(&self) -> &str {
        self.damaged.as_str()
    }

    pub const fn is_cut(&self) -> bool {
        self.is_cut
    }
}

/// Another line, whole or not at all.
fn add<const BYTES: usize>(lines: &mut Text<BYTES>, line: &str) -> bool {
    let between = if lines.as_str().is_empty() { "" } else { "\n" };
    let has_room = lines.as_str().len() + between.len() + line.len() <= BYTES;
    if has_room {
        between.chars().chain(line.chars()).all(|letter| lines.push(letter));
    }
    has_room
}
