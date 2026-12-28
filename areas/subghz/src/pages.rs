// SPDX-License-Identifier: GPL-3.0-only

//! The options of listening, the radio itself, where it may send, and the frequencies to choose from.

use core::{array::from_fn, iter::successors};

use oxiflipper_design::{
    Action, Content, Detail, Details, Dial, Dialing, Fact, Icon, Key, Line, List as Rows, Message, Name, Picture,
    Question, Row, Text, View,
};
use oxiflipper_ports::codes::Settings;
use oxiflipper_ports::{Band, Region};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Around, Both, Change, Choice, Shown, Sight, Step, Wish, words::common};

use crate::{
    For, Gps, Hertz, List, ListEdit, Lists, Module, Options, Problem, Screen, Sheet, Subghz,
    facts::yes,
    listen::long,
    part::{Cut, Group, has},
    words,
};

const SEVERAL: Both = Both("Several", "Várias");
const RESET: Both = Both("Reset", "Restaurar");
const NOTHING_IGNORED: Both = Both("None", "Nada");
const ALL: Both = Both("All", "Todas");
const TYPE_IT: Both = Both("Type it", "Digitar");
const LAST_ONE: Both = Both("Last one", "A última");
const NOT_THERE: Both = Both("This radio cannot reach it", "Este rádio não alcança");
const FREQUENCIES: Both = Both("Frequencies", "Frequências");
const COUNTRY: Both = Both("Country", "País");
const BANDS: Both = Both("Bands, in MHz", "Faixas, em MHz");
const ALLOW_MORE: Both = Both("Allow, in MHz:", "Liberar MHz:");
const WAIT: Both = Both("Wait", "Espere");
const NOT_SET: Both = Both("Not set", "Nenhum");
/// What the switches are called where the name of one has to fit beside its value, also in portrait.
const SAVE_BY: Both = Both("Save", "Salvar");
const BY_HAND: Both = Both("By hand", "À mão");
const NAME: Both = Both("Suggest name", "Sugerir nome");
const GATE: Both = Both("Gate", "Portão");
const KIND: Both = Both("Type", "Tipo");
const MINE: Both = Both("Mine", "Minhas");
const FOR_HOPPING: Both = Both("For scanning", "Para várias");
const OURS_TOO: Both = Both("Ours too", "De fábrica");
const NONE: Both = Both("None", "Nenhuma");
const USE_NOW: Both = Both("Use now", "Usar agora");
/// How many things can be done with a frequency of the person.
pub(crate) const OWN: usize = 2;
const NO_MODULE: Both = Both("No module", "Sem módulo");
const GPS_NOW: Both = Both("GPS now", "GPS agora");

/// The rows of the region.
#[derive(Clone, Copy)]
pub(crate) enum RegionRow {
    Country,
    /// What the two after it are about.
    AllowMore,
    Beyond,
    Wider,
}

impl RegionRow {
    pub const ALL: [Self; 4] = [Self::Country, Self::AllowMore, Self::Beyond, Self::Wider];
}

/// The rows of the options of listening.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListenOption {
    Frequency,
    /// Looks for it.
    Find,
    Modulation,
    Hop,
    Unknown,
    Ignore,
    Repeats,
    WhenFull,
    SaveAll,
    Sound,
    /// It goes on listening behind that, so it is only there while it does.
    Lock,
    Reset,
    Radio,
}

impl ListenOption {
    const ALL: [Self; 13] = [
        Self::Frequency,
        Self::Find,
        Self::Modulation,
        Self::Hop,
        Self::Unknown,
        Self::Ignore,
        Self::Repeats,
        Self::WhenFull,
        Self::SaveAll,
        Self::Sound,
        Self::Lock,
        Self::Reset,
        Self::Radio,
    ];
}

/// The rows of the radio itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RadioOption {
    Region,
    Frequencies,
    CounterStep,
    NameByKind,
    Gps,
    /// How it goes with it, while it is on.
    GpsNow,
    GpsPins,
    Module,
    ModulePin,
    DataPin,
}

impl RadioOption {
    const ALL: [Self; 10] = [
        Self::Region,
        Self::Frequencies,
        Self::CounterStep,
        Self::NameByKind,
        Self::Gps,
        Self::GpsNow,
        Self::GpsPins,
        Self::Module,
        Self::ModulePin,
        Self::DataPin,
    ];
}

