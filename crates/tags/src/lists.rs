// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Action, Content, Icon, List, Row, View};
use oxiflipper_ui::{Both, Card, Language, Shown, Stays, words::common};

const TOOLS: Both = Both("Card tools", "Mais para cartões");
const NEW: Both = Both("New", "Novo");
const UNLOCK: Both = Both("Unlock", "Destravar");
const CHOOSE: Both = Both("Choose", "Escolher");

/// A row that leads to a screen of any of the areas.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    words: Both,
    icon: Option<Icon>,
    /// Its name, as a [`Spot`](oxiflipper_ui::Spot) has it: "rfid.recordings".
    pub screen: &'static str,
    /// What it is to be about, when one screen is for several.
    pub about: &'static str,
}

/// The lists of what few people need, and that are the same for every technology. A row is there from the day that its
/// area has the screen as an entry, so no row leads to nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Doors {
    Tools,
    New,
    Unlock,
}

const fn door(words: Both, icon: Option<Icon>, screen: &'static str, about: &'static str) -> Door {
    Door { words, icon, screen, about }
}

const TOOL_DOORS: &[Door] = &[
    door(NEW, None, "rfid.new", ""),
    door(UNLOCK, None, "rfid.unlock.list", ""),
    door(Both("Recordings", "Gravações"), None, "rfid.recordings", ""),
    door(Both("NFC keys", "Chaves NFC"), None, "nfc.keys", ""),
    door(Both("Hear a reader", "Ouvir leitor"), None, "nfc.door", ""),
];

const NEW_DOORS: &[Door] = &[
    door(Both("125 kHz", "125 kHz"), Some(Icon::Badge), "rfid.add.type", ""),
    door(Both("NFC", "NFC"), Some(Icon::Card), "nfc.add", ""),
    door(Both("Contact key", "Chave"), Some(Icon::Contact), "ibutton.add", ""),
];

const UNLOCK_DOORS: &[Door] = &[
    door(Both("T5577", "T5577"), None, "rfid.unlock.ready", ""),
    door(Both("Amiibo", "Amiibo"), None, "nfc.open.ready", "amiibo"),
    door(Both("Toniebox", "Toniebox"), None, "nfc.open.ready", "toniebox"),
    door(Both("Xiaomi filter", "Filtro Xiaomi"), None, "nfc.open.ready", "xiaomi"),
    door(Both("Other NTAG", "Outro NTAG"), None, "nfc.open", "ntag"),
    door(Both("Other SLIX-L", "Outro SLIX-L"), None, "nfc.open", "slix-l"),
];

impl Doors {
    /// The rows that lead somewhere on this device. `cards` are those of the areas in the menu.
    pub fn open(self, cards: impl Iterator<Item = &'static Card> + Clone) -> impl Iterator<Item = &'static Door> {
        let all = match self {
            Self::Tools => TOOL_DOORS,
            Self::New => NEW_DOORS,
            Self::Unlock => UNLOCK_DOORS,
        };
        all.iter().filter(move |door| {
            let Some((area, entry)) = door.screen.split_once('.') else { return false };
            cards.clone().any(|card| card.name == area && card.entries.iter().any(|known| known.name == entry))
        })
    }

    pub fn show(
        self,
        cards: impl Iterator<Item = &'static Card> + Clone,
        selected: usize,
        to: &mut Shown<'_>,
        language: Language,
    ) {
        let (name, title, action) = match self {
            Self::Tools => ("tools", TOOLS, common::OPEN),
            Self::New => ("new", NEW, CHOOSE),
            Self::Unlock => ("unlock.list", UNLOCK, CHOOSE),
        };
        let action = Action::press(action.of(language));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(door) = self.open(cards.clone()).nth(at) {
                let row = Row::new(door.words.of(language), action);
                show(match door.icon {
                    Some(icon) => row.icon(icon),
                    None => row,
                });
            }
        };
        let list = List { count: self.open(cards.clone()).count(), selected, row: &row, empty: None };
        to.view(name, &View::new(title.of(language), Content::List(list)));
    }
}
