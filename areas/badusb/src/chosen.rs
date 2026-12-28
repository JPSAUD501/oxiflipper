// SPDX-License-Identifier: GPL-3.0-only

//! The screens where the person chooses how all scripts are typed: with which keyboard, by which way, and as whom.

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Detail, Icon, Key, Keyboard, List, Message, Name, Picture, Question, Row,
    Text, Touch, Turn, Typing, View, leap, step, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Around, Both, Change, Choice, Language, Route, Shown, Sight, Stays, words::common};

use crate::{
    Options, Work,
    keyboards::{LayoutName, OnCard, called, sorted},
    options::{Digits, Pair, Way, made_valid},
    words::*,
};

#[derive(Stays)]
pub struct Choosing {
    from: From,
    page: Page,
}

/// Where a list of keyboards was opened, and where it goes back to. Only the one [for a script](Self::Script) leaves the
/// usual keyboard as it is.
#[derive(Clone, PartialEq, Eq, Stays)]
enum From {
    Options,
    Script {
        /// It can be as usual again, because the choice is kept by the path of the script.
        is_kept: bool,
        /// The one that is chosen for it. It is empty when that is the usual one.
        now: LayoutName,
    },
    /// The usual one is gone, and a script waits for the next one.
    Gone,
    Elsewhere,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
#[derive(Stays)]
enum Page {
    Options {
        selected: usize,
        now: Now,
    },
    Reset {
        selected: usize,
    },
    Layouts {
        on_card: OnCard,
        is_listed: bool,
        /// None until the person moved: it is on the one that is chosen.
        selected: Option<usize>,
        /// What is selected is no keyboard, and that is what is on the screen.
        is_damaged: bool,
    },
    Typing {
        field: Field,
        keyboard: Keyboard,
    },
    /// The address that was given is another one now, and this is how it begins.
    Corrected {
        digit: char,
    },
    NotOpened {
        is_full: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Stays)]
enum Now {
    Nothing,
    Shuffles,
    /// A program asked for it, and gets what came of it.
    Shuffled(Digits<12>),
    WasReset,
}

/// What came of a touch.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub enum Reached {
    Here(Change),
    Go(Route),
    Out,
    /// Back to the script, as it was.
    Script,
    /// Back to it, and this is its keyboard. Without a name it is as usual.
    ScriptWith(LayoutName),
    /// Back to it, and all scripts have another keyboard now.
    ScriptWithUsual,
}

/// A row of the options.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Keyboard,
    Way,
    Text(Field),
    Remember,
    ToPair,
    Pairings,
    Shuffle,
    Reset,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Field {
    Maker,
    Product,
    Numbers,
    Name,
    Address,
}

impl Setting {
    /// Only what has to do with the way to the computer.
    pub const fn all(way: Way) -> &'static [Self] {
        match way {
            Way::Cable => &[
                Self::Keyboard,
                Self::Way,
                Self::Text(Field::Maker),
                Self::Text(Field::Product),
                Self::Text(Field::Numbers),
                Self::Shuffle,
                Self::Reset,
            ],
            Way::Bluetooth => &[
                Self::Keyboard,
                Self::Way,
                Self::Text(Field::Name),
                Self::Text(Field::Address),
                Self::Remember,
                Self::ToPair,
                Self::Pairings,
                Self::Shuffle,
                Self::Reset,
            ],
        }
    }

    fn at(selected: usize, way: Way) -> Self {
        let all = Self::all(way);
        all.get(within(selected, all.len())).copied().unwrap_or(Self::Keyboard)
    }

    fn row_of(self, way: Way) -> usize {
        Self::all(way).iter().position(|setting| *setting == self).unwrap_or(0)
    }
}

impl Field {
    const fn title(self) -> Both {
        match self {
            Self::Maker => MAKER,
            Self::Product => PRODUCT,
            Self::Numbers => USB_NUMBERS,
            Self::Name => BLUETOOTH_NAME,
            Self::Address => ADDRESS,
        }
    }