/// A row where a frequency is chosen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// It is looked for in the air.
    Found,
    /// The one that was used last, whatever that is by then.
    Last,
    Hertz(u32),
    All,
    Typed,
}

/// The one after this, or the one before it. After the last one comes the first.
pub(crate) fn next<C: Choice>(value: C, is_next: bool) -> C {
    let count = C::ALL.len();
    let at = C::ALL.iter().position(|other| *other == value).unwrap_or(0);
    let at = if is_next { at + 1 } else { at + count - 1 } % count;
    C::ALL.get(at).copied().unwrap_or(value)
}

fn country(region: &Region) -> Option<Text<4>> {
    str::from_utf8(&region.country).ok().map(Text::of)
}

/// "433.05 to 434.79", and "12 dBm, 10%".
fn between(band: &Band, sight: &Sight<'_, Options>) -> (Text<32>, Text<32>) {
    let number = |hertz: u32| Text::<12>::of(long(hertz).as_str().trim_end_matches('0').trim_end_matches('.'));
    let (from, to) = (number(band.from), number(band.to));
    let name = format_args!("{} {} {}", from.as_str(), sight.say(Both("to", "a")), to.as_str());
    let most = format_args!("{} dBm, {}%", band.power, band.duty);
    (Text::from_format(name), Text::from_format(most))
}

impl Subghz {
    fn listen_options(&self) -> impl Iterator<Item = ListenOption> + use<> {
        let is_listening = self.is_listening();
        ListenOption::ALL.into_iter().filter(move |option| *option != ListenOption::Lock || is_listening)
    }

    fn radio_options(&self) -> impl Iterator<Item = RadioOption> + use<> {
        let has_gps = self.radio.gps != Gps::Off;
        RadioOption::ALL.into_iter().filter(move |option| *option != RadioOption::GpsNow || has_gps)
    }

    fn lists(&self) -> Lists {
        self.sheet.lists().copied().unwrap_or(Lists::NONE)
    }

    fn mine(&self) -> impl Iterator<Item = u32> + Clone + use<> {
        let lists = self.lists();
        (0..Lists::MOST).map_while(move |at| lists.of(List::Mine).nth(at))
    }

    fn frequencies(&self, of: For) -> impl Iterator<Item = Pick> + use<> {
        let lately = self.lately;
        let last = (of == For::Begin).then_some(Pick::Last);
        // In order, and none that is over them already.
        let mine = self.mine();
        let more = move |after: u32| mine.clone().filter(|hertz| *hertz > after && !lately.contains(hertz)).min();
        let first = more(0);
        let mine = successors(first, move |hertz| more(*hertz));
        let each = lately.into_iter().chain(mine).map(Pick::Hertz);
        [Pick::Found].into_iter().chain(last).chain(each).chain([Pick::All, Pick::Typed])
    }

    /// From the lowest to the highest, each one once.
    fn all_frequencies(&self) -> impl Iterator<Item = u32> + use<> {
        let lists = self.lists();
        let has_ours = lists.has_ours || lists.of(List::Mine).len() == 0;
        let mine = self.mine();
        let more = move |after: u32| {
            let ours = Settings::<0, 0>::new();
            let ours = ours.frequencies().filter(|_| has_ours).filter(|hertz| *hertz > after).min();
            mine.clone().filter(|hertz| *hertz > after).min().into_iter().chain(ours).min()
        };
        let first = more(0);
        successors(first, move |hertz| more(*hertz))
    }

    fn typed_frequency(&self) -> Option<Hertz> {
        let (whole, rest) = self.sheet.dial()?.text().split_once('.')?;
        Hertz::new((whole.parse::<u32>().ok()? * 1_000 + rest.parse::<u32>().ok()?) * 1_000)
    }

    fn type_frequency(&mut self, of: For, now: u32) -> Step {
        self.sheet.set_dial(Dial::new(long(now).as_str()));
        self.go(Screen::TypeFrequency(of))
    }

    /// It is the first of those that were used not long ago.
    pub(crate) fn used_now(&mut self, hertz: Hertz) {
        let at = self.lately.iter().position(|other| *other == hertz.get()).unwrap_or(self.lately.len() - 1);
        self.lately[..=at].rotate_right(1);
        self.lately[0] = hertz.get();
    }

