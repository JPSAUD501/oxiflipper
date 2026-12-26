// SPDX-License-Identifier: GPL-3.0-only

//! The screens that are no list: what is known, what is asked, what goes on and what went wrong.

use oxiflipper_design::{
    Action, Commands, Content, Details, Dial, Dialing, Fact, Icon, Journey, Keyboard, List, Message, Name,
    Page as Text, Picture, Progress, Question, Row, Scroll, Turn, View,
};
use oxiflipper_ports::machine::{CardIs, Case, Charging, Power, Speeds, Start, Trouble};
use oxiflipper_ui::{
    Both, Language, Settings as Device, Shown, Sight, keys,
    options::NoOptions,
    settings::{Alarm, Hours},
    words::{card, common},
};

use crate::{
    Asks, Does, INTRO, Known, Lack, Screen, Settings, What,
    rows::{
        ABOUT, BATTERY, CHARGE, DELETE, DELETE_ALL, FORMAT, NAME, NEW, NEXT, PASSCODE, POINTS, Page, RECOVERY,
        RECOVERY_SHORT, RESET, RESTART, Rows, SAVE, SPEED, Seen, TIME, USE_IT, name,
    },
    say::{self, NOTHING, Short, short},
};

const NO_SUCH_TIME: Both = Both("No such time", "Hora não existe");
const FOR_GOOD: Both = Both("Delete for good?", "Apagar de vez?");
const LEAVE_IN: Both = Both("Leave the card in", "Não tire o cartão");
const READING: Both = Both("Reading the SD card", "Lendo o cartão SD");
const RESTARTING: Both = Both("Restarting", "Reiniciando");
const STILL_SAVING: Both = Both("It is still saving", "Ainda está salvando");
pub(crate) const GOT_IT: Both = Both("Got it", "Entendi");
/// What it needs from a card, in bytes each second for what is written in blocks of 512. **Assumed**, until cards were
/// measured on a device.
const FAST_ENOUGH: u32 = 80_000;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const GUIDE: Both = Both(
    "It is made of the arrows and OK. It protects this Flipper, not the SD card: who takes the card out can read it.\n\n\
     With \"USB while locked\" or \"Bluetooth while locked\", a paired program uses and opens it without the passcode.\n\n\
     Forgot it? Hold Up while it starts. That removes the passcode, for you and for anyone who knows this.",
    "Ele é feito das setas e do OK. Protege este Flipper, mas não o cartão SD: quem tirar o cartão pode ler.\n\n\
     Com \"USB no bloqueio\" ou \"Bluetooth no bloqueio\", um programa pareado usa e abre sem o código.\n\n\
     Esqueceu? Segure Cima ao ligar. Isso tira o código, para você e para quem mais souber.",
);

/// The words of a question, for the person here and for one that a program asked for.
pub(crate) struct Asked<'a> {
    pub title: Both,
    pub icon: Icon,
    pub thing: &'a str,
    pub words: &'a str,
    pub by: &'a str,
    pub no: Both,
    pub yes: Both,
}

impl Asked<'_> {
    pub fn show(&self, screen: &'static str, selected: usize, to: &mut Shown<'_>, language: Language) {
        let answers = [Action::press(self.no.of(language)), Action::press(self.yes.of(language)).commits()];
        let Self { icon, words, by, .. } = *self;
        let question = Question { icon, thing: Name(self.thing), words, by, answers: &answers, selected };
        to.view(screen, &View::new(self.title.of(language), Content::Question(question)));
    }

    pub fn format<'a>(thing: &'a str, words: &'a str, by: &'a str) -> Asked<'a> {
        let title = Both("Format for good?", "Formatar de vez?");
        Asked { title, icon: Icon::SdCard, thing, words, by, no: common::KEEP, yes: FORMAT }
    }

    pub fn reset<'a>(thing: &'a str, words: &'a str, by: &'a str) -> Asked<'a> {
        let title = Both("Reset settings?", "Zerar ajustes?");
        let yes = Both("Reset", "Zerar");
        Asked { title, icon: Icon::Warning, thing, words, by, no: common::KEEP, yes }
    }

    pub fn wipe<'a>(thing: &'a str, words: &'a str, by: &'a str) -> Asked<'a> {
        Asked { title: FOR_GOOD, icon: Icon::Trash, thing, words, by, no: common::KEEP, yes: DELETE_ALL }
    }
}

