// SPDX-License-Identifier: GPL-3.0-only

//! The device as a finder tag: a lost Flipper is found like a lost key, in the network of Apple, Samsung or Tile.
//!
//! The screens are here, and the [`Keeper`], which has the files of the card. The beacon itself goes on without them, so the
//! device keeps it: see [`Finding`](oxiflipper_ports::finding::Finding). Whether it is on is for the shell, which has its
//! mark, its row in the quick panel and what Back ends. It is begun and not finished, so the device does not show it yet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_bluetooth::Address;
use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Detail, Icon, Key, Keyboard, Line, List, Message, Name, Page, Picture, Row,
    Scroll, Signal, Text, Touch, Turn, Typing, View, step,
};
use oxiflipper_files::hex_byte;
use oxiflipper_findmy::{Network, PublicKey, Signal as Heard};
use oxiflipper_ports::{Silent, finding::How};
use oxiflipper_protocol::oxi::{Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Answer, Area, Around, At, Beside, Both, Card, CardTrouble, Change, End, Ending, Errand, Kinds, Lasting, Nature,
    Pick, Returned, Route, Says, Shared, Shown, Sight, Spot, Stays, Step, Title, To, Told, options, options::Number,
    words::common,
};

mod beacon;
mod keeper;
mod work;

pub use beacon::{answer, begin, can_begin, set, turn, wants_card};
pub use keeper::{Keeper, Parts, Watching};
pub use work::{Found, New, Owner, Put, Source, Standing, Work, Wrong};

const FIND: Both = Both("Find the Flipper", "Achar o Flipper");
const ADD: Both = Both("Add", "Adicionar");
const ACTIVE: Both = Both("Active", "Ativo");
const PAUSED: Both = Both("Paused", "Pausado");
const TURN_ON: Both = Both("Turn on", "Ligar");
const TURN_OFF: Both = Both("Turn off", "Desligar");
const KEEP_ON: Both = Both("Keep on", "Deixar ligado");
const CANNOT: Both = Both("Cannot", "Não dá");
const WHY: Both = Both("Why", "Por quê");
const GO_BACK: Both = Both("Go back", "Voltar");
const CHOOSE: Both = Both("Choose", "Escolher");
const LOOK_AT_CARD: Both = Both("Look at the SD card", "Veja o cartão SD");
const NETWORK: Both = Both("Network", "Rede");
const EVERY: Both = Both("Send every", "Enviar a cada");
const STRENGTH: Both = Both("Strength", "Força");
const SHOW_ADDRESS: Both = Both("Show address", "Ver endereço");
const ADDRESS: Both = Both("Address", "Endereço");
const HIDDEN: Both = Both("Hidden", "Oculto");
const SHOW: Both = Both("Show", "Ver");
const HIDE: Both = Both("Hide", "Ocultar");
const TAG: Both = Both("Finder tag", "Rastreador");
const REPLACE: Both = Both("Change", "Trocar");
const HELP: Both = Both("Help", "Ajuda");
const FROM_FILE: Both = Both("From a file", "De um arquivo");
const HELP_SAYS_HOW: Both = Both("Help says how to make one", "A Ajuda diz como fazer um");
const TYPE_IT: Both = Both("Type it", "Digitar");
const DATA: Both = Both("What it sends", "O que ele envia");
const READING: Both = Both("Reading", "Lendo");
const SAVING: Both = Both("Saving", "Salvando");
const SAVED: Both = Both("Saved", "Salvo");
const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");

const HELP_TEXT: Both = Both(
    concat!(
        "Phones that pass by hear this Flipper and tell the network where it was. You see it on a map, on your phone or ",
        "computer.\n\n",
        "Once active, it goes on when you leave this screen. To turn it off, come back here or hold Back.\n\n",
        "Apple: on a computer, run \"oxi find keys\". It makes a .keys file for here and keeps the secret part there. ",
        "With it you see the map in Macless Haystack or OpenHaystack.\n\n",
        "Samsung and Tile: this copies a finder tag that is yours. In the phone app nRF Connect, save what it sends and ",
        "put the file in apps_data/findmy. Keep the original off. The copy stops being found when the network gives the ",
        "original another number.\n\n",
        "Who hears the same key again and again can tell that you pass by. A file with several keys changes between them ",
        "every 15 minutes.\n\n",
        "After FindMy Flipper, by Matthew KuKanich. Thanks to Chapoly1305, WillyJL, OpenHaystack and the testers.",
    ),
    concat!(
        "Celulares que passam perto ouvem este Flipper e contam à rede onde ele estava. Você vê no mapa, no celular ou ",
        "computador.\n\n",
        "Depois de ativo, ele continua quando você sai desta tela. Para desligar, volte aqui ou segure Voltar.\n\n",
        "Apple: no computador, rode \"oxi find keys\". Ele faz um arquivo .keys para cá e guarda a parte secreta lá. Com ",
        "ela você vê o mapa no Macless Haystack ou OpenHaystack.\n\n",
        "Samsung e Tile: isto copia um rastreador que é seu. No app nRF Connect, salve o que ele envia e ponha o arquivo ",
        "em apps_data/findmy. Deixe o original desligado. A cópia deixa de ser achada quando a rede dá outro número ao ",
        "original.\n\n",
        "Quem ouve sempre a mesma chave percebe que você passa. Um arquivo com várias chaves troca entre elas a cada 15 ",
        "minutos.\n\n",
        "Com base no FindMy Flipper, de Matthew KuKanich. Obrigado a Chapoly1305, WillyJL, OpenHaystack e quem testou.",
    ),
);