    pub(crate) fn choose(&mut self, of: For, hertz: Hertz, options: &mut Options) -> Step {
        match of {
            For::List(list) => return self.go(Screen::ChangingLists(ListEdit::Add(list, hertz.get()))),
            For::Begin => {
                (options.begin_with_last, options.begin_with) = (false, hertz);
                return self.go(Screen::ChangingLists(ListEdit::First(hertz.get())));
            }
            For::Listening => {
                options.frequency = hertz;
                self.used_now(hertz);
            }
        }
        self.leave_frequencies()
    }

    fn leave_frequencies(&mut self) -> Step {
        let is_other = |screen| {
            !matches!(
                screen,
                Screen::Frequency(_)
                    | Screen::AllFrequencies(_)
                    | Screen::TypeFrequency(_)
                    | Screen::Analyzer { .. }
                    | Screen::Others
            )
        };
        if self.way.pop_to(is_other) { Change::Returned.into() } else { self.leave() }
    }

    /// How many rows the screen has to go through.
    pub(crate) fn page_rows<C: Cut>(&self) -> usize {
        match self.screen().group() {
            Group::Options if const { has::<C>(Group::Options) } => match self.screen() {
                Screen::Ignore => Options::GROUPS,
                Screen::Reset => 2,
                _ => self.listen_options().count(),
            },
            Group::Frequency if const { has::<C>(Group::Frequency) } => self.frequency_rows(),
            Group::Radio if const { has::<C>(Group::Radio) } => match self.screen() {
                Screen::Radio => self.radio_options().count(),
                Screen::Region => RegionRow::ALL.len(),
                _ => 0,
            },
            Group::Lists if const { has::<C>(Group::Lists) } => match self.screen() {
                Screen::Lists => 4,
                Screen::Own(list) => self.own_rows(list),
                Screen::OwnFrequency(..) => OWN,
                _ => 0,
            },
            _ => 0,
        }
    }

    fn frequency_rows(&self) -> usize {
        match self.screen() {
            Screen::Frequency(of) => self.frequencies(of).count(),
            Screen::AllFrequencies(_) => self.all_frequencies().count(),
            _ => 0,
        }
    }

    fn own_rows(&self, list: List) -> usize {
        1 + self.lists().of(list).len()
    }

    /// Left and Right on the row of an option.
    pub(crate) fn change_option<C: Cut>(&mut self, key: Key, around: &mut Around<'_, '_, Options>) -> Option<Step> {
        let options = &mut *around.options;
        match self.screen() {
            Screen::RecordOptions if const { has::<C>(Group::Record) } => self.change_record_option(key, options),
            Screen::Options if const { has::<C>(Group::Options) } => self.change_listen_option(key, options),
            Screen::Radio if const { has::<C>(Group::Radio) } => self.change_radio_option(key, options),
            _ => None,
        }
    }

    fn change_listen_option(&mut self, key: Key, options: &mut Options) -> Option<Step> {
        let is_next = key == Key::Right;
        match self.listen_options().nth(self.row())? {
            ListenOption::Modulation => options.modulation = self.next_modulation(options.modulation, is_next),
            ListenOption::Hop => options.hop = next(options.hop, is_next),
            ListenOption::Repeats => options.repeats = next(options.repeats, is_next),
            ListenOption::WhenFull => options.when_full = next(options.when_full, is_next),
            ListenOption::SaveAll => options.save_all = !options.save_all,
            _ => return None,
        }
        Some(Change::Moved.into())
    }

    fn change_radio_option(&mut self, key: Key, options: &mut Options) -> Option<Step> {
        let is_next = key == Key::Right;
        match self.radio_options().nth(self.row())? {
            RadioOption::Module => {
                options.module = next(options.module, is_next);
                self.has_module = None;
            }
            RadioOption::Gps => {
                options.gps = next(options.gps, is_next);
                self.sky = None;
            }
            RadioOption::CounterStep => options.counter_step = next(options.counter_step, is_next),
            RadioOption::NameByKind => options.name_by_kind = !options.name_by_kind,
            RadioOption::ModulePin => options.module_pin = next(options.module_pin, is_next),
            RadioOption::GpsPins => {
                options.gps_pins = next(options.gps_pins, is_next);
                self.sky = None;
            }
            _ => return None,
        }
        Some(Change::Moved.into())
    }