/// All of a card, as the question says it.
pub(crate) fn all_of_it(kilobytes: u64, language: Language) -> Short {
    short!("{}: {}", Both("All of it goes", "Apaga tudo").of(language), say::size(kilobytes, language).as_str())
}

/// The body of a message that says what is there and what to do.
pub(crate) struct Notice {
    name: &'static str,
    title: Both,
    heading: Both,
    body: Both,
    /// What OK does, and whether it writes.
    ok: Option<(Both, bool)>,
    back: Option<Both>,
    /// What Down opens.
    more: Option<Both>,
}

impl Notice {
    pub const fn new(name: &'static str, title: Both, heading: Both, body: Both) -> Self {
        Self { name, title, heading, body, ok: None, back: None, more: None }
    }

    pub const fn ok(self, words: Both, commits: bool) -> Self {
        Self { ok: Some((words, commits)), ..self }
    }

    pub const fn back(self, words: Both) -> Self {
        Self { back: Some(words), ..self }
    }

    pub const fn more(self, words: Both) -> Self {
        Self { more: Some(words), ..self }
    }

    pub fn show(&self, icon: Icon, progress: Option<Progress>, to: &mut Shown<'_>, language: Language) {
        self.show_with(Picture::Icon(icon), progress, to, language);
    }

    fn show_with(&self, picture: Picture<'_>, progress: Option<Progress>, to: &mut Shown<'_>, language: Language) {
        let (heading, body) = (self.heading.of(language), self.body.of(language));
        let message = Message { picture, heading, body, progress };
        let action = self.ok.map(|(words, commits)| {
            let action = Action::press(words.of(language));
            if commits { action.commits() } else { action }
        });
        let [back, more] = [self.back, self.more].map(|words| words.map(|words| words.of(language)));
        let view = View::new(self.title.of(language), Content::Message(message));
        to.view(self.name, &View { action, back, more, ..view });
    }
}

impl Lack {
    fn notice(self) -> (Icon, Notice) {
        match self {
            Self::Missing => (Icon::SdCard, Notice::new("card.missing", card::TITLE, card::MISSING, card::PUT_ONE_IN)),
            Self::Gone => {
                let notice = Notice::new("card.gone", card::TITLE, card::GONE, card::PUT_BACK);
                (Icon::Warning, Notice { back: Some(card::LEAVE), ..notice })
            }
            Self::NotRead => (
                Icon::Warning,
                Notice::new("card.bad", card::TITLE, card::NOT_READ, card::TRY_ANOTHER).ok(FORMAT, false),
            ),
            Self::Released => {
                let heading = Both("Take it out now", "Pode tirar");
                let body = Both("The device let go of it", "O aparelho soltou o cartão");
                (Icon::SdCard, Notice::new("card.out", card::TITLE, heading, body).ok(USE_IT, true))
            }
        }
    }
}