/// Of the scenes.
const KEY: PublicKey = PublicKey([
    0x01, 0x5E, 0x09, 0x77, 0xAB, 0x20, 0x5B, 0x1C, 0x92, 0x44, 0xD0, 0x3E, 0x67, 0xF8, 0x15, 0xA9, 0x3C, 0x70, 0xE2,
    0x8B, 0x46, 0xBD, 0x31, 0x9F, 0x02, 0xC7, 0x58, 0x6A,
]);

/// Digits, two for each byte.
const ADDRESS_DIGITS: usize = 12;
/// Of Tile, and of the others.
const DATA_DIGITS: &[usize] = &[42, 62];

options! {
    /// Momentum keeps the same in its file, and so does the [`Keeper`].
    pub struct Options {
        /// In seconds.
        pub every: Number<1, 10> = Number::near(5) => EVERY,
        /// In dBm.
        pub strength: Number<0, 6> = Number::near(6) => STRENGTH,
        /// Whoever reads the address could follow it.
        pub show_address: bool = false => SHOW_ADDRESS,
    }
}

impl From<How> for Options {
    fn from(how: How) -> Self {
        Self {
            every: Number::near(how.every.get().into()),
            strength: Number::near(how.strength.get().into()),
            show_address: how.shows_address,
        }
    }
}

#[derive(Stays)]
pub struct Find {
    screen: Screen,
    /// There is none until the [`Keeper`] said how it is.
    standing: Option<Standing>,
    /// Somebody says how it is. Back on a program ends that, and the next key begins it again.
    is_told: bool,
    /// The row to begin on, until it is known which rows there are.
    row: Option<usize>,
    /// It stays until this is left.
    typed: Option<Typed>,
    /// The last one that was picked.
    file: Line,
    /// What is saved comes from the keyboard, and not from the file.
    is_typed: bool,
}

#[derive(Stays)]
struct Typed {
    address: Keyboard,
    data: Keyboard,
}

#[allow(clippy::large_enum_variant, reason = "an area is one value, and there is no heap to put the path in")]
#[derive(Stays)]
enum Screen {
    Rows {
        selected: Item,
        turns: Option<Turns>,
    },
    Source {
        is_typing: bool,
    },
    Reading,
    /// What is in the file.
    File {
        new: New,
    },
    Address,
    Data,
    Kind {
        signal: Heard,
        selected: usize,
    },
    Saving {
        new: New,
    },
    Added,
    NotSaved {
        /// It is saved when the person tries again.
        new: New,
    },
    Trouble {
        what: Trouble,
        before: Before,
    },
    Help(Scroll),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Turns {
    On,
    Off,
}

/// What the first row shows, and what OK does there.
enum Switch<'a> {
    /// It is off, and the radio stack has no such signal to send.
    Cannot,
    Off,
    On,
    /// This program has it on, and the person can make it theirs.
    Borrowed(&'a str),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Item {
    Active,
    /// It is on, and nothing goes out.
    Paused,
    Network,
    Every,
    Strength,
    Address,
    Tag,
    Help,
}

#[derive(Clone, Copy, Stays)]
enum Trouble {
    Wrong(Wrong),
    NotRead,
    Radio(Silent),
    TooMany,
}

/// Where Back goes from there.
#[derive(Clone, Copy, Stays)]
enum Before {
    Row(Item),
    Source,
    /// The list of files or the keyboard, with what was there.
    Origin,
}

impl<'a> Switch<'a> {
    /// A touch counts at once, before the keeper says so.
    fn of(standing: &'a Standing, turns: Option<Turns>) -> Self {
        match (turns, &standing.owner, standing.silent) {
            // One that is on can be turned off, whatever keeps it silent.
            (Some(Turns::On), ..) | (None, Some(Owner::Person), _) => Self::On,
            (None, Some(Owner::Agent(name)), _) => Self::Borrowed(name.as_str()),
            (_, _, Some(Silent::NoStack | Silent::CannotDoIt)) => Self::Cannot,
            (_, _, Some(Silent::InUse) | None) => Self::Off,
        }
    }
}

impl Item {
    const WITH_TAG: &[Self] =
        &[Self::Active, Self::Network, Self::Every, Self::Strength, Self::Address, Self::Tag, Self::Help];
    const PAUSED: &[Self] =
        &[Self::Active, Self::Paused, Self::Network, Self::Every, Self::Strength, Self::Address, Self::Tag, Self::Help];

    /// There are none without a finder tag, because there is nothing to turn on: then the screen says how to begin.
    fn all(standing: &Standing) -> &'static [Self] {
        match (&standing.tag, &standing.owner, standing.silent) {
            (Some(_), Some(_), Some(_)) => Self::PAUSED,
            (Some(_), ..) => Self::WITH_TAG,
            // The device goes on with the one that was left on, and there is no card to say whose it is.
            (None, Some(_), Some(_)) => &[Self::Active, Self::Paused, Self::Tag, Self::Help],
            (None, Some(_), None) => &[Self::Active, Self::Tag, Self::Help],
            (None, None, _) => &[],
        }
    }

    /// The first one when it is not there any more.
    fn place(self, all: &[Self]) -> usize {
        all.iter().position(|item| *item == self).unwrap_or(0)
    }
}