    const fn view(self) -> &'static str {
        match self {
            Self::Maker => "maker",
            Self::Product => "product",
            Self::Numbers => "numbers",
            Self::Name => "name",
            Self::Address => "address",
        }
    }

    /// With what is there now.
    fn keyboard(self, options: &Options) -> Keyboard {
        let name = |most| Keyboard::new(Alphabet::Name, most);
        let [maker, product] = options.numbers();
        let numbers = Text::<8>::from_format(format_args!("{maker:04X}{product:04X}"));
        let (keyboard, text) = match self {
            Self::Maker => (name(31), options.usb_maker.as_str()),
            Self::Product => (name(31), options.usb_product.as_str()),
            Self::Name => (name(19), options.bluetooth_name.as_str()),
            Self::Numbers => (Keyboard::new(Alphabet::Hex, 8).with_lengths(&[8]), numbers.as_str()),
            Self::Address => (Keyboard::new(Alphabet::Hex, 12).with_lengths(&[12]), options.bluetooth_address.as_str()),
        };
        keyboard.clone().with_text(text).unwrap_or(keyboard)
    }

    fn save(self, text: &str, options: &mut Options) -> Saved {
        let place = match self {
            Self::Maker => &mut options.usb_maker,
            Self::Product => &mut options.usb_product,
            Self::Name => return keep(&mut options.bluetooth_name, text),
            Self::Numbers => {
                let given = Options::with_numbers(text);
                // What is as usual follows the usual one.
                let is_usual = given.numbers() == Options::default().numbers();
                options.usb_numbers = if is_usual { Digits::default() } else { given.usb_numbers };
                return Saved::AsGiven;
            }
            Self::Address => {
                let given = Digits::<12>::given(text);
                let Some(bytes) = given.bytes::<6>().filter(|bytes| *bytes != [0; 6]) else {
                    options.bluetooth_address = Digits::default();
                    return Saved::AsGiven;
                };
                let valid = made_valid(bytes);
                options.bluetooth_address = Digits::of(&valid);
                let digit = options.bluetooth_address.as_str().chars().next().unwrap_or('C');
                return if valid == bytes { Saved::AsGiven } else { Saved::Corrected(digit) };
            }
        };
        keep(place, text)
    }
}

enum Saved {
    AsGiven,
    Corrected(char),
    TooLong,
}

/// A letter with an accent takes the room of two.
fn keep<const BYTES: usize>(place: &mut Text<BYTES>, text: &str) -> Saved {
    let Some(text) = Text::whole(text) else { return Saved::TooLong };
    *place = text;
    Saved::AsGiven
}

fn is_us(layout: &str) -> bool {
    layout.is_empty() || layout.eq_ignore_ascii_case("en-US")
}

/// A keyboard of the list, by the name of its file.
struct Layout<'a> {
    name: &'a str,
    is_ours: bool,
    is_whole: bool,
}

/// Those of the firmware, and after them those of the card.
fn layouts(on_card: &OnCard, language: Language) -> impl Iterator<Item = Layout<'_>> {
    let ours = sorted(language).into_iter().map(|one| Layout { name: one.name, is_ours: true, is_whole: true });
    ours.chain(on_card.get().map(|(name, is_whole)| Layout { name, is_ours: false, is_whole }))
}

impl Choosing {
    /// A script led here, and gets what is chosen.
    pub const fn is_of_script(&self) -> bool {
        matches!(self.from, From::Script { .. } | From::Gone)
    }

    pub const fn options(selected: usize) -> Self {
        Self { from: From::Elsewhere, page: Page::Options { selected, now: Now::Nothing } }
    }

    /// The options, on the row that gives other numbers, and it does.
    pub fn shuffling(way: Way) -> Self {
        let selected = Setting::Shuffle.row_of(way);
        Self { from: From::Elsewhere, page: Page::Options { selected, now: Now::Shuffles } }
    }

    pub fn layouts() -> Self {
        Self::layouts_from(From::Elsewhere)
    }

    /// For one script alone, which has this one by now.
    pub fn for_script(is_kept: bool, now: LayoutName) -> Self {
        Self::layouts_from(From::Script { is_kept, now })
    }