/// What went wrong, and what can be done about it. The same reasons are said in the same words, whatever the person
/// wanted to do.
fn trouble(does: Does, trouble: Trouble, turn: Turn) -> Notice {
    let nothing = Both("", "");
    match (does, trouble) {
        (Does::Format, trouble) => {
            let body = match trouble {
                Trouble::Locked => card::LOCKED,
                Trouble::NoCard | Trouble::OtherCard => card::GONE,
                _ => card::TRY_ANOTHER,
            };
            let heading = Both("Not formatted", "Não formatou");
            Notice::new("card.failed", FORMAT, heading, body).ok(common::TRY_AGAIN, false)
        }
        (Does::Reset, _) => {
            Notice::new("reset.failed", RESET, Both("Not reset", "Não zerou"), nothing).ok(common::TRY_AGAIN, false)
        }
        (Does::Wipe, trouble) => {
            // Once it began there is no way back from it, and how it went is told after the start.
            let body = if trouble == Trouble::InUse { STILL_SAVING } else { nothing };
            let heading = Both("Not deleted", "Não apagou");
            Notice::new("wipe.failed", DELETE_ALL, heading, body).ok(common::TRY_AGAIN, false)
        }
        (Does::Restart(start), _) => {
            let title = if start == Start::Again { BATTERY } else { RECOVERY };
            let heading = Both("Did not restart", "Não reiniciou");
            Notice::new("restart.failed", title, heading, keys::hold_to_restart(turn))
        }
        (Does::Card, _) | (_, Trouble::InUse) => {
            let (heading, body) = (Both("Leave it in", "Não tire ainda"), STILL_SAVING);
            Notice::new("card.in-use", card::TITLE, heading, body)
        }
        (_, Trouble::Full) => Notice::new("card.full", SPEED, card::FULL, card::DELETE_FIRST),
        (_, Trouble::Locked) => {
            Notice::new("card.locked", SPEED, card::LOCKED, card::ONLY_OPENS).ok(common::TRY_AGAIN, true)
        }
        (Does::Measure, _) => {
            let heading = Both("Not measured", "Não mediu");
            Notice::new("card.unmeasured", SPEED, heading, card::TRY_ANOTHER).ok(common::TRY_AGAIN, true)
        }
    }
}

/// A clock on the display, with what can be typed in it.
pub(crate) fn dial(hour: u8, minute: u8, settings: &Device) -> Dial<'static> {
    match settings.clock.hours {
        Hours::H24 => Dial::new(short!("{hour:02}:{minute:02}").as_str()),
        Hours::H12 => {
            let of_12 = say::hour_of_12(hour, settings.clock.midnight);
            Dial::new(short!("{of_12:02}:{minute:02}").as_str()).with_words(&say::HALVES, usize::from(hour >= 12))
        }
    }
}

/// The time that a dial says, if there is one.
pub(crate) fn read(dial: &Dial) -> Option<Alarm> {
    let (hour, minute) = dial.text().split_once(':')?;
    let (hour, minute) = (hour.parse::<u8>().ok()?, minute.parse().ok()?);
    let hour = match (dial.word(), hour) {
        ("", hour) => hour,
        ("AM", 0 | 12) => 0,
        ("AM", 1..12) => hour,
        ("PM", 12) => 12,
        ("PM", 1..12) => hour + 12,
        _ => return None,
    };
    Alarm::at(hour, minute)
}

fn details(name: &'static str, title: &str, facts: &[Fact<'_>], scroll: &Scroll, to: &mut Shown<'_>) {
    to.view(name, &View::new(title, Content::Details(Details { facts, scroll })));
}

/// What the battery says, each as it is written. Without an answer all of them say nothing.
struct Written {
    charge: Short,
    state: Short,
    /// Without a cable what the device uses, and with one what the charger gives.
    flow: (Both, Short),
    health: Short,
    voltage: Short,
    temperature: Short,
    on_for: Short,
}

const USES: Both = Both("Uses", "Consumo");
/// A device that uses more than this for long is soon empty, in milliamperes. As in Momentum.
const A_LOT: u16 = 100;