impl Trouble {
    /// The name of the screen, and what it says.
    const fn words(self) -> (&'static str, Both, Both) {
        const NOTHING: Both = Both("", "");
        match self {
            Self::Wrong(wrong) => {
                let (heading, body) = match wrong {
                    Wrong::DoesNotOpen => {
                        (Both("It does not open", "Não abre"), Both("Copy the file again", "Copie o arquivo de novo"))
                    }
                    Wrong::Format => (
                        Both("Not a finder tag", "Não é rastreador"),
                        Both("Use .keys, or nRF Connect", "Use .keys ou nRF Connect"),
                    ),
                    Wrong::Name => (
                        Both("No address in its name", "Nome sem endereço"),
                        Both("Keep the name nRF Connect gave", "Deixe o nome do nRF Connect"),
                    ),
                    Wrong::Key => (
                        Both("Damaged key", "Chave com defeito"),
                        Both("Copy the file again", "Copie o arquivo de novo"),
                    ),
                    // The body has the number in it.
                    Wrong::KeySize(_) => (Both("Not an Apple key", "Não é chave da Apple"), NOTHING),
                    Wrong::Data => (
                        Both("Damaged data", "Dados com defeito"),
                        Both("Save it again in nRF Connect", "Salve de novo no nRF Connect"),
                    ),
                    Wrong::Size => (
                        Both("Wrong size", "Tamanho errado"),
                        Both("31 bytes, and 21 for Tile", "31 bytes, ou 21 no Tile"),
                    ),
                };
                ("error", heading, body)
            }
            Self::NotRead => ("not-read", Both("The key was not read", "A chave não foi lida"), LOOK_AT_CARD),
            Self::Radio(Silent::InUse) => (
                "radio",
                Shared::Bluetooth.is_in_use(),
                Both("It goes on when the app closes", "Continua quando o app fechar"),
            ),
            Self::Radio(Silent::CannotDoIt) => (
                "radio",
                Both("Not supported", "Sem suporte"),
                Both("This Bluetooth firmware cannot do it", "O firmware do Bluetooth não faz isso"),
            ),
            Self::Radio(Silent::NoStack) => (
                "radio",
                Both("It does not work", "Não funciona"),
                Both("The right Bluetooth firmware is missing", "Falta o firmware certo do Bluetooth"),
            ),
            Self::TooMany => ("busy", common::TOO_MANY, common::GO_BACK_A_FEW),
        }
    }

    /// What OK does about it, and whether that is to try it again.
    fn way_out(self, before: Before, is_typed: bool) -> (Both, bool) {
        match (self, before) {
            (Self::NotRead, _) => (common::TRY_AGAIN, true),
            (Self::Wrong(_), Before::Origin) if is_typed => (GO_BACK, false),
            (Self::Wrong(_), Before::Origin) => (CHOOSE, false),
            _ => (common::CLOSE, false),
        }
    }
}

const fn network(network: Network) -> &'static str {
    match network {
        Network::Apple => "Apple",
        Network::Samsung => "Samsung",
        Network::Tile => "Tile",
    }
}

fn address(Address([a, b, c, d, e, f]): Address) -> Text<17> {
    Text::from_format(format_args!("{a:02X}:{b:02X}:{c:02X}:{d:02X}:{e:02X}:{f:02X}"))
}

/// The bytes that were typed. The keyboard only takes digits, and only as many as make whole bytes.
fn bytes<const MOST: usize>(digits: &str) -> ([u8; MOST], usize) {
    let mut bytes = [0; MOST];
    let mut length = 0;
    while let Some(byte) = digits.get(length * 2..length * 2 + 2).and_then(|pair| hex_byte(pair).ok())
        && let Some(room) = bytes.get_mut(length)
    {
        *room = byte;
        length += 1;
    }
    (bytes, length)
}

impl Typed {
    /// It begins with the address that is in use.
    fn new(standing: Option<&Standing>) -> Self {
        let empty = Keyboard::new(Alphabet::Hex, ADDRESS_DIGITS).with_lengths(&[ADDRESS_DIGITS]);
        let now = standing.and_then(|standing| standing.tag).map(|tag| {
            let [a, b, c, d, e, f] = tag.address().0;
            Text::<ADDRESS_DIGITS>::from_format(format_args!("{a:02X}{b:02X}{c:02X}{d:02X}{e:02X}{f:02X}"))
        });
        let address = now.and_then(|now| empty.clone().with_text(now.as_str())).unwrap_or(empty);
        Self { address, data: Keyboard::new(Alphabet::Hex, 62).with_lengths(DATA_DIGITS) }
    }

    fn signal(&self) -> Option<Heard> {
        let (address, _) = bytes::<6>(self.address.text());
        let (data, length) = bytes::<31>(self.data.text());
        Heard::new(Address(address), data.get(..length)?)
    }
}

impl Default for Find {
    fn default() -> Self {
        Self::new(Screen::Rows { selected: Item::Active, turns: None })
    }
}

impl Find {
    fn new(screen: Screen) -> Self {
        Self { screen, standing: None, is_told: true, row: None, typed: None, file: Line::default(), is_typed: false }
    }

    /// The first screen again, on this row.
    fn rows(&mut self, selected: Item) {
        self.is_told = true;
        self.screen = Screen::Rows { selected, turns: None };
    }

    /// Whether there is a finder tag, and this has it off and can turn it on.
    fn is_off(&self) -> bool {
        self.standing.as_ref().is_some_and(|standing| matches!(Switch::of(standing, None), Switch::Off))
    }

    /// Only after a key of the person that says so.
    fn turn_on(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        around.turns(Beside::Beacon, true);
        self.is_told = true;
        self.screen = Screen::Rows { selected: Item::Active, turns: Some(Turns::On) };
        Change::Opened.into()
    }

    fn trouble(&mut self, what: Trouble, before: Before) -> Step {
        self.screen = Screen::Trouble { what, before };
        Change::Opened.into()
    }

    /// The card may be in the way, or what is wrong is about this file.
    fn failed(&mut self, code: ProblemCode, what: Trouble) -> Step {
        match self.card_trouble(code) {
            Some(trouble) => trouble,
            None => self.trouble(what, Before::Origin),
        }
    }