    /// For all scripts, while one waits.
    pub fn usual_for_script() -> Self {
        Self::layouts_from(From::Gone)
    }

    fn layouts_from(from: From) -> Self {
        let page = Page::Layouts { on_card: OnCard::default(), is_listed: false, selected: None, is_damaged: false };
        Self { from, page }
    }

    pub const fn is_marked(&self) -> bool {
        matches!(self.page, Page::Options { now: Now::WasReset, .. })
    }

    pub fn unmark(&mut self) {
        if let Page::Options { now, .. } = &mut self.page {
            *now = Now::Nothing;
        }
    }

    pub const fn work(&self) -> Option<Work> {
        match self.page {
            Page::Layouts { is_listed: false, .. } => Some(Work::Layouts),
            Page::Options { now: Now::Shuffles, .. } => Some(Work::Shuffle),
            _ => None,
        }
    }

    /// The work is over, or nobody wants it any more.
    pub fn stop(&mut self) {
        match &mut self.page {
            Page::Layouts { is_listed, .. } => *is_listed = true,
            Page::Options { now: now @ Now::Shuffles, .. } => *now = Now::Nothing,
            _ => {}
        }
    }

    pub fn was_shuffled(&self) -> Option<&str> {
        match &self.page {
            Page::Options { now: Now::Shuffled(digits), .. } => Some(digits.as_str()),
            _ => None,
        }
    }

    pub fn begins(&mut self) {
        if let Page::Layouts { on_card, .. } = &mut self.page {
            *on_card = OnCard::default();
        }
    }

    pub fn found(&mut self, name: &str, is_whole: bool) {
        if let Page::Layouts { on_card, .. } = &mut self.page {
            on_card.push(name, is_whole);
        }
    }

    pub fn shuffled(&mut self, bytes: [u8; 6], options: &mut Options) {
        let digits = match (options.by, bytes) {
            (Way::Cable, [a, b, c, d, ..]) => {
                options.usb_numbers = Digits::of(&[a, b, c, d]);
                Digits::given(options.usb_numbers.as_str())
            }
            (Way::Bluetooth, bytes) => {
                options.bluetooth_address = Digits::of(&made_valid(bytes));
                options.bluetooth_address.clone()
            }
        };
        if let Page::Options { now, .. } = &mut self.page {
            *now = Now::Shuffled(digits);
        }
    }

    pub fn did_not_open(&mut self, code: ProblemCode) {
        self.page = Page::NotOpened { is_full: code == ProblemCode::TooManyOpen };
    }

    pub const fn on_card(&self) -> Option<&OnCard> {
        match &self.page {
            Page::Layouts { on_card, .. } => Some(on_card),
            _ => None,
        }
    }

    /// Of the options, which open again on it.
    pub const fn row(&self) -> Option<usize> {
        match self.page {
            Page::Options { selected, .. } => Some(selected),
            _ => None,
        }
    }