    pub(crate) fn press_page<C: Cut>(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        // What Left and Right change, OK changes as Right does.
        if matches!(self.screen(), Screen::Options | Screen::Radio)
            && let Some(step) = self.change_option::<C>(Key::Right, around)
        {
            return step;
        }
        let options = &mut *around.options;
        match self.screen().group() {
            Group::Options if const { has::<C>(Group::Options) } => self.press_options(around),
            Group::Frequency if const { has::<C>(Group::Frequency) } => self.press_frequency(options),
            Group::Radio if const { has::<C>(Group::Radio) } => self.press_radio(options),
            Group::Lists if const { has::<C>(Group::Lists) } => self.press_lists(options),
            _ => Change::Stay.into(),
        }
    }

    fn press_options(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        let row = self.row();
        let options = &mut *around.options;
        match self.screen() {
            Screen::Options => match self.listen_options().nth(row) {
                Some(ListenOption::Frequency) => return self.go(Screen::Frequency(For::Listening)),
                Some(ListenOption::Find) => return self.go(Screen::Analyzer { is_on: true }),
                Some(ListenOption::Unknown) => options.unknown = !options.unknown,
                Some(ListenOption::Ignore) => return self.go(Screen::Ignore),
                Some(ListenOption::Sound) => options.sound = !options.sound,
                Some(ListenOption::Lock) => {
                    // It stays here: the list is in another part, and nobody would listen until that one is loaded.
                    around.asks(Wish::Lock);
                    return Change::Stay.into();
                }
                Some(ListenOption::Reset) => return self.go(Screen::Reset),
                Some(ListenOption::Radio) => return self.go(Screen::Radio),
                _ => return Change::Stay.into(),
            },
            Screen::Ignore => {
                if let Some(is_ignored) = options.ignored().into_iter().nth(row) {
                    *is_ignored = !*is_ignored;
                }
            }
            _ => {
                if row == 1 {
                    options.listen_as_new();
                }
                return self.leave();
            }
        }
        Change::Moved.into()
    }