    fn card_trouble(&self, code: ProblemCode) -> Option<Step> {
        let trouble = CardTrouble::of(code)?;
        Some(Step::Card(match self.thing().map(Line::of) {
            Some(file) => trouble.titled(Title::Theirs(file)),
            None => trouble.titled(Title::Ours(TAG.into())),
        }))
    }

    /// The files, on the last one.
    fn pick(&mut self) -> Step {
        let before = self.standing.as_ref().map_or("", |standing| standing.file.as_str());
        let last = [self.file.as_str(), before].into_iter().find(|path| !path.is_empty());
        let folder = Line::of(last.unwrap_or(oxiflipper_findmy::FOLDER));
        let files = Kinds::new(&[".keys", ".txt"]).unwrap_or_default();
        self.is_typed = false;
        self.screen = Screen::Source { is_typing: false };
        Step::Go(Route::Errand(Errand::Pick(Pick {
            without: Line::of(oxiflipper_findmy::PATH),
            empty: Some(HELP_SAYS_HOW.into()),
            ..Pick::new(Title::Ours(FROM_FILE.into()), files, folder)
        })))
    }

    /// Why nothing goes out. When it is about what is on the second core, there is a screen that says more.
    fn why_silent(&mut self) -> Step {
        match self.standing.as_ref().and_then(|standing| standing.silent) {
            Some(Silent::InUse) => self.trouble(Trouble::Radio(Silent::InUse), Before::Row(Item::Paused)),
            Some(Silent::NoStack | Silent::CannotDoIt) => Step::Go(Route::to("connection.radio")),
            None => Change::Stay.into(),
        }
    }

    /// To the list of files or the keyboard.
    fn origin(&mut self) -> Step {
        if !self.is_typed {
            return self.pick();
        }
        self.screen = Screen::Data;
        Change::Returned.into()
    }