    /// Back in the options, on the row that this was opened from.
    fn go_back(&mut self, setting: Setting, way: Way) -> Reached {
        self.page = Page::Options { selected: setting.row_of(way), now: Now::Nothing };
        Reached::Here(Change::Returned)
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Reached {
        let is_back = touch == Touch::Press(Key::Back);
        let (language, turn, now) = (around.settings().language, around.settings().turn, around.now);
        let options = &mut *around.options;
        let way = options.by;
        match &mut self.page {
            Page::Typing { field, keyboard } => {
                let field = *field;
                match keyboard.touch(touch, is_ok, turn, now) {
                    Typing::Going => return Reached::Here(Change::Moved),
                    Typing::Left => {}
                    Typing::Saved => match field.save(keyboard.text(), options) {
                        Saved::AsGiven => {}
                        Saved::Corrected(digit) => {
                            self.page = Page::Corrected { digit };
                            return Reached::Here(Change::Opened);
                        }
                        Saved::TooLong => {
                            let text = Text::<{ 4 * oxiflipper_design::LONGEST }>::of(keyboard.text());
                            keyboard.offer(text.as_str());
                            return Reached::Here(Change::Corrected);
                        }
                    },
                }
                self.go_back(Setting::Text(field), way)
            }
            _ if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => Reached::Here(Change::Stay),
            Page::Options { .. } if is_back => Reached::Out,
            Page::Options { selected, .. } => {
                let setting = Setting::at(*selected, way);
                let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
                if is_ok || is_sideways {
                    return self.choose(setting, touch == Touch::Press(Key::Left), is_ok, options);
                }
                *selected = step(*selected, Setting::all(way).len(), touch);
                self.unmark();
                Reached::Here(Change::Moved)
            }
            Page::Reset { selected } if is_ok || is_back => {
                let is_wanted = is_ok && *selected == 1;
                if is_wanted {
                    options.reset(way);
                }
                let reached = self.go_back(Setting::Reset, way);
                if let (Page::Options { now, .. }, true) = (&mut self.page, is_wanted) {
                    *now = Now::WasReset;
                }
                reached
            }
            Page::Reset { selected } => {
                *selected = step(*selected, 2, touch);
                Reached::Here(Change::Moved)
            }
            Page::Layouts { is_damaged, .. } if *is_damaged => {
                if !is_ok && !is_back {
                    return Reached::Here(Change::Stay);
                }
                *is_damaged = false;
                Reached::Here(Change::Returned)
            }
            Page::Layouts { .. } if is_back => match self.from {
                From::Options => self.go_back(Setting::Keyboard, way),
                From::Script { .. } | From::Gone => Reached::Script,
                From::Elsewhere => Reached::Out,
            },
            Page::Layouts { on_card, selected, is_damaged, .. } => {
                let is_on = chosen(&self.from, on_card, *selected, options, language);
                if !is_ok {
                    // The last row only says that there are more.
                    let rows = count(&self.from, on_card, language) - usize::from(on_card.is_cut());
                    *selected = Some(leap(is_on, rows, touch));
                    return Reached::Here(Change::Moved);
                }
                let Some(at) = is_on.checked_sub(self.from.rows()) else {
                    return Reached::ScriptWith(LayoutName::default());
                };
                let Some(Layout { name, is_whole, .. }) = layouts(on_card, language).nth(at) else {
                    return Reached::Here(Change::Stay);
                };
                if !is_whole {
                    *is_damaged = true;
                    return Reached::Here(Change::Opened);
                }
                let name = LayoutName::of(name);
                if let From::Script { .. } = self.from {
                    return Reached::ScriptWith(name);
                }
                options.layout = if is_us(name.as_str()) { LayoutName::default() } else { name };
                match self.from {
                    From::Options => self.go_back(Setting::Keyboard, way),
                    From::Script { .. } | From::Gone => Reached::ScriptWithUsual,
                    From::Elsewhere => Reached::Out,
                }
            }
            Page::Corrected { .. } if is_ok || is_back => self.go_back(Setting::Text(Field::Address), way),
            Page::NotOpened { .. } if is_ok || is_back => self.go_back(Setting::Pairings, way),
            Page::Corrected { .. } | Page::NotOpened { .. } => Reached::Here(Change::Stay),
        }
    }

    /// OK on a row of the options, or an arrow, which only changes what has arrows around it.
    fn choose(&mut self, setting: Setting, is_left: bool, is_ok: bool, options: &mut Options) -> Reached {
        match setting {
            Setting::Way => options.by = options.by.other(),
            Setting::ToPair => {
                let at = Pair::ALL.iter().position(|pair| *pair == options.bluetooth_pair).unwrap_or(0);
                let next = if is_left { at + Pair::ALL.len() - 1 } else { at + 1 } % Pair::ALL.len();
                options.bluetooth_pair = Pair::ALL[next];
            }
            _ if !is_ok => return Reached::Here(Change::Stay),
            Setting::Remember => options.bluetooth_remember = !options.bluetooth_remember,
            Setting::Shuffle => {
                if let Page::Options { now, .. } = &mut self.page {
                    *now = Now::Shuffles;
                }
            }
            Setting::Keyboard => {
                *self = Self::layouts_from(From::Options);
                return Reached::Here(Change::Opened);
            }
            Setting::Text(field) => {
                self.page = Page::Typing { field, keyboard: field.keyboard(options) };
                return Reached::Here(Change::Opened);
            }
            Setting::Reset => {
                self.page = Page::Reset { selected: 0 };
                return Reached::Here(Change::Opened);
            }
            Setting::Pairings => return Reached::Go(Route::to("connection")),
        }
        Reached::Here(Change::Moved)
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let message = |heading, body| Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
        let close = Some(Action::press(sight.say(CLOSE)));
        let options = sight.options;
        match &self.page {
            Page::Options { selected, now } => {
                let way = options.by;
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show_setting(Setting::at(at, way), way, *now == Now::WasReset, sight, show);
                };
                let count = Setting::all(way).len();
                let list = List { count, selected: *selected, row: &row, empty: None };
                to.view("options", &View::new(sight.say(OPTIONS), Content::List(list)));
            }
            Page::Reset { selected } => {
                let (icon, thing, words) = match options.by {
                    Way::Cable => (Icon::Usb, "USB", LOSES_USB),
                    Way::Bluetooth => (Icon::Bluetooth, "Bluetooth", LOSES_BLUETOOTH),
                };
                let answers = [Action::press(sight.say(common::KEEP)), Action::press(sight.say(RESET))];
                let (thing, words, selected) = (Name(thing), sight.say(words), *selected);
                let question = Question { icon, thing, words, by: "", answers: &answers, selected };
                to.view("reset", &View::new(sight.say(RESET_IT), Content::Question(question)));
            }
            Page::Layouts { on_card, selected, is_damaged, .. } => {
                let language = sight.language();
                let selected = chosen(&self.from, on_card, *selected, options, language);
                let above = self.from.rows();
                if *is_damaged {
                    let at = selected.saturating_sub(above);
                    let name = layouts(on_card, language).nth(at).map_or("", |layout| layout.name);
                    let message = message(sight.say(NOT_A_KEYBOARD), sight.say(HAS_256));
                    let view = View::new(Name(name), Content::Message(message));
                    return to.view("layout.damaged", &View { action: close, ..view });
                }
                let in_use = self.from.in_use(options);
                // The choice for one script is written on the card.
                let use_it = Action::press(sight.say(common::USE));
                let choose = if above > 0 { use_it.commits() } else { use_it };
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(at) = at.checked_sub(above) else {
                        let is_on = Detail::Chosen(in_use.is_empty());
                        return show(Row::new(sight.say(DEFAULT), choose).detail(is_on));
                    };
                    let Some(layout) = layouts(on_card, language).nth(at) else {
                        return show(Row::fact(sight.say(common::NOT_ALL), ""));
                    };
                    if !layout.is_whole {
                        let open = Action::press(sight.say(common::OPEN));
                        return show(Row::new(Name(layout.name), open).detail(Detail::Text(sight.say(DAMAGED).into())));
                    }
                    let row = match layout.is_ours {
                        true => Row::new(called(layout.name, language), choose),
                        false => Row::new(Name(layout.name), choose),
                    };
                    show(row.detail(Detail::Chosen(self.from.is_one(layout.name, options))));
                };
                let list = List { count: count(&self.from, on_card, language), selected, row: &row, empty: None };
                to.view("layout", &View::new(sight.say(KEYBOARD), Content::List(list)));
            }
            Page::Typing { field, keyboard } => {
                let words = Commands {
                    save: sight.say(SAVE),
                    space: sight.say(SPACE),
                    erase: sight.say(ERASE),
                    all: sight.say(ALL),
                    taken: sight.say(TOO_LONG),
                };
                to.view(field.view(), &View::new(sight.say(field.title()), Content::Keyboard { keyboard, words }));
            }
            Page::Corrected { digit } => {
                let heading = first_digit(*digit, sight.language());
                let message = Message {
                    picture: Picture::Icon(Icon::Bluetooth),
                    ..message(heading.as_str(), sight.say(ASKS_FOR_IT))
                };
                let view = View::new(sight.say(ADDRESS), Content::Message(message));
                to.view("address.changed", &View { action: close, ..view });
            }
            Page::NotOpened { is_full } => {
                let (heading, body) = match is_full {
                    true => (common::TOO_MANY, common::GO_BACK_A_FEW),
                    false => (common::DOES_NOT_OPEN, common::GO_BACK),
                };
                let message = message(sight.say(heading), sight.say(body));
                let view = View::new(sight.say(PAIRINGS), Content::Message(message));
                to.view("options.closed", &View { action: close, ..view });
            }
        }
    }

    /// The rows of the other way to the computer.
    pub fn scenes_with(give: &mut dyn FnMut(&'static str, Self, Options)) {
        for (words, setting) in [
            ("bluetooth", Setting::Way),
            ("bluetooth-name", Setting::Text(Field::Name)),
            ("bluetooth-address", Setting::Text(Field::Address)),
            ("bluetooth-remember", Setting::Remember),
            ("bluetooth-pair", Setting::ToPair),
            ("bluetooth-pairings", Setting::Pairings),
            ("bluetooth-reset", Setting::Reset),
        ] {
            let page = Page::Options { selected: setting.row_of(Way::Bluetooth), now: Now::Nothing };
            let options = Options { by: Way::Bluetooth, ..Options::default() };
            give(words, Self { from: From::Elsewhere, page }, options);
        }
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let options = |selected, now| Self { from: From::Elsewhere, page: Page::Options { selected, now } };
        give("", options(0, Now::Nothing));
        give("connect", options(1, Now::Nothing));
        give("numbers", options(4, Now::Nothing));
        give("was-reset", options(6, Now::WasReset));
        let page = |page| Self { from: From::Options, page };
        give("", page(Page::Reset { selected: 0 }));
        let on_card = |is_many: bool| {
            let mut on_card = OnCard::default();
            on_card.push("Teclado da sala", true);
            on_card.push("meu", false);
            let long = "um teclado com um nome bem comprido 0";
            let many = (b'0'..=b'9').take(if is_many { 10 } else { 0 });
            many.filter_map(|digit| {
                let mut name = LayoutName::of(long);
                name.push(char::from(digit)).then_some(name)
            })
            .for_each(|name| on_card.push(name.as_str(), true));
            on_card
        };
        let layouts = |is_many, selected, is_damaged| {
            page(Page::Layouts { on_card: on_card(is_many), is_listed: true, selected, is_damaged })
        };
        give("", layouts(false, None, false));
        give("own", layouts(false, Some(30), false));
        give("damaged", layouts(false, Some(31), false));
        give("too-many", layouts(true, Some(100), false));
        give("", layouts(false, Some(31), true));
        let of_script = |now| Self {
            from: From::Script { is_kept: true, now },
            page: Page::Layouts { on_card: on_card(false), is_listed: true, selected: None, is_damaged: false },
        };
        give("script", of_script(LayoutName::default()));
        give("script-own", of_script(LayoutName::of("pt-BR")));
        for field in [Field::Maker, Field::Product, Field::Numbers, Field::Name, Field::Address] {
            give("", page(Page::Typing { field, keyboard: field.keyboard(&Options::default()) }));
        }
        let mut keyboard = Keyboard::new(Alphabet::Name, 31);
        keyboard.offer("Instituição São João da Boa Vist");
        give("too-long", page(Page::Typing { field: Field::Maker, keyboard }));
        give("", page(Page::Corrected { digit: 'C' }));
        give("", page(Page::NotOpened { is_full: true }));
    }
}