impl Written {
    fn new(power: Option<Power>, sight: &Sight<'_, NoOptions>) -> Self {
        let (language, settings) = (sight.language(), sight.settings);
        let Some(power) = power else {
            let nothing = || Short::of(NOTHING);
            return Self {
                charge: nothing(),
                state: nothing(),
                flow: (USES, nothing()),
                health: nothing(),
                voltage: nothing(),
                temperature: nothing(),
                on_for: nothing(),
            };
        };
        let state = match power.state {
            Charging::InUse => Both("In use", "Em uso"),
            Charging::Charging => Both("Charging", "Em carga"),
            Charging::Full => Both("Full", "Cheia"),
            Charging::Held => Both("Held at", "Parada em"),
            Charging::Resting => Both("Resting", "Descansando"),
        };
        let state = match power.state {
            Charging::Held => short!("{} {}%", state.of(language), settings.power.charge_up_to.get()),
            _ => Short::of(state.of(language)),
        };
        let flow = match power.charger {
            Some(charger) => {
                (Both("Charger", "Carregador"), say::charger(charger.millivolts, charger.milliamps, language))
            }
            None => {
                let used = power.milliamps.unsigned_abs();
                let much = if used > A_LOT { Both(", a lot", ", alto").of(language) } else { "" };
                (USES, short!("{used}\u{a0}mA{much}"))
            }
        };
        Self {
            charge: short!("{}%", power.percent),
            state,
            flow,
            health: short!("{}%", power.health),
            voltage: say::volts(power.millivolts, language),
            temperature: say::degrees(power.temperature, settings.advanced.units, language),
            on_for: say::duration(power.on_for),
        }
    }
}

const HEALTH: Both = Both("Health", "Saúde");
const VOLTAGE: Both = Both("Voltage", "Tensão");

fn show_battery(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let say = |words| sight.say(words);
    let written = Written::new(known.power.flatten(), sight);
    let (flow, flows) = &written.flow;
    let has_no_answer = known.power == Some(None);
    let no_answer = say(Both("No answer. Turn it off and on", "Sem resposta. Desligue e ligue"));
    let state = Fact::new(say(Both("State", "Estado")), if has_no_answer { no_answer } else { written.state.as_str() });
    let charge = Fact::new(say(CHARGE), written.charge.as_str());
    // What is wrong comes first.
    let [first, second] = if has_no_answer { [state, charge] } else { [charge, state] };
    let facts = [
        first,
        second,
        Fact::new(say(*flow), flows.as_str()),
        Fact::new(say(HEALTH), written.health.as_str()),
        Fact::new(say(VOLTAGE), written.voltage.as_str()),
        Fact::new(say(Both("Temperature", "Temperatura")), written.temperature.as_str()),
        Fact::new(say(Both("On for", "Ligado há")), written.on_for.as_str()),
    ];
    details("battery.details", say(BATTERY), &facts, scroll, to);
}

fn show_card(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let say = |words| sight.say(words);
    let Some(CardIs::InUse(card)) = &known.card else {
        return to.view("card.details", &View::new(say(card::TITLE), Content::Loading(say(READING))));
    };
    let (free, all) = (say::size(card.free_kilobytes, sight.language()), say::size(card.kilobytes, sight.language()));
    let revision = short!("{}.{}", card.revision.0, card.revision.1);
    let serial = short!("{:08X}", card.serial);
    let made = short!("{:02}/{}", card.month, card.year);
    let facts = [
        Fact::new(say(NAME), card.name.as_str()),
        Fact::new(say(Both("Free", "Livre")), free.as_str()),
        Fact::new(say(Both("Size", "Tamanho")), all.as_str()),
        Fact::new(say(Both("Format", "Formato")), card.format),
        Fact::new(say(Both("Maker", "Fabricante")), card.maker.as_str()),
        Fact::new(say(Both("Product", "Produto")), card.product.as_str()),
        Fact::new(say(Both("Revision", "Revisão")), revision.as_str()),
        Fact::new(say(SERIAL), serial.as_str()),
        Fact::new(say(Both("Made in", "Feito em")), made.as_str()),
    ];
    details("card.details", say(card::TITLE), &facts, scroll, to);
}

const SERIAL: Both = Both("Serial", "Série");