    fn press_frequency(&mut self, options: &mut Options) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Frequency(of) => match self.frequencies(of).nth(row) {
                Some(Pick::Hertz(hertz)) => {
                    let Some(hertz) = Hertz::new(hertz) else { return Change::Stay.into() };
                    self.choose(of, hertz, options)
                }
                Some(Pick::Found) => self.go(Screen::Analyzer { is_on: true }),
                Some(Pick::Last) => {
                    options.begin_with_last = true;
                    self.leave_frequencies()
                }
                Some(Pick::All) => self.go(Screen::AllFrequencies(of)),
                Some(Pick::Typed) => self.type_frequency(of, options.frequency.get()),
                None => Change::Stay.into(),
            },
            Screen::AllFrequencies(of) => match self.all_frequencies().nth(row).and_then(Hertz::new) {
                Some(hertz) => self.choose(of, hertz, options),
                None => Change::Stay.into(),
            },
            Screen::TypeFrequency(of) => match self.typed_frequency() {
                Some(hertz) => self.choose(of, hertz, options),
                None => Change::Stay.into(),
            },
            _ => Change::Stay.into(),
        }
    }

    fn press_radio(&mut self, options: &mut Options) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Radio => match self.radio_options().nth(row) {
                Some(RadioOption::Region) => return self.go(Screen::Region),
                Some(RadioOption::Frequencies) => return self.go(Screen::Lists),
                Some(RadioOption::DataPin) => options.data_pin = !options.data_pin,
                _ => return Change::Stay.into(),
            },
            Screen::Region => match RegionRow::ALL.get(row) {
                Some(RegionRow::Country) if self.sheet.region().is_some() => return self.go(Screen::Bands),
                Some(RegionRow::Beyond) if options.beyond => (options.beyond, options.wider) = (false, false),
                Some(RegionRow::Beyond) => return self.go(Screen::Allow { is_wider: false }),
                Some(RegionRow::Wider) if options.wider => options.wider = false,
                Some(RegionRow::Wider) => return self.go(Screen::Allow { is_wider: true }),
                _ => return Change::Stay.into(),
            },
            Screen::Allow { is_wider } => {
                (options.beyond, options.wider) = (true, options.wider || is_wider);
                return self.leave();
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn press_lists(&mut self, options: &mut Options) -> Step {
        let row = self.row();
        match self.screen() {
            Screen::Lists => match row {
                0 => self.go(Screen::Own(List::Mine)),
                1 => self.go(Screen::Own(List::Hopping)),
                2 => {
                    let has_ours = self.lists().has_ours;
                    self.go(Screen::ChangingLists(ListEdit::Ours(!has_ours)))
                }
                _ => self.go(Screen::Frequency(For::Begin)),
            },
            Screen::Own(list) => {
                let Some(at) = row.checked_sub(1) else {
                    return self.type_frequency(For::List(list), options.frequency.get());
                };
                match self.lists().of(list).nth(at) {
                    Some(hertz) => self.go(Screen::OwnFrequency(list, hertz)),
                    None => Change::Stay.into(),
                }
            }
            Screen::OwnFrequency(_, hertz) if row == 0 => match Hertz::new(hertz) {
                Some(hertz) => self.listen_there(hertz, options),
                None => Change::Stay.into(),
            },
            Screen::OwnFrequency(list, hertz) => {
                self.way.replace(Screen::ChangingLists(ListEdit::Remove(list, hertz)));
                Change::Opened.into()
            }
            Screen::RemovedFrequency(list, hertz) => {
                self.way.replace(Screen::ChangingLists(ListEdit::Add(list, hertz)));
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    pub(crate) fn were_changed(&mut self, edit: ListEdit, failure: Option<ProblemCode>) -> Step {
        let screen = Screen::ChangingLists(edit);
        if self.screen() != screen {
            return Change::Stay.into();
        }
        if let Some(code) = failure {
            if let Some(step) = self.card_trouble(code) {
                return step;
            }
            return self.fail_instead(Problem::file(words::NOT_SAVED, code).again(screen));
        }
        if let ListEdit::Remove(list, hertz) = edit {
            self.way.replace(Screen::RemovedFrequency(list, hertz));
            return Change::Opened.into();
        }
        self.way.pop_to(|screen| matches!(screen, Screen::Own(_) | Screen::Lists));
        Change::Returned.into()
    }

    pub(crate) fn show_page<C: Cut>(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen().group() {
            Group::Options if const { has::<C>(Group::Options) } => self.show_options(to, sight),
            Group::Frequency if const { has::<C>(Group::Frequency) } => self.show_frequency(to, sight),
            Group::Radio if const { has::<C>(Group::Radio) } => self.show_radio(to, sight),
            Group::Lists if const { has::<C>(Group::Lists) } => self.show_lists(to, sight),
            _ => {}
        }
    }

    fn show_options(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Options => self.show_listen_options(to, sight),
            Screen::Ignore => {
                const KINDS: [Both; Options::GROUPS] = [
                    Both("Cars", "Carros"),
                    Both("Alarms", "Alarmes"),
                    Both("Sensors", "Sensores"),
                    Both("Princeton", "Princeton"),
                    Both("Nice Flor-S", "Nice Flor-S"),
                    Both("Weather", "Clima"),
                    Both("Tires", "Pneus"),
                ];
                let ignored = sight.options.is_ignored();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let change = Action::press(sight.say(common::CHANGE));
                    show(Row::new(sight.say(KINDS[at]), change).detail(Detail::Switch(ignored[at])));
                };
                let list = Rows { count: KINDS.len(), selected: self.row(), row: &row, empty: None };
                to.view("ignore", &View::new(sight.say(words::IGNORE), Content::Menu(list)));
            }
            Screen::Reset => {
                let answers =
                    [Action::press(sight.say(Both("Keep", "Manter"))), Action::press(sight.say(RESET)).commits()];
                let question = Question {
                    icon: Icon::Settings,
                    thing: Name(sight.say(Both("Listening options", "Opções de ouvir"))),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: self.row(),
                };
                to.view("reset", &View::new(sight.say(Both("Reset?", "Restaurar?")), Content::Question(question)));
            }
            _ => {}
        }
    }

    fn show_frequency(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::TypeFrequency(of) => {
                let Some(dial) = self.sheet.dial() else { return };
                let is_there = self.typed_frequency().is_some();
                let note = if is_there { "" } else { sight.say(NOT_THERE) };
                let words = if let For::List(_) = of { words::SAVE } else { common::USE };
                let action = is_there.then(|| of.taken_by(Action::press(sight.say(words))));
                let dialing = Dialing { dial, unit: "MHz", note };
                let view = View::new(sight.say(words::FREQUENCY), Content::Dial(dialing));
                to.view("frequency.type", &View { action, ..view });
            }
            _ => self.show_frequencies(to, sight),
        }
    }

    fn show_radio(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Radio => self.show_radio_options(to, sight),
            Screen::Region => self.show_region(to, sight),
            Screen::Bands => self.show_bands(to, sight),
            Screen::Allow { is_wider } => {
                let (title, heading, body) = if is_wider {
                    (
                        Both("281 to 962 MHz", "281 a 962 MHz"),
                        Both("It may break the radio", "Pode queimar o rádio"),
                        Both("And reach medical devices", "E afetar aparelhos médicos"),
                    )
                } else {
                    (
                        Both("300 to 928 MHz", "300 a 928 MHz"),
                        Both("Is it legal there?", "É permitido aí?"),
                        Both("You answer for what you send", "Quem envia responde por isso"),
                    )
                };
                let message = Message {
                    picture: Picture::Icon(Icon::Warning),
                    heading: sight.say(heading),
                    body: sight.say(body),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(Both("Allow", "Permitir"))).commits());
                let back = Some(sight.say(yes(false)));
                to.view("allow", &View { action, back, ..View::new(sight.say(title), Content::Message(message)) });
            }
            _ => {}
        }
    }

    fn show_lists(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Lists => self.show_both_lists(to, sight),
            Screen::Own(list) => self.show_own(list, to, sight),
            Screen::OwnFrequency(_, hertz) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::of(match at {
                        0 => Action::press(sight.say(USE_NOW)),
                        _ => Action::press(sight.say(words::REMOVE)).commits(),
                    }));
                };
                let list = Rows { count: OWN, selected: self.row(), row: &row, empty: None };
                to.view("lists.one", &View::new(Name(long(hertz).as_str()), Content::Menu(list)));
            }
            Screen::RemovedFrequency(_, hertz) => {
                let name = long(hertz);
                let message = Message {
                    picture: Picture::Icon(Icon::Check),
                    heading: sight.say(words::REMOVED),
                    body: "",
                    progress: None,
                };
                let action = Some(Action::press(sight.say(words::UNDO)).commits());
                let view = View::new(Name(name.as_str()), Content::Message(message));
                to.view("lists.removed", &View { action, ..view });
            }
            _ => {
                to.view("lists.saving", &View::new(sight.say(FREQUENCIES), Content::Loading(sight.say(words::SAVING))))
            }
        }
    }

    fn show_listen_options(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let options = sight.options;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let change = Action::press(sight.say(common::CHANGE));
            let open = Action::press(sight.say(common::OPEN));
            let choice = |name: Both, value: Both| {
                Row::new(sight.say(name), change).detail(Detail::Choice(sight.say(value).into()))
            };
            let switch = |name: Both, is_on| Row::new(sight.say(name), change).detail(Detail::Switch(is_on));
            let frequency = long(options.frequency.get());
            let count = options.is_ignored().into_iter().filter(|is_ignored| *is_ignored).count();
            let kinds = sight.say(if count == 1 { Both("kind", "tipo") } else { Both("kinds", "tipos") });
            let ignored = match count {
                0 => Line::of(sight.say(NOTHING_IGNORED)),
                _ => Line::from_format(format_args!("{count} {kinds}")),
            };
            let Some(option) = self.listen_options().nth(at) else { return };
            show(match option {
                ListenOption::Frequency if options.hop.strength().is_some() => {
                    Row::new(sight.say(words::FREQUENCY), change).detail(Detail::Text(sight.say(SEVERAL).into()))
                }
                ListenOption::Frequency => {
                    Row::new(sight.say(words::FREQUENCY), change).detail(Detail::Text(frequency.as_str().into()))
                }
                ListenOption::Find => Row::new(sight.say(words::FIND), open).detail(Detail::More),
                ListenOption::Modulation => Row::new(sight.say(words::MODULATION), change)
                    .detail(Detail::Choice(options.modulation.as_str().into())),
                ListenOption::Hop => choice(words::HOP, options.hop.words()),
                ListenOption::Unknown => switch(words::UNKNOWN_ONES, options.unknown),
                ListenOption::Ignore => {
                    Row::new(sight.say(words::IGNORE), open).detail(Detail::Text(ignored.as_str().into()))
                }
                ListenOption::Repeats => choice(words::REPEATS, options.repeats.words()),
                ListenOption::WhenFull => choice(words::LIST_FULL, options.when_full.words()),
                ListenOption::SaveAll => choice(SAVE_BY, if options.save_all { words::ALL_OF_IT } else { BY_HAND }),
                ListenOption::Sound => switch(words::SOUND, options.sound),
                ListenOption::Lock => Row::of(Action::press(sight.say(words::LOCK))),
                ListenOption::Reset => Row::of(Action::press(sight.say(RESET))),
                ListenOption::Radio => Row::new(sight.say(words::SETTINGS), open).detail(Detail::More),
            });
        };
        let list = Rows { count: self.listen_options().count(), selected: self.row(), row: &row, empty: None };
        to.view("options", &View::new(sight.say(words::OPTIONS), Content::Menu(list)));
    }

    fn show_radio_options(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let options = sight.options;
        let gps_now = self.gps_now(sight).unwrap_or_default();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let change = Action::press(sight.say(common::CHANGE));
            let open =
                |name: Both| Row::new(sight.say(name), Action::press(sight.say(common::OPEN))).detail(Detail::More);
            let choice = |name: Both, value: Both| {
                Row::new(sight.say(name), change).detail(Detail::Choice(sight.say(value).into()))
            };
            let Some(option) = self.radio_options().nth(at) else { return };
            show(match option {
                RadioOption::Module if self.radio.module == Module::Outside && self.has_module == Some(false) => {
                    choice(words::MODULE, NO_MODULE)
                }
                RadioOption::Module => choice(words::MODULE, self.radio.module.words()),
                RadioOption::Region => open(words::REGION),
                RadioOption::Frequencies => open(FREQUENCIES),
                RadioOption::Gps => choice(words::GPS, self.radio.gps.words()),
                RadioOption::GpsNow => Row::fact(sight.say(GPS_NOW), gps_now.as_str()),
                RadioOption::CounterStep => choice(words::COUNTER_STEP, options.counter_step.words()),
                RadioOption::NameByKind => choice(NAME, if options.name_by_kind { KIND } else { GATE }),
                RadioOption::DataPin => {
                    Row::new(sight.say(words::DATA_ON_17), change).detail(Detail::Switch(options.data_pin))
                }
                RadioOption::ModulePin => choice(words::MODULE_PIN, options.module_pin.words()),
                RadioOption::GpsPins => choice(words::GPS_PINS, options.gps_pins.words()),
            });
        };
        let list = Rows { count: self.radio_options().count(), selected: self.row(), row: &row, empty: None };
        let title = if self.way.is_first() { words::RADIO } else { words::SETTINGS };
        to.view("radio", &View::new(sight.say(title), Content::Menu(list)));
    }

    fn show_frequencies(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let screen = self.screen();
        let (Screen::Frequency(of) | Screen::AllFrequencies(of)) = screen else { return };
        let now = if of == For::Begin { sight.options.first() } else { Some(sight.options.frequency) };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let pick = match screen {
                Screen::Frequency(_) => self.frequencies(of).nth(at),
                _ => self.all_frequencies().nth(at).map(Pick::Hertz),
            };
            let use_it = Action::press(sight.say(common::USE));
            let take = of.taken_by(use_it);
            let number = if let Some(Pick::Hertz(hertz)) = pick { long(hertz) } else { Text::of("") };
            show(match pick {
                Some(Pick::Hertz(hertz)) => {
                    let is_it = now.is_some_and(|now| now.get() == hertz);
                    Row::new(number.as_str(), take).detail(Detail::Chosen(is_it))
                }
                Some(Pick::Found) => Row::of(Action::press(sight.say(words::FIND))).icon(Icon::Globe),
                Some(Pick::Last) => Row::new(sight.say(LAST_ONE), use_it).detail(Detail::Chosen(now.is_none())),
                Some(Pick::All) => Row::of(Action::press(sight.say(ALL))).detail(Detail::More),
                Some(Pick::Typed) => Row::of(Action::press(sight.say(TYPE_IT))).icon(Icon::Pencil),
                None => return,
            });
        };
        let name = if let Screen::Frequency(_) = screen { "frequency" } else { "frequency.all" };
        let list = Rows { count: self.frequency_rows(), selected: self.row(), row: &row, empty: None };
        to.view(name, &View::new(sight.say(words::FREQUENCY), Content::List(list)));
    }

    fn show_region(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let region = self.sheet.region().flatten();
        let known = region.as_ref().and_then(country);
        let country = known.as_ref().map_or(sight.say(NOT_SET), Text::as_str);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let change = Action::press(sight.say(common::CHANGE));
            let Some(row) = RegionRow::ALL.get(at) else { return };
            show(match row {
                RegionRow::Country => Row::new(sight.say(COUNTRY), Action::press(sight.say(common::OPEN)))
                    .detail(Detail::Text(country.into())),
                RegionRow::AllowMore => Row::fact(sight.say(ALLOW_MORE), ""),
                RegionRow::Beyond => {
                    Row::new(sight.say(words::BEYOND), change).detail(Detail::Switch(sight.options.beyond))
                }
                RegionRow::Wider => {
                    Row::new(sight.say(words::WIDER), change).detail(Detail::Switch(sight.options.wider))
                }
            });
        };
        let list = Rows { count: RegionRow::ALL.len(), selected: self.row(), row: &row, empty: None };
        to.view("region", &View::new(sight.say(words::REGION), Content::Menu(list)));
    }

    fn show_bands(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let Sheet::Region { region, waits } = &self.sheet else {
            let loading = Content::Loading(sight.say(common::OPENING));
            return to.view("bands", &View::new(sight.say(BANDS), loading));
        };
        let Some(region) = region.as_ref().filter(|region| region.bands[0].is_some()) else {
            let message = Message {
                picture: Picture::Icon(Icon::Globe),
                heading: sight.say(words::NO_REGION),
                body: sight.say(words::PHONE_SETS_IT),
                progress: None,
            };
            return to.view("bands", &View::new(sight.say(COUNTRY), Content::Message(message)));
        };
        let country = country(region).unwrap_or_else(|| Text::of("?"));
        let bands: [_; Region::BANDS] = from_fn(|at| region.bands[at].map(|band| between(&band, sight)));
        let minutes: [Text<16>; Region::BANDS] =
            from_fn(|at| Text::from_format(format_args!("{} min", waits.get(at).copied().unwrap_or(0))));
        let mut facts = [Fact::new("", ""); 2 * Region::BANDS + 1];
        facts[0] = Fact::new(sight.say(COUNTRY), country.as_str());
        let mut count = 1;
        for (at, (name, most)) in bands.iter().enumerate().filter_map(|(at, band)| Some((at, band.as_ref()?))) {
            facts[count] = Fact::new(most.as_str(), name.as_str());
            count += 1;
            if waits[at] > 0 {
                facts[count] = Fact::new(sight.say(WAIT), minutes[at].as_str());
                count += 1;
            }
        }
        let details = Details { facts: &facts[..count], scroll: &self.scroll };
        to.view("bands", &View::new(sight.say(BANDS), Content::Details(details)));
    }

    fn show_both_lists(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let lists = self.lists();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let open = Action::press(sight.say(common::OPEN));
            let change = Action::press(sight.say(common::CHANGE));
            let count = match lists.of(if at == 0 { List::Mine } else { List::Hopping }).len() {
                0 => Text::<16>::of(sight.say(NONE)),
                count => Text::from_format(format_args!("{count}")),
            };
            let begin = match sight.options.first() {
                Some(hertz) => long(hertz.get()),
                None => Text::of(sight.say(LAST_ONE)),
            };
            show(match at {
                0 => Row::new(sight.say(MINE), open).detail(Detail::Text(count.as_str().into())),
                1 => Row::new(sight.say(FOR_HOPPING), open).detail(Detail::Text(count.as_str().into())),
                2 => Row::new(sight.say(OURS_TOO), change.commits()).detail(Detail::Switch(lists.has_ours)),
                _ => Row::new(sight.say(words::BEGIN_WITH), change).detail(Detail::Text(begin.as_str().into())),
            });
        };
        let list = Rows { count: 4, selected: self.row(), row: &row, empty: None };
        to.view("lists", &View::new(sight.say(FREQUENCIES), Content::Menu(list)));
    }

    fn show_own(&self, of: List, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let lists = self.lists();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(at) = at.checked_sub(1) else {
                let add = Action::press(sight.say(Both("Add", "Adicionar")));
                return show(Row::of(add).icon(Icon::Plus));
            };
            let Some(hertz) = lists.of(of).nth(at) else { return };
            let times = lists.of(of).filter(|other| *other == hertz).count();
            let times = Text::<8>::from_format(format_args!("{times}x"));
            let name = long(hertz);
            let row = Row::new(name.as_str(), Action::press(sight.say(common::OPEN)));
            show(if times.as_str() == "1x" { row } else { row.detail(Detail::Text(times.as_str().into())) });
        };
        let title = if of == List::Mine { MINE } else { FOR_HOPPING };
        let list = Rows { count: self.own_rows(of), selected: self.row(), row: &row, empty: None };
        to.view("lists.own", &View::new(sight.say(title), Content::List(list)));
    }
}
