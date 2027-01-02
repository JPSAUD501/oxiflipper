// SPDX-License-Identifier: GPL-3.0-only

//! What a person reads. A sentence is there in every language or it does not compile, and one that nothing shows is a
//! warning, because each is a constant of its own.

use oxiflipper_design::{Text, Turn};
use oxiflipper_packed::{Letters, Pack, Room, Rows, Texts};
use oxiflipper_stays::Stays;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Language {
    English,
    Portuguese,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Portuguese];

    /// Its name in the language itself, so a person finds it whatever the current one is.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Portuguese => "Português",
        }
    }
}

/// The same words in both languages, English first. A sentence is always one of these, whole: never put one together
/// from pieces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Both(pub &'static str, pub &'static str);

impl Both {
    /// There once, or each place that says something would choose for itself.
    #[inline(never)]
    pub const fn of(&self, language: Language) -> &'static str {
        match language {
            Language::English => self.0,
            Language::Portuguese => self.1,
        }
    }

    /// Into a table of [`Rows`], where what is the same in both languages is there once.
    pub const fn write<const ROOM: usize>(self, to: &mut Pack<ROOM>) {
        assert!(!self.1.is_empty() || self.0.is_empty(), "nothing for the second would be read as the first");
        to.text(self.0);
        to.text(if is_same(self) { "" } else { self.1 });
    }

    /// As [`Both::write`] put it there.
    #[inline(never)]
    pub const fn read(rows: &mut Rows) -> Self {
        let (english, portuguese) = (rows.text(), rows.text());
        Self(english, if portuguese.is_empty() { english } else { portuguese })
    }
}

/// Says words in the language of the person. What the firmware says itself lies there in pairs of letters, and a picture
/// has a room where they are whole for as long as it is shown.
#[derive(Clone, Copy)]
pub struct Voice<'a> {
    pub language: Language,
    room: &'a dyn Room,
}

impl<'a> Voice<'a> {
    /// For all words of one picture, without the rows of its list. What takes the most is a question with all its keys.
    pub const ROOM: usize = 384;

    pub const fn new(language: Language, room: &'a dyn Room) -> Self {
        Self { language, room }
    }

    pub fn say(self, words: impl Spoken) -> &'a str {
        words.within(self)
    }

    /// For one row of a list, which comes as often as the list wants to know of it: its words are gone after it.
    pub fn lend(self, mut to: impl FnMut(Voice<'_>)) {
        self.room.lend(&mut |room| to(Voice { room, ..self }));
    }
}