fn show_about(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let say = |words| sight.say(words);
    let settings = sight.settings;
    let facts = known.facts.as_ref();
    let text = |of: fn(&oxiflipper_ports::machine::Facts) -> &str| facts.map_or(NOTHING, of);
    let made = facts.map_or(Short::of(NOTHING), |facts| say::date(facts.made, settings.clock.date));
    let agents = facts.map_or(Short::of(NOTHING), |facts| short!("API {}", facts.api.as_str()));
    let free = |kilobytes: u32| short!("{kilobytes} {}", say(Both("KB free", "KB livres")));
    let own = facts.map_or(Short::of(NOTHING), |facts| match facts.own_free_kilobytes {
        Some(kilobytes) => free(kilobytes),
        None => Short::of(say(Both("Not read: reset the settings", "Não lida: zere os ajustes"))),
    });
    let apps = facts.map_or(Short::of(NOTHING), |facts| free(facts.apps_free_kilobytes));
    let case = facts.map_or(NOTHING, |facts| match facts.case {
        Case::Unknown => NOTHING,
        Case::Black => say(Both("Black", "Preta")),
        Case::White => say(Both("White", "Branca")),
        Case::Clear => say(Both("Clear", "Incolor")),
    });
    // First what somebody asks for who wants to help, and last the marks that the hardware was sold with, as Momentum
    // shows them. One that is only a picture there is its name here, and one with an empty number there has none here
    // either.
    let facts = [
        Fact::new(say(Both("Debug mode", "Depuração")), say(Both("On", "Ligada"))),
        Fact::new(say(NAME), name(settings, known)),
        Fact::new(say(Both("Version", "Versão")), VERSION),
        Fact::new(say(Both("Made on", "Feita em")), made.as_str()),
        Fact::new("Oxiflipper", say(Both("Unofficial and free, under GPL 3.0", "Não oficial e livre, sob GPL 3.0"))),
        Fact::new("Hardware", text(|facts| facts.hardware.as_str())),
        Fact::new(say(Both("Region", "Região")), text(|facts| facts.region.as_str())),
        Fact::new(say(Both("Case", "Caixa")), case),
        Fact::new(say(SERIAL), text(|facts| facts.serial.as_str())),
        Fact::new(say(Both("Own memory", "Memória")), own.as_str()),
        Fact::new(say(Both("For apps", "Para apps")), apps.as_str()),
        Fact::new("Commit", text(|facts| facts.commit.as_str())),
        Fact::new(say(Both("For agents", "Para agentes")), agents.as_str()),
        Fact::new(say(Both("Radio stack", "Rádio BT")), text(|facts| facts.radio.as_str())),
        Fact::new(say(Both("Model", "Modelo")), "Flipper Zero FZ.1"),
        Fact::new("FCC ID", "2A2V6-FZ"),
        Fact::new("IC", "27624-FZ"),
        Fact::new(say(Both("Maker", "Fabricante")), "Flipper Devices Inc."),
        Fact::new(say(Both("USA", "EUA")), "FCC"),
        Fact::new(say(Both("Europe", "Europa")), "CE, WEEE"),
        Fact::new(say(Both("UK", "Reino Unido")), "UKCA"),
        Fact::new(say(Both("Australia", "Austrália")), "RCM"),
        Fact::new(say(Both("Eurasia", "Eurásia")), "EAC"),
        Fact::new(say(Both("Japan", "Japão")), "MIC"),
        Fact::new("China", "SRRC, 5.0 V, 1.0 A"),
        Fact::new(say(Both("Mexico", "México")), "NOM, NYCE"),
        Fact::new("Taiwan", "NCC"),
        Fact::new(say(Both("Address", "Endereço")), "Suite B #551, 2803 Philadelphia Pike, Claymont, DE, USA 19703"),
        Fact::new(say(Both("On the web", "Na web")), "www.flipp.dev/compliance"),
    ];
    // Debug mode is told only while it is on, and before all else: it is what makes this device other than it should be.
    let facts = &facts[usize::from(!settings.system.debug)..];
    // Held upright, the whole of it has no room at the foot.
    let see_the_start = match settings.turn {
        Turn::Portrait => Both("Intro", "Introdução"),
        _ => Both("See the start", "Rever o início"),
    };
    let action = sight.has(INTRO).then(|| Action::press(say(see_the_start)));
    let content = Content::Details(Details { facts, scroll });
    to.view("about", &View { action, ..View::new(say(ABOUT), content) });
}