impl From {
    /// The rows over the keyboards: "Default".
    const fn rows(&self) -> usize {
        matches!(self, Self::Script { is_kept: true, .. }) as usize
    }

    /// The name of the one that is chosen, or nothing when that is the usual one.
    fn in_use<'a>(&'a self, options: &'a Options) -> &'a str {
        match self {
            Self::Script { now, .. } => now.as_str(),
            _ if options.layout.as_str().is_empty() => "en-US",
            _ => options.layout.as_str(),
        }
    }

    fn is_one(&self, name: &str, options: &Options) -> bool {
        self.in_use(options).eq_ignore_ascii_case(name)
    }
}

fn count(from: &From, on_card: &OnCard, language: Language) -> usize {
    from.rows() + layouts(on_card, language).count() + usize::from(on_card.is_cut())
}

/// The row that is selected. Until the person moves, that is the one of the keyboard in use.
fn chosen(from: &From, on_card: &OnCard, selected: Option<usize>, options: &Options, language: Language) -> usize {
    let in_use = || layouts(on_card, language).position(|layout| from.is_one(layout.name, options));
    let selected = selected.unwrap_or_else(|| in_use().map_or(0, |at| at + from.rows()));
    within(selected, count(from, on_card, language))
}

fn show_setting(
    setting: Setting,
    way: Way,
    was_reset: bool,
    sight: &Sight<'_, Options>,
    show: &mut dyn FnMut(Row<'_>),
) {
    let options = sight.options;
    let is_upright = sight.settings.turn == Turn::Portrait;
    let change = Action::press(sight.say(common::CHANGE));
    let text = |text: &str, show: &mut dyn FnMut(Row<'_>), words: Both| {
        let value = if text.is_empty() { sight.say(DEFAULT).into() } else { Name(text).into() };
        show(Row::new(sight.say(words), change).detail(Detail::Text(value)));
    };
    match setting {
        Setting::Keyboard => {
            let layout = options.layout.as_str();
            let name = called(layout, sight.language());
            let name = if crate::keyboards::is_ours(layout) { name.into() } else { Name(name).into() };
            show(Row::new(sight.say(KEYBOARD), change).detail(Detail::Text(name)));
        }
        Setting::Way => {
            let now = Detail::Choice(sight.say(way.words()).into());
            show(Row::new(sight.say(CONNECT_BY), change).detail(now));
        }
        Setting::Text(Field::Maker) => text(options.usb_maker.as_str(), show, MAKER),
        Setting::Text(Field::Product) => text(options.usb_product.as_str(), show, PRODUCT),
        Setting::Text(Field::Numbers) => {
            let [maker, product] = options.numbers();
            let numbers = Text::<9>::from_format(format_args!("{maker:04X}:{product:04X}"));
            text(numbers.as_str(), show, NUMBERS);
        }
        Setting::Text(Field::Name) => text(options.bluetooth_name.as_str(), show, NAME),
        Setting::Text(Field::Address) => {
            let address = options.bluetooth_address.bytes::<6>().map(|[a, b, c, d, e, f]| {
                Text::<17>::from_format(format_args!("{a:02X}:{b:02X}:{c:02X}:{d:02X}:{e:02X}:{f:02X}"))
            });
            text(address.as_ref().map_or("", Text::as_str), show, ADDRESS);
        }
        Setting::Remember => {
            show(
                Row::new(sight.say(if is_upright { REMEMBER_SHORT } else { REMEMBER }), change)
                    .detail(Detail::Switch(options.bluetooth_remember)),
            );
        }
        Setting::ToPair => {
            let pair = Detail::Choice(sight.say(options.bluetooth_pair.words()).into());
            show(Row::new(sight.say(TO_PAIR), change).detail(pair));
        }
        Setting::Pairings => {
            let open = Action::press(sight.say(common::OPEN));
            show(Row::new(sight.say(PAIRINGS), open).detail(Detail::More));
        }
        Setting::Shuffle => {
            let what = match way {
                _ if is_upright => SHUFFLE,
                Way::Cable => RANDOM_NUMBERS,
                Way::Bluetooth => RANDOM_ADDRESS,
            };
            show(Row::of(Action::press(sight.say(what))));
        }
        Setting::Reset => {
            let row = Row::of(Action::press(sight.say(RESET)));
            show(if was_reset { row.detail(Detail::Chosen(true)) } else { row });
        }
    }
}