    /// What came from the file or the keyboard. `Save` of the keyboard is a yes, and a file has only been read.
    fn take(&mut self, found: Found) -> Step {
        self.screen = match found {
            Found::New(new) if self.is_typed => Screen::Saving { new },
            Found::New(new) => Screen::File { new },
            Found::Unsure(signal) => Screen::Kind { signal, selected: 0 },
            Found::Wrong(wrong) => return self.trouble(Trouble::Wrong(wrong), Before::Origin),
            Found::Standing(_) | Found::How(_) | Found::Replaced(_) => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    /// How it is, from the one who knows.
    fn learn(&mut self, standing: Standing) -> Step {
        let is_first = self.standing.is_none();
        if let Screen::Rows { selected, .. } = &mut self.screen {
            let all = Item::all(&standing);
            let row = self.row.take().map_or_else(|| selected.place(all), |row| row.min(all.len().saturating_sub(1)));
            *selected = all.get(row).copied().unwrap_or(Item::Active);
        }
        let is_same = self.standing.as_ref() == Some(&standing);
        self.standing = Some(standing);
        match self.screen {
            _ if is_same => Change::Stay,
            Screen::Rows { .. } if is_first => Change::Opened,
            Screen::Rows { .. } => Change::Moved,
            _ => Change::Stay,
        }
        .into()
    }

    fn touch_rows(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let Screen::Rows { selected, turns } = &mut self.screen else { return Change::Stay.into() };
        self.is_told = true;
        let Some(standing) = &self.standing else { return Change::Stay.into() };
        let all = Item::all(standing);
        if all.is_empty() {
            if touch == Touch::Press(Key::Down) {
                self.screen = Screen::Help(Scroll::default());
            } else if is_ok {
                self.screen = Screen::Source { is_typing: false };
            } else {
                return Change::Stay.into();
            }
            return Change::Opened.into();
        }
        let item = all[selected.place(all)];
        let by = match touch {
            _ if is_ok => Some(1),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => Some(1),
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => Some(-1),
            _ => None,
        };
        let is_pressed = !matches!(touch, Touch::Repeat(_));
        match (item, by) {
            (Item::Active, Some(_)) if is_pressed => match Switch::of(standing, *turns) {
                // Only a switch has two sides.
                Switch::Cannot | Switch::Borrowed(_) if !is_ok => return Change::Stay.into(),
                Switch::Cannot => return self.why_silent(),
                Switch::On => {
                    around.turns(Beside::Beacon, false);
                    *turns = Some(Turns::Off);
                    return Change::Moved.into();
                }
                Switch::Off | Switch::Borrowed(_) => {
                    around.turns(Beside::Beacon, true);
                    *turns = Some(Turns::On);
                    return Change::Moved.into();
                }
            },
            (Item::Paused, _) if is_ok => return self.why_silent(),
            // OK goes round, and the arrows end where the numbers do.
            (Item::Every, Some(by)) => {
                let options = &mut *around.options;
                let next = options.every.step(by);
                options.every = if is_ok && next == options.every { Number::near(1) } else { next };
            }
            (Item::Strength, Some(by)) => {
                let options = &mut *around.options;
                let next = options.strength.step(by);
                options.strength = if is_ok && next == options.strength { Number::near(0) } else { next };
            }
            (Item::Address, _) if is_ok => around.options.show_address = !around.options.show_address,
            (Item::Tag, _) if is_ok => {
                self.screen = Screen::Source { is_typing: false };
                return Change::Opened.into();
            }
            (Item::Help, _) if is_ok => {
                self.screen = Screen::Help(Scroll::default());
                return Change::Opened.into();
            }
            _ => *selected = all[step(selected.place(all), all.len(), touch)],
        }
        Change::Moved.into()
    }

    fn type_in(&mut self, touch: Touch, is_ok: bool, turn: Turn, now: u32) -> Step {
        let is_data = matches!(self.screen, Screen::Data);
        let Some(typed) = &mut self.typed else { return self.back() };
        let keyboard = if is_data { &mut typed.data } else { &mut typed.address };
        match keyboard.touch(touch, is_ok, turn, now) {
            Typing::Going => Change::Moved.into(),
            Typing::Left => self.back(),
            Typing::Saved if is_data => match typed.signal() {
                Some(signal) => self.take(work::sort(signal)),
                None => self.trouble(Trouble::Wrong(Wrong::Size), Before::Origin),
            },
            Typing::Saved => {
                self.screen = Screen::Data;
                Change::Opened.into()
            }
        }
    }

    fn back(&mut self) -> Step {
        match self.screen {
            Screen::Rows { .. } => return Step::Leave,
            Screen::Source { .. } => self.rows(Item::Tag),
            Screen::Reading => self.screen = Screen::Source { is_typing: false },
            Screen::Address => self.screen = Screen::Source { is_typing: true },
            Screen::Data => self.screen = Screen::Address,
            Screen::File { .. } | Screen::Kind { .. } | Screen::Saving { .. } | Screen::NotSaved { .. } => {
                return self.origin();
            }
            Screen::Added => self.rows(Item::Active),
            Screen::Trouble { before, .. } => match before {
                Before::Row(item) => self.rows(item),
                Before::Source => self.screen = Screen::Source { is_typing: false },
                Before::Origin => return self.origin(),
            },
            Screen::Help(_) => self.rows(Item::Help),
        }
        Change::Returned.into()
    }

    fn show_rows(&self, selected: Item, turns: Option<Turns>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = sight.say(FIND);
        let Some(standing) = &self.standing else {
            return to.view("", &View::new(title, Content::Loading(sight.say(READING))));
        };
        let all = Item::all(standing);
        if all.is_empty() {
            let heading = sight.say(Both("See it on a map", "Veja ele num mapa"));
            let body = sight.say(Both("It needs the key of a finder tag", "Precisa da chave de um rastreador"));
            let content =
                Content::Message(Message { picture: Picture::Icon(Icon::Fob), heading, body, progress: None });
            let (action, more) = (Some(Action::press(sight.say(ADD))), Some(sight.say(HELP)));
            return to.view("", &View { action, more, ..View::new(title, content) });
        }
        let Options { every, strength, show_address } = sight.options;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let change = Action::press(sight.say(common::CHANGE));
            let open = Action::press(sight.say(common::OPEN));
            let (value, by);
            let choice = |words, value| Row::new(sight.say(words), change).detail(Detail::Choice(value));
            show(match all[at] {
                Item::Active => {
                    let sends = |words| Row::new(Name(sight.say(ACTIVE)), Action::press(sight.say(words)).sends());
                    match Switch::of(standing, turns) {
                        Switch::Cannot => Row::new(sight.say(ACTIVE), Action::press(sight.say(WHY)))
                            .detail(Detail::Text(sight.say(CANNOT).into())),
                        Switch::Off => sends(TURN_ON).detail(Detail::Switch(false)),
                        // As a switch it would look as if OK turned it off.
                        Switch::Borrowed(program) => {
                            by = Line::from_format(format_args!("{} {program}", sight.say(Both("by", "por"))));
                            sends(if sight.settings.turn == Turn::Portrait { common::KEEP } else { KEEP_ON })
                                .detail(Detail::Text(Name(by.as_str()).into()))
                        }
                        Switch::On => Row::new(sight.say(ACTIVE), Action::press(sight.say(TURN_OFF)).commits())
                            .detail(Detail::Switch(true)),
                    }
                }
                Item::Paused => Row::new(sight.say(PAUSED), open).detail(Detail::More),
                Item::Network => Row::fact(sight.say(NETWORK), standing.tag.map_or("", |tag| network(tag.network()))),
                Item::Every => {
                    value = Text::<17>::from_format(format_args!("{} s", every.get()));
                    choice(EVERY, value.as_str().into())
                }
                Item::Strength => {
                    value = Text::from_format(format_args!("{} dBm", strength.get()));
                    choice(STRENGTH, value.as_str().into())
                }
                Item::Address if *show_address => {
                    value = standing.tag.map(|tag| address(tag.address())).unwrap_or_default();
                    Row::new(sight.say(ADDRESS), Action::press(sight.say(HIDE)))
                        .detail(Detail::Text(Name(value.as_str()).into()))
                }
                Item::Address => Row::new(sight.say(ADDRESS), Action::press(sight.say(SHOW)))
                    .detail(Detail::Text(sight.say(HIDDEN).into())),
                Item::Tag => {
                    let action = Action::press(sight.say(if standing.tag.is_some() { REPLACE } else { ADD }));
                    Row::new(sight.say(TAG), action).detail(Detail::More)
                }
                Item::Help => Row::new(sight.say(HELP), open).detail(Detail::More),
            });
        };
        let list = List { count: all.len(), selected: selected.place(all), row: &row, empty: None };
        to.view("", &View::new(title, Content::List(list)));
    }

    /// The name of the file, or what we call one that was typed.
    fn thing(&self) -> Option<&str> {
        let path = self.file.as_str();
        (!self.is_typed).then(|| path.rsplit('/').next().unwrap_or(path))
    }

    fn show_keyboard(
        name: &'static str,
        title: Both,
        keyboard: &Keyboard,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let words = Commands {
            save: sight.say(Both("Save", "Salvar")),
            space: "",
            erase: sight.say(Both("Erase", "Apagar")),
            all: sight.say(Both("All", "Tudo")),
            taken: "",
        };
        to.view(name, &View::new(sight.say(title), Content::Keyboard { keyboard, words }));
    }
}

impl Area for Find {
    const CARD: Card = Card {
        name: "find",
        title: FIND,
        icon: Icon::Fob,
        // Its place is a row of the settings.
        is_in_menu: false,
        entries: &[],
        files: &[],
        // None of them has a screen. To turn it on or off is for `turn`, and `answer` says how it is.
        operations: &[Operation::FindRead, Operation::FindStart, Operation::FindStop, Operation::FindSave],
        guests: &[],
    };
    const DOES: &'static [Operation] = &[Operation::FindSave];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        let To::Screen(At { entry: "", row, .. }) = to else { return None };
        self.row = Some(row.unwrap_or(0));
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match self.screen {
            Screen::Reading | Screen::Saving { .. } => Says::Signal(Signal::Working),
            Screen::Added => Says::Signal(Signal::Done),
            Screen::Trouble { .. } | Screen::NotSaved { .. } => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match self.screen {
            // While it is off nobody finds this device, so that stays until the person says what they want.
            Screen::Added if !self.is_off() => Some(End::Screen(1000)),
            // When nobody did it by then, it is as it was.
            Screen::Rows { turns: Some(_), .. } => Some(End::Mark(1000)),
            _ => None,
        };
        Nature { says, end, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let message = |icon, heading, body| {
            Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
        };
        match &self.screen {
            Screen::Rows { selected, turns } => self.show_rows(*selected, *turns, to, sight),
            Screen::Source { is_typing } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let words = if at == 0 { FROM_FILE } else { TYPE_IT };
                    show(Row::new(sight.say(words), Action::press(sight.say(common::OPEN))));
                };
                let list = List { count: 2, selected: usize::from(*is_typing), row: &row, empty: None };
                to.view("source", &View::new(sight.say(TAG), Content::List(list)));
            }
            Screen::Reading => {
                let file = Name(self.thing().unwrap_or_default());
                to.view("reading", &View::new(file, Content::Loading(sight.say(READING))));
            }
            Screen::File { new } => {
                let file = Name(self.thing().unwrap_or_default());
                let kind = network(new.tag().network());
                let thing = match new {
                    New::Tag(_) => Line::of(kind),
                    New::Keys { count, .. } => {
                        Line::from_format(format_args!("{kind}, {count} {}", sight.say(Both("keys", "chaves"))))
                    }
                };
                let actions = [Action::press(sight.say(common::USE)).commits()];
                let found = oxiflipper_design::Found {
                    icon: Icon::Fob,
                    thing: Name(thing.as_str()),
                    actions: &actions,
                    selected: 0,
                };
                to.view("file", &View::new(file, Content::Found(found)));
            }
            Screen::Address => {
                if let Some(typed) = &self.typed {
                    Self::show_keyboard("address", ADDRESS, &typed.address, to, sight);
                }
            }
            Screen::Data => {
                if let Some(typed) = &self.typed {
                    Self::show_keyboard("data", DATA, &typed.data, to, sight);
                }
            }
            Screen::Kind { selected, .. } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(network(Network::ALL[at]), Action::press(sight.say(common::USE)).commits()));
                };
                let list = List { count: Network::ALL.len(), selected: *selected, row: &row, empty: None };
                to.view("kind", &View::new(sight.say(NETWORK), Content::List(list)));
            }
            Screen::Saving { .. } => {
                to.view("saving", &View::new(sight.say(TAG), Content::Loading(sight.say(SAVING))));
            }
            Screen::Added if self.is_off() => {
                let body = sight.say(Both("It is still off", "Ainda está desligado"));
                let action = Some(Action::press(sight.say(TURN_ON)).sends());
                let content = message(Icon::Check, sight.say(SAVED), body);
                to.view("added", &View { action, ..View::new(Name(sight.say(TAG)), content) });
            }
            Screen::Added => {
                to.view("added", &View::new(sight.say(TAG), message(Icon::Check, sight.say(SAVED), "")));
            }
            Screen::NotSaved { .. } => {
                let heading = sight.say(Both("The key was not saved", "A chave não foi salva"));
                let content = message(Icon::Warning, heading, sight.say(LOOK_AT_CARD));
                let action = Some(Action::press(sight.say(common::TRY_AGAIN)).commits());
                let title = Name(self.thing().unwrap_or(sight.say(TAG)));
                to.view("not-saved", &View { action, ..View::new(title, content) });
            }
            Screen::Trouble { what, before } => {
                let (name, heading, body) = what.words();
                let action = Action::press(sight.say(what.way_out(*before, self.is_typed).0));
                let size;
                let body = match what {
                    Trouble::Wrong(Wrong::KeySize(found)) => {
                        let needs = sight.say(Both("It needs 28 bytes, not", "Precisa de 28 bytes, não"));
                        size = Text::<48>::from_format(format_args!("{needs} {found}"));
                        size.as_str()
                    }
                    // Nothing of nRF Connect was there.
                    Trouble::Wrong(Wrong::Data) if self.is_typed => {
                        sight.say(Both("Check the digits", "Confira os dígitos"))
                    }
                    _ => sight.say(body),
                };
                let content = message(Icon::Warning, sight.say(heading), body);
                let view = match (what, self.thing()) {
                    (Trouble::Radio(_), _) => View::new(sight.say(BLUETOOTH), content),
                    (Trouble::TooMany, _) | (_, None) => View::new(sight.say(TAG), content),
                    (_, Some(file)) => View::new(Name(file), content),
                };
                to.view(name, &View { action: Some(action), ..view });
            }
            Screen::Help(scroll) => {
                to.view("help", &View::new(sight.say(HELP), Content::Page(Page::new(sight.say(HELP_TEXT), scroll))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let (turn, is_off) = (around.settings().turn, self.is_off());
        match &mut self.screen {
            Screen::Address | Screen::Data => return self.type_in(touch, is_ok, turn, around.now),
            _ if is_back => return self.back(),
            Screen::Rows { .. } => return self.touch_rows(touch, is_ok, around),
            Screen::Source { is_typing: false } if is_ok => return self.pick(),
            Screen::Source { .. } if is_ok => {
                self.typed.get_or_insert_with(|| Typed::new(self.standing.as_ref()));
                self.is_typed = true;
                self.screen = Screen::Address;
                return Change::Opened.into();
            }
            Screen::Source { is_typing } => *is_typing = step(usize::from(*is_typing), 2, touch) == 1,
            Screen::File { new } if is_ok => {
                let new = new.clone();
                self.screen = Screen::Saving { new };
                return Change::Opened.into();
            }
            Screen::NotSaved { new } if is_ok => {
                let new = new.clone();
                self.screen = Screen::Saving { new };
                return Change::Opened.into();
            }
            Screen::Added if is_ok && is_off => return self.turn_on(around),
            Screen::Trouble { what, before } if is_ok => {
                let (what, before) = (*what, *before);
                if !what.way_out(before, self.is_typed).1 {
                    return self.back();
                }
                self.screen = Screen::Reading;
                return Change::Opened.into();
            }
            Screen::Kind { signal, selected } if is_ok => {
                return match work::with(*signal, Network::ALL[*selected]) {
                    Ok(new) => {
                        self.screen = Screen::Saving { new };
                        Change::Opened.into()
                    }
                    Err(wrong) => self.trouble(Trouble::Wrong(wrong), Before::Origin),
                };
            }
            Screen::Kind { selected, .. } => *selected = step(*selected, Network::ALL.len(), touch),
            Screen::Help(scroll) => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Reading
            | Screen::File { .. }
            | Screen::Saving { .. }
            | Screen::Added
            | Screen::NotSaved { .. }
            | Screen::Trouble { .. } => {
                return Change::Stay.into();
            }
        }
        Change::Moved.into()
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Rows { turns, .. } => {
                *turns = None;
                Change::Moved.into()
            }
            Screen::Added => {
                self.rows(Item::Active);
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            // Nobody says how it is, so there is nothing to show.
            Screen::Rows { .. } if self.standing.is_none() => Step::Leave,
            Screen::Rows { turns, .. } => {
                (*turns, self.is_told) = (None, false);
                // What stopped this stopped the program that had it, too.
                if let Some(standing) = &mut self.standing {
                    standing.owner.take_if(|owner| matches!(owner, Owner::Agent(_)));
                }
                Change::Moved.into()
            }
            Screen::Reading | Screen::Saving { .. } => {
                self.screen = if self.is_typed { Screen::Data } else { Screen::Source { is_typing: false } };
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::Rows { .. } => self.is_told.then_some(Work::Watch),
            Screen::Reading => Some(Work::Read { path: self.file.clone() }),
            Screen::Saving { new } => Some(Work::Save(new.clone())),
            _ => None,
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match (work, told) {
            (_, Told::Found(Found::How(how))) => {
                *around.options = how.into();
                Change::Moved.into()
            }
            (_, Told::Found(Found::Standing(standing))) => self.learn(standing),
            (Work::Read { .. }, Told::Found(found)) => self.take(found),
            (Work::Read { .. }, Told::Over(Ending::Failed(code))) => self.failed(code, Trouble::NotRead),
            (Work::Save(_), Told::Over(Ending::Done)) => {
                self.screen = Screen::Added;
                Change::Opened.into()
            }
            (Work::Save(new), Told::Over(Ending::Failed(code))) => match self.card_trouble(code) {
                Some(trouble) => trouble,
                None => {
                    self.screen = Screen::NotSaved { new: new.clone() };
                    Change::Opened.into()
                }
            },
            // It is beside the screen, and the one that is on may be about something else.
            (Work::Beacon { .. }, Told::Over(Ending::Failed(code))) => {
                let silent = self.standing.as_ref().and_then(|standing| standing.silent);
                let Screen::Rows { turns, .. } = &mut self.screen else { return Change::Stay.into() };
                *turns = None;
                match silent {
                    Some(silent) if code == ProblemCode::Failed => {
                        self.trouble(Trouble::Radio(silent), Before::Row(Item::Active))
                    }
                    _ => Change::Moved.into(),
                }
            }
            _ => Change::Stay.into(),
        }
    }

    fn lasting(beside: Beside, options: &Options) -> Option<Lasting> {
        let Options { every, strength, .. } = *options;
        (beside == Beside::Beacon).then_some(Lasting::Beacon { every, strength })
    }

    fn work_of(lasting: &Lasting) -> Option<Work> {
        let Lasting::Beacon { every, strength } = *lasting else { return None };
        Some(Work::Beacon { every, strength })
    }

    fn does(request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Option<Result<Work, ProblemCode>> {
        let Request::FindSave(asked) = request else { return None };
        Some(Put::asked(asked).map(Work::Put).map_err(|wrong| around.refuses(wrong)))
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match (with, &self.screen) {
            (Returned::Answer(Answer::Path(path)), _) => {
                self.file = path.clone();
                self.screen = Screen::Reading;
                Change::Opened.into()
            }
            (Returned::Left | Returned::Answer(_), _) => Change::Returned.into(),
            (Returned::NotOpened(ProblemCode::TooManyOpen), Screen::Rows { selected, .. }) => {
                let row = *selected;
                self.trouble(Trouble::TooMany, Before::Row(row))
            }
            // The screen that says more is not there.
            (Returned::NotOpened(_), Screen::Rows { selected, .. }) => {
                let row = *selected;
                let silent = self.standing.as_ref().and_then(|standing| standing.silent);
                self.trouble(Trouble::Radio(silent.unwrap_or(Silent::NoStack)), Before::Row(row))
            }
            (Returned::NotOpened(_), _) => self.trouble(Trouble::TooMany, Before::Source),
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = Spot::new("find");
        match &self.screen {
            Screen::Rows { selected, .. } => {
                let standing = self.standing.as_ref()?;
                Some(spot.on_row(selected.place(Item::all(standing))))
            }
            Screen::Added | Screen::Help(_) => Some(spot),
            // What was typed is nowhere else.
            _ => None,
        }
    }

    /// A key that was typed is nowhere else.
    fn is_unsaved(&self) -> bool {
        self.is_typed && !matches!(self.screen, Screen::Rows { .. } | Screen::Added | Screen::Help(_))
    }

    fn scenes_with(give: &mut dyn FnMut(&'static str, Self, Options)) {
        let tag = oxiflipper_findmy::Tag::of_key(&KEY);
        let standing = Some(Standing { tag: Some(tag), keys: 1, ..Standing::default() });
        let screen = Screen::Rows { selected: Item::Address, turns: None };
        let options = Options { show_address: true, ..Options::default() };
        give("shown-address", Self { standing, ..Self::new(screen) }, options);
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const FILE: &str = "/ext/apps_data/findmy/keys_c15e0977ab20.keys";
        const LOG: &str = "/ext/apps_data/findmy/C1-5E-09-77-AB-20_2026-12-25 10_20_30.txt";
        let tag = oxiflipper_findmy::Tag::of_key(&KEY);
        let standing = |owner| Standing { tag: Some(tag), keys: 1, owner, ..Standing::default() };
        let rows =
            |selected, standing| Self { standing: Some(standing), ..Self::new(Screen::Rows { selected, turns: None }) };
        let of_file = |path, screen| Self { file: Line::of(path), ..Self::new(screen) };
        let typing = |screen, data: &str| {
            let mut typed = Typed::new(Some(&standing(None)));
            typed.data = typed.data.clone().with_text(data).unwrap_or(typed.data);
            Self { typed: Some(typed), is_typed: true, ..Self::new(screen) }
        };

        give("none", rows(Item::Active, Standing::default()));
        give("", rows(Item::Active, standing(None)));
        give("on", rows(Item::Active, standing(Some(Owner::Person))));
        give("borrowed", rows(Item::Active, standing(Some(Owner::Agent(Text::of("claude"))))));
        give("cannot", rows(Item::Active, Standing { silent: Some(Silent::CannotDoIt), ..standing(None) }));
        let paused = |tag| {
            let owner = Some(Owner::Person);
            rows(Item::Paused, Standing { tag, owner, silent: Some(Silent::InUse), ..Standing::default() })
        };
        give("paused", paused(Some(tag)));
        give("paused-no-card", paused(None));
        let owner = Some(Owner::Person);
        give("no-card", rows(Item::Active, Standing { owner, ..Standing::default() }));
        give("tag", rows(Item::Tag, standing(None)));
        give("every", rows(Item::Every, standing(Some(Owner::Person))));
        give("address", rows(Item::Address, standing(None)));
        give("wait", Self::new(Screen::Rows { selected: Item::Active, turns: None }));
        give("", Self::new(Screen::Source { is_typing: false }));
        give("typing", Self::new(Screen::Source { is_typing: true }));
        give("", of_file(FILE, Screen::Reading));
        give("", of_file(FILE, Screen::File { new: New::Tag(tag) }));
        let keys = New::Keys { path: Line::of(FILE), count: 24, first: KEY };
        give("several", of_file(FILE, Screen::File { new: keys }));
        give("", typing(Screen::Address, ""));
        give("", typing(Screen::Data, "1EFF4C001219005B1C9244D03E67F815A93C70E2"));
        if let Some(signal) = Heard::new(tag.address(), &[0; 31]) {
            give("", of_file(LOG, Screen::Kind { signal, selected: 0 }));
        }
        give("", Self { standing: Some(standing(None)), ..of_file(FILE, Screen::Added) });
        give("on", Self { standing: Some(standing(Some(Owner::Person))), ..of_file(FILE, Screen::Added) });
        let trouble = |what, before| Screen::Trouble { what, before };
        for (words, path, wrong) in [
            ("does-not-open", FILE, Wrong::DoesNotOpen),
            ("format", FILE, Wrong::Format),
            ("name", "/ext/apps_data/findmy/tile.txt", Wrong::Name),
            ("key", FILE, Wrong::Key),
            ("key-size", FILE, Wrong::KeySize(32)),
            ("data", LOG, Wrong::Data),
            ("size", LOG, Wrong::Size),
        ] {
            give(words, of_file(path, trouble(Trouble::Wrong(wrong), Before::Origin)));
        }
        give("typed", typing(trouble(Trouble::Wrong(Wrong::Data), Before::Origin), ""));
        give("", of_file(FILE, trouble(Trouble::NotRead, Before::Origin)));
        give("", of_file(FILE, Screen::NotSaved { new: New::Tag(tag) }));
        let radio = |silent| Self::new(trouble(Trouble::Radio(silent), Before::Row(Item::Active)));
        give("", radio(Silent::NoStack));
        give("cannot", radio(Silent::CannotDoIt));
        give("in-use", radio(Silent::InUse));
        give("", Self::new(trouble(Trouble::TooMany, Before::Source)));
        give("", Self::new(Screen::Help(Scroll::default())));
    }
}