fn show_speeds(speeds: &Speeds, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let say = |words| sight.say(words);
    let (read, written) = (say(Both("Read", "Lido")), say(Both("Written", "Escrito")));
    // From what matters most to what hardly does.
    let order = [4, 5, 3, 2, 1, 0];
    let texts = order.map(|at| {
        let (block, speed) = (Speeds::BLOCKS[at], speeds.0[at]);
        let block = if block < 1024 { short!("{block}\u{a0}B") } else { short!("{}\u{a0}KB", block / 1024) };
        [
            (short!("{read} {}", block.as_str()), say::speed(speed.read)),
            (short!("{written} {}", block.as_str()), say::speed(speed.written)),
        ]
    });
    let is_good = speeds.0[order[0]].written >= FAST_ENOUGH;
    let short = if is_good { Both("Good", "Bom") } else { Both("Slow. Try another", "Lento. Troque") };
    let mut facts = [Fact::new(say(Both("In short", "Resumo")), say(short)); 13];
    for (fact, (name, value)) in facts[1..].iter_mut().zip(texts.iter().flatten()) {
        *fact = Fact::new(name.as_str(), value.as_str());
    }
    let content = Content::Details(Details { facts: &facts, scroll });
    let action = Some(Action::press(say(Both("Repeat", "Repetir"))).commits());
    to.view("card.speeds", &View { action, ..View::new(say(SPEED), content) });
}

fn show_keyboard(keyboard: &Keyboard, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let words = Commands {
        save: sight.say(SAVE),
        space: sight.say(Both("Space", "Espaço")),
        erase: sight.say(DELETE),
        all: sight.say(Both("All", "Tudo")),
        taken: sight.say(Both("Name in use", "Nome em uso")),
    };
    to.view("name.type", &View::new(sight.say(NAME), Content::Keyboard { keyboard, words }));
}