/// Words that are ours: [`Both`], or a name from a [`words!`](crate::words!) or an [`always!`](crate::always!) list.
pub trait Spoken {
    fn within(self, voice: Voice<'_>) -> &str;
}

impl Spoken for Both {
    fn within(self, voice: Voice<'_>) -> &str {
        self.of(voice.language)
    }
}

/// [`Both`], with the letters themselves, for what is kept: the words of an area are gone with its code. Where an area
/// knows of only a few causes, it keeps which one it is, which is smaller.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Words([Text<80>; 2]);

impl<Said: Spoken + Copy> From<Said> for Words {
    fn from(words: Said) -> Self {
        Self(Language::ALL.map(|language| {
            let mut letters = [0; 120];
            let room = Letters::new(&mut letters);
            let words = words.within(Voice::new(language, &room));
            let kept = Text::of(words);
            debug_assert!(kept.as_str() == words, "it is too long to keep");
            kept
        }))
    }
}

impl Words {
    pub fn of(&self, language: Language) -> &str {
        match language {
            Language::English => self.0[0].as_str(),
            Language::Portuguese => self.0[1].as_str(),
        }
    }
}

/// The words of a [`words!`](crate::words!) list.
#[doc(hidden)]
pub struct Packed {
    pub rows: Rows,
    /// Where every one of [`STEP`] begins. The others are a few texts from there.
    pub starts: &'static [u16],
}

const STEP: usize = 8;

/// What is the same in both languages is there once.
const fn is_same(both: Both) -> bool {
    let (one, other) = (both.0.as_bytes(), both.1.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == one.len() && at == other.len()
}

impl Packed {
    #[inline(never)]
    pub fn get(&self, at: usize, language: Language) -> &'static str {
        let start = self.starts.get(at / STEP).copied().unwrap_or(u16::MAX);
        let mut rows = self.rows.from(start.into());
        for _ in 0..at % STEP {
            Both::read(&mut rows);
        }
        Both::read(&mut rows).of(language)
    }

    pub const fn write<const ROOM: usize>(words: &Both, to: &mut Pack<ROOM>) {
        words.write(to);
    }

    pub const fn count(words: usize) -> usize {
        words.div_ceil(STEP)
    }

    pub const fn starts<const COUNT: usize>(all: Rows) -> [u16; COUNT] {
        let (mut starts, mut rows, mut at) = ([0; COUNT], all, 0);
        while !rows.is_over() {
            if at % STEP == 0 {
                let start = all.left() - rows.left();
                assert!(start < u16::MAX as usize, "the list is too long, so make two of it");
                starts[at / STEP] = start as u16;
            }
            Both::read(&mut rows);
            at += 1;
        }
        starts
    }
}

/// Makes a list of what an area says, each with a name of its own. A [`Both`] takes 16 bytes wherever it is used, before
/// its letters. A name from a list takes one or two, and a little more than 2 in the list, so an area with many words is
/// KBs smaller. What says one of them has the whole list with it: what stays in the firmware and what comes from the card
/// have lists of their own.
///
/// ```
/// use oxiflipper_ui::{Both, Language, words, words::common};
///
/// words! {
///     enum Word {
///         OPEN = common::OPEN,
///         STATE = Both("State", "Estado"),
///     }
/// }
///
/// assert_eq!([OPEN.of(Language::English), STATE.of(Language::Portuguese)], ["Open", "Estado"]);
/// ```
#[macro_export]
macro_rules! words {
    ($(#[$about:meta])* $vis:vis enum $Word:ident { $($(#[$note:meta])* $NAME:ident = $words:expr,)+ }) => {
        $(#[$about])*
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $Word {
            $($(#[$note])* $NAME,)+
        }
        #[allow(unused_imports)]
        $vis use $Word::*;

        impl $Word {
            const ALL: &'static [$crate::Both] = &[$($words),+];

            #[inline(never)]
            $vis fn of(self, language: $crate::Language) -> &'static str {
                use $crate::words::Packed;
                const ROWS: $crate::Rows = $crate::packed!(Packed::write, $Word::ALL);
                static WORDS: Packed =
                    Packed { rows: ROWS, starts: &Packed::starts::<{ Packed::count($Word::ALL.len()) }>(ROWS) };
                WORDS.get(self as usize, language)
            }

            /// For what wants a [`Both`], and only in a constant: elsewhere it brings a second list with it.
            #[allow(dead_code)]
            $vis const fn both(self) -> $crate::Both {
                Self::ALL[self as usize]
            }
        }

        impl $crate::words::Spoken for $Word {
            fn within(self, voice: $crate::Voice<'_>) -> &str {
                self.of(voice.language)
            }
        }
    };
}

/// All texts of an [`always!`](crate::always!) list, where an empty one in the second language is the same as in English.
#[doc(hidden)]
pub const fn flat<const TEXTS: usize>(words: &[Both]) -> [&'static str; TEXTS] {
    let (mut texts, mut at) = ([""; TEXTS], 0);
    while at < words.len() {
        let Both(english, portuguese) = words[at];
        assert!(!portuguese.is_empty() || english.is_empty(), "nothing for the second would be read as the first");
        texts[2 * at] = english;
        texts[2 * at + 1] = if is_same(words[at]) { "" } else { portuguese };
        at += 1;
    }
    texts
}

#[doc(hidden)]
#[inline(never)]
pub fn read<'a>(texts: &Texts, at: usize, voice: Voice<'a>) -> &'a str {
    let (english, portuguese) = (2 * at, 2 * at + 1);
    let is_english = voice.language == Language::English || texts.is_empty_at(portuguese);
    voice.room.read(texts, if is_english { english } else { portuguese })
}

/// The same as [`words!`](crate::words!), for what is in the firmware and never on the card: the words lie in pairs of
/// letters, which takes half, and a [`Voice`] says them.
///
/// ```
/// use oxiflipper_ui::{Both, Language, Voice, always, packed::Letters, words::common};
///
/// always! {
///     enum Always {
///         OPEN = common::OPEN,
///         STATE = Both("State", "Estado"),
///     }
/// }
///
/// let mut letters = [0; 32];
/// let room = Letters::new(&mut letters);
/// let voice = Voice::new(Language::Portuguese, &room);
/// assert_eq!([voice.say(OPEN), voice.say(STATE)], ["Abrir", "Estado"]);
/// ```
#[macro_export]
macro_rules! always {
    ($(#[$about:meta])* $vis:vis enum $Word:ident { $($(#[$note:meta])* $NAME:ident = $words:expr,)+ }) => {
        $(#[$about])*
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $Word {
            $($(#[$note])* $NAME,)+
        }
        #[allow(unused_imports)]
        $vis use $Word::*;

        impl $Word {
            const ALL: &'static [$crate::Both] = &[$($words),+];

            /// For what wants a [`Both`], and only in a constant: elsewhere it brings the words with it as they are.
            #[allow(dead_code)]
            $vis const fn both(self) -> $crate::Both {
                Self::ALL[self as usize]
            }
        }

        impl $crate::words::Spoken for $Word {
            #[inline(never)]
            fn within(self, voice: $crate::Voice<'_>) -> &str {
                static TEXTS: $crate::packed::Texts = $crate::packed::texts!(
                    $crate::pairs::PAIRS,
                    $crate::words::flat::<{ 2 * $Word::ALL.len() }>($Word::ALL)
                );
                $crate::words::read(&TEXTS, self as usize, voice)
            }
        }
    };
}

/// What more than one area says, so that all of them say it the same way.
pub mod common {
    use super::Both;

    pub const OPEN: Both = Both("Open", "Abrir");
    pub const CHANGE: Both = Both("Change", "Mudar");
    pub const USE: Both = Both("Use", "Usar");
    pub const SEND: Both = Both("Send", "Enviar");
    /// What leaves a screen that has nothing more to be done on it.
    pub const DONE: Both = Both("Done", "Pronto");
    /// What Back does while something goes on.
    pub const STOP: Both = Both("Stop", "Parar");
    pub const TRY_AGAIN: Both = Both("Try again", "Repetir");
    pub const CLOSE: Both = Both("Close", "Fechar");
    pub const GOT_IT: Both = Both("Got it", "Entendi");
    pub const NEVER: Both = Both("Never", "Nunca");
    pub const NO: Both = Both("No", "Não");
    pub const KEEP: Both = Both("Keep", "Manter");
    pub const ALLOW: Both = Both("Allow", "Permitir");
    pub const DETAILS: Both = Both("Details", "Detalhes");
    /// What stands in the place of what is on its way.
    pub const OPENING: Both = Both("Opening", "Abrindo");
    pub const ALLOWED: Both = Both("Allowed", "Permitido");
    /// Whoever asked did not wait for the answer.
    pub const EXPIRED: Both = Both("Expired", "Expirou");
    pub const FAILED: Both = Both("Failed", "Falhou");
    /// The switch at the end of a page that can be one of the favorites, and what it is called where that has no room.
    pub const IN_FAVORITES: Both = Both("In favorites", "Nos favoritos");
    pub const FAVORITE: Both = Both("Favorite", "Favorito");
    /// The last row of a list that has more than there is room for, and what is said when nothing more fits.
    pub const NOT_ALL: Both = Both("List is full", "Lista cheia");
    /// The device puts away by itself what it can. This is for when all that is open has something to lose, which is only
    /// for the person to decide.
    pub const TOO_MANY: Both = Both("Too much is open", "Muita coisa aberta");
    pub const GO_BACK_A_FEW: Both = Both("Go back a few screens and try again", "Volte algumas telas e tente de novo");
    /// The same, where there is only room for the way out.
    pub const GO_BACK_FIRST: Both = Both("Go back first", "Volte antes");
    /// Parts of the firmware that the card does not have any more.
    pub const PUT_BACK: Both = Both("Put back", "Repor");
    /// Nobody knows more than that.
    pub const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
    pub const GO_BACK: Both = Both("Go back and try again", "Volte e tente de novo");
    /// Under the name of this device, for who has to find it on the other one.
    pub const CHOOSE_IN_BLUETOOTH: Both =
        Both("Choose it in Bluetooth on the PC or phone", "Escolha no Bluetooth do PC ou celular");
}

/// What a person reads when the card is in the way, whatever they were doing.
pub mod card {
    use super::Both;

    pub const TITLE: Both = Both("SD card", "Cartão SD");
    pub const MISSING: Both = Both("No SD card", "Sem cartão SD");
    pub const PUT_ONE_IN: Both = Both("Put one in to save things", "Coloque um para salvar");
    pub const GONE: Both = Both("SD card taken out", "Cartão SD retirado");
    pub const PUT_BACK: Both = Both("Put it back to go on", "Coloque de volta para continuar");
    pub const LEAVE: Both = Both("Leave", "Sair");
    pub const NOT_READ: Both = Both("SD card not read", "Cartão SD não lido");
    pub const TRY_ANOTHER: Both =
        Both("Take it out and put it in again, or try another", "Tire e coloque de novo, ou tente outro");
    pub const FULL: Both = Both("The SD card is full", "O cartão SD está cheio");
    pub const DELETE_FIRST: Both = Both("Delete something first", "Apague algo antes");
    /// The switch on its side is set, so nothing can be saved on it.
    pub const LOCKED: Both = Both("The card is locked", "O cartão está travado");
    pub const ONLY_OPENS: Both = Both("It opens things, and saves nothing", "Ele abre as coisas, mas não salva");
}

/// How the device is held.
pub const fn turn(turn: Turn) -> Both {
    match turn {
        Turn::Landscape => Both("Sideways", "Deitado"),
        Turn::LeftHanded => Both("Left hand", "Canhoto"),
        Turn::Portrait => Both("Upright", "Em pé"),
    }
}

/// What the settings of the device are called.
pub const GRIP: Both = Both("Grip", "Posição");
pub const LANGUAGE: Both = Both("Language", "Idioma");
pub const SOUND: Both = Both("Sound", "Som");
pub const VIBRATION: Both = Both("Vibration", "Vibração");
pub const VOLUME: Both = Both("Volume", "Volume");
pub const DISPLAY_LIGHT: Both = Both("Display light", "Luz da tela");
pub const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");
pub const TURN_OFF: Both = Both("Turn off", "Desligar");