impl Settings {
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words| sight.say(words), sight.language());
        if let Some((icon, notice)) = self.lack().map(Lack::notice) {
            return notice.show(icon, None, to, language);
        }
        match &self.screen {
            Screen::List(page, item) => {
                let has = |screen: &str| sight.has(screen);
                let seen = Seen { settings: sight.settings, known: &self.known, alarms: &self.alarms, has: &has };
                let (selected, _) = seen.find(*page, *item);
                let rows = |note, is_selected: bool| Rows {
                    sight,
                    known: &self.known,
                    alarms: &self.alarms,
                    page: *page,
                    alarm: self.alarm,
                    note,
                    is_short: !is_selected && sight.settings.turn == Turn::Portrait,
                };
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if let Some(item) = seen.rows(*page).nth(at) {
                        let is_selected = at == selected;
                        rows(self.note.filter(|_| is_selected), is_selected).show(item, show);
                    }
                };
                let empty = Message {
                    picture: Picture::Icon(Icon::Clock),
                    heading: say(Both("None yet", "Nenhum ainda")),
                    body: say(Both("It rings even in silence", "Toca até no silencioso")),
                    progress: None,
                };
                let empty = (*page == Page::Alarms).then_some(empty);
                let action = empty.is_some().then_some(Action::press(say(NEW)));
                let list = List { count: seen.rows(*page).count(), selected, row: &row, empty };
                to.view(page.name(), &View { action, ..View::new(say(page.title()), Content::List(list)) });
            }
            Screen::Time { dial, began, what } => {
                let (name, title, ok) = match what {
                    What::Clock => ("clock.time", TIME, Action::press(say(Both("Set", "Acertar"))).commits()),
                    What::Alarm(_) => ("alarm.time", Both("Rings at", "Toca às"), Action::press(say(SAVE)).commits()),
                };
                let time = read(dial);
                let note = if time.is_some() { "" } else { say(NO_SUCH_TIME) };
                // Looking at the clock never sets it back.
                let done = Action::press(say(common::DONE));
                let action = time.map(|time| if Some(time) == *began { done } else { ok });
                let content = Content::Dial(Dialing { dial, unit: "", note });
                to.view(name, &View { action, ..View::new(say(title), content) });
            }
            Screen::Points(dial) => {
                let content = Content::Dial(Dialing { dial, unit: "", note: "" });
                let action = Some(Action::press(say(SAVE)));
                to.view("dolphin.points", &View { action, ..View::new(say(POINTS), content) });
            }
            Screen::Typing(keyboard) => show_keyboard(keyboard, to, sight),
            Screen::Battery(scroll) => show_battery(&self.known, scroll, to, sight),
            Screen::Card(scroll) => show_card(&self.known, scroll, to, sight),
            Screen::About(scroll) => show_about(&self.known, scroll, to, sight),
            Screen::Out => {
                let (icon, notice) = Lack::Released.notice();
                notice.show(icon, None, to, language);
            }
            Screen::Speed(None) => {
                let heading = Both("Not measured yet", "Ainda não medido");
                let body = Both("It writes one file and deletes it", "Escreve um arquivo e apaga");
                let notice = Notice::new("card.speed", SPEED, heading, body);
                notice.ok(Both("Measure", "Medir"), true).show(Icon::SdCard, None, to, language);
            }
            Screen::Speed(Some(percent)) => {
                let notice = Notice::new("card.measuring", SPEED, Both("Measuring", "Medindo"), LEAVE_IN);
                let notice = Notice { back: Some(common::STOP), ..notice };
                notice.show(Icon::SdCard, Some(Progress::Known(*percent)), to, language);
            }
            Screen::Speeds(speeds, scroll) => show_speeds(speeds, scroll, to, sight),
            Screen::Asks(asks, selected) => self.show_question(asks, *selected, to, sight),
            Screen::Goes(does, percent) => match does {
                Does::Format => {
                    let heading = Both("Formatting", "Formatando");
                    let notice = Notice::new("card.formatting", FORMAT, heading, LEAVE_IN);
                    notice.show(Icon::SdCard, Some(Progress::Known(*percent)), to, language);
                }
                Does::Wipe => {
                    let journey = Journey {
                        heading: say(Both("Deleting all", "Apagando tudo")),
                        body: say(Both("Do not turn it off", "Não desligue")),
                        percent: *percent,
                    };
                    to.view("wiping", &View::new("", Content::Journey(journey)));
                }
                Does::Reset | Does::Restart(_) | Does::Card | Does::Measure => {
                    to.view("restarting", &View::new("", Content::Loading(say(RESTARTING))));
                }
            },
            Screen::Ready { puts_back } => {
                let body = if *puts_back {
                    Both("Empty. Our files are missing", "Vazio. Faltam nossos arquivos")
                } else {
                    Both("The card is empty", "O cartão está vazio")
                };
                let notice = Notice::new("card.ready", FORMAT, Both("Ready", "Pronto"), body);
                let notice = if *puts_back { notice.ok(Both("Install", "Instalar"), true) } else { notice };
                notice.show(Icon::Check, None, to, language);
            }
            Screen::Trouble(does, why) => {
                let turn = sight.settings.turn;
                let notice = trouble(*does, *why, turn);
                match does {
                    // The keys that do what did not work.
                    Does::Restart(_) => {
                        notice.show_with(Picture::Large(&keys::held_to_restart(turn)), None, to, language);
                    }
                    _ => notice.show(Icon::Warning, None, to, language),
                }
            }
            Screen::Recovery(scroll) => {
                let action = Some(Action::hold(say(RESTART)));
                let page = Content::Page(Text::new(say(keys::in_the_recovery(sight.settings.turn)), scroll));
                let title = if sight.settings.turn == Turn::Portrait { RECOVERY_SHORT } else { RECOVERY };
                to.view("recovery", &View { action, ..View::new(say(title), page) });
            }
            Screen::Guide => {
                let heading = Both("Arrows and\u{a0}OK", "Setas e\u{a0}OK");
                let body = Both("Forgot it? Hold Up while it starts", "Esqueceu? Segure Cima ao ligar");
                let notice = Notice::new("lock.passcode.about", PASSCODE, heading, body).ok(NEXT, false);
                notice.more(Both("More", "Saber mais")).show(Icon::Lock, None, to, language);
            }
            Screen::Rules(scroll) => {
                let action = Some(Action::press(say(NEXT)));
                let page = Content::Page(Text::new(say(GUIDE), scroll));
                to.view("lock.passcode.more", &View { action, ..View::new(say(PASSCODE), page) });
            }
            Screen::Code(asking) => asking.show(to, sight),
            Screen::Saved => {
                let heading = Both("Passcode saved", "Código salvo");
                let body = Both("Remember it, or write it down", "Decore ou anote");
                let notice = Notice::new("lock.passcode.done", PASSCODE, heading, body);
                notice.ok(GOT_IT, false).show(Icon::Check, None, to, language);
            }
            Screen::Removed => {
                let heading = Both("Passcode removed", "Código tirado");
                let notice = Notice::new("lock.passcode.removed", PASSCODE, heading, Both("", ""));
                notice.show(Icon::Check, None, to, language);
            }
        }
    }

    fn show_question(&self, asks: &Asks, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (settings, language) = (sight.settings, sight.language());
        let say = |words| sight.say(words);
        let flipper = name(settings, &self.known);
        match asks {
            Asks::DeleteAlarm => {
                let alarm = self.alarms.get(self.alarm).unwrap_or(Alarm::FIRST);
                let time = say::time(alarm.hour(), alarm.minute(), &settings.clock);
                let thing = short!("{}, {}", time.as_str(), say(say::repeats(alarm.days).1));
                let question = Asked {
                    title: FOR_GOOD,
                    icon: Icon::Trash,
                    thing: thing.as_str(),
                    words: "",
                    by: "",
                    no: common::KEEP,
                    yes: DELETE,
                };
                question.show("alarm.delete", selected, to, language);
            }
            Asks::Format => match &self.known.card {
                Some(CardIs::InUse(card)) => {
                    let words = all_of_it(card.kilobytes - card.free_kilobytes.min(card.kilobytes), language);
                    Asked::format(card.name.as_str(), words.as_str(), "").show("card.format", selected, to, language);
                }
                Some(CardIs::NotRead) => {
                    Asked::format(say(card::TITLE), "", "").show("card.format", selected, to, language);
                }
                _ => to.view("card.format", &View::new(say(FORMAT), Content::Loading(say(READING)))),
            },
            Asks::Reset => {
                let words = say(Both(
                    "Passcode and pairings too. The card stays",
                    "Código e pareamentos também. O cartão fica",
                ));
                Asked::reset(flipper, words, "").show("reset", selected, to, language);
            }
            Asks::Wipe => {
                let words = if self.known.card == Some(CardIs::None) {
                    Both("Settings, passcode, pairings. No SD card", "Ajustes, código, pareamentos. Sem cartão SD")
                } else {
                    Both("Settings, passcode, pairings and the SD card", "Ajustes, código, pareamentos e o cartão SD")
                };
                Asked::wipe(flipper, say(words), "").show("wipe", selected, to, language);
            }
            Asks::Usb | Asks::Bluetooth => {
                let question = Asked {
                    title: Both("Use while locked?", "Usar bloqueado?"),
                    icon: if matches!(asks, Asks::Usb) { Icon::Usb } else { Icon::Bluetooth },
                    thing: if matches!(asks, Asks::Usb) { "USB" } else { "Bluetooth" },
                    words: say(Both(
                        "A paired program opens it with no passcode",
                        "Um programa pareado usa e abre sem código",
                    )),
                    by: "",
                    no: common::NO,
                    yes: common::ALLOW,
                };
                question.show("lock.link", selected, to, language);
            }
            Asks::EraseAfterTen => {
                let question = Asked {
                    title: Both("Delete at 10 wrong?", "Apagar em 10 erros?"),
                    icon: Icon::Warning,
                    thing: say(Both("Card, settings and passcode", "Cartão, ajustes e código")),
                    words: "",
                    by: "",
                    no: common::NO,
                    yes: Both("Turn on", "Ligar"),
                };
                question.show("lock.erase", selected, to, language);
            }
        }
    }
}
