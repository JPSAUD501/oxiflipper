// SPDX-License-Identifier: GPL-3.0-only

//! The two screens that only say what is known, of the battery and of the device. They are a part of their own, because most
//! who open the settings see neither.

use oxiflipper_design::{Act, Action, Content, Details, Fact, Key, Message, Picture, Scroll, Touch, Turn, View};
use oxiflipper_ports::machine::{Case, Charging, Power};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{
    At, Both, Change, Door, Returned, Route, SdCard, Shown, Sight, Step, To, Told, options::NoOptions,
};

use crate::{
    Around, Found, INTRO, Known, Screen, Settings, always,
    rows::name,
    say::{self, NOTHING, Short, short},
    show::{details, facts},
    words,
    work::{Topic, Work},
};

/// The number of this part.
pub(crate) const FACTS: u8 = 1;

oxiflipper_ui::words! {
    pub(crate) enum Says {
        DETAILS = always::DETAILS.both(),
        ABOUT = words::ABOUT.both(),
        BATTERY = words::BATTERY.both(),
        CHARGE = words::CHARGE.both(),
        NAME = words::NAME.both(),
        USES = Both("Uses", "Consumo"),
        HEALTH = Both("Health", "Saúde"),
        VOLTAGE = Both("Voltage", "Tensão"),
        SERIAL = words::SERIAL.both(),
        SEE_THE_START = Both("See the start", "Rever o início"),
        /// The same, where the device is held upright.
        SEE_INTRO = Both("Intro", "Introdução"),
        IN_USE = always::IN_USE.both(),
        CHARGING = Both("Charging", "Em carga"),
        IS_FULL = Both("Full", "Cheia"),
        HELD_AT = Both("Held at", "Parada em"),
        RESTING = Both("Resting", "Descansando"),
        CHARGER = Both("Charger", "Carregador"),
        A_LOT_MORE = Both(", a lot", ", alto"),
        NO_ANSWER = Both("No answer. Turn it off and on", "Sem resposta. Desligue e ligue"),
        STATE = Both("State", "Estado"),
        TEMPERATURE = Both("Temperature", "Temperatura"),
        ON_FOR = Both("On for", "Ligado há"),
        MAKER = words::MAKER.both(),
        KB_FREE = Both("KB free", "KB livres"),
        USE_RESET = Both("Not read: reset the settings", "Não lida: zere os ajustes"),
        BLACK = Both("Black", "Preta"),
        WHITE = Both("White", "Branca"),
        CLEAR = Both("Clear", "Incolor"),
        /// It is what makes this device other than it should be.
        DEBUG_MODE = Both("Debug mode", "Depuração"),
        DEBUG_ON = Both("On", "Ligada"),
        VERSION = Both("Version", "Versão"),
        UNOFFICIAL = Both("Unofficial and free, under GPL 3.0", "Não oficial e livre, sob GPL 3.0"),
        MADE_ON = Both("Made on", "Feita em"),
        FOR_AGENTS = Both("For agents", "Para agentes"),
        RADIO_STACK = Both("Radio stack", "Rádio BT"),
        REGION = Both("Region", "Região"),
        CASE = words::CASE.both(),
        OWN_MEMORY = Both("Own memory", "Memória"),
        FOR_APPS = Both("For apps", "Para apps"),
        MODEL = Both("Model", "Modelo"),
        USA = Both("USA", "EUA"),
        EUROPE = Both("Europe", "Europa"),
        UK = Both("UK", "Reino Unido"),
        AUSTRALIA = Both("Australia", "Austrália"),
        EURASIA = Both("Eurasia", "Eurásia"),
        JAPAN = Both("Japan", "Japão"),
        MEXICO = Both("Mexico", "México"),
        ADDRESS = Both("Address", "Endereço"),
        PHILADELPHIA = Both(
            "Suite B #551, 2803 Philadelphia Pike, Claymont, DE, USA 19703",
            "Suite B #551, 2803 Philadelphia Pike, Claymont, DE, USA 19703",
        ),
        COMPLIANCE = Both("www.flipp.dev/compliance", "www.flipp.dev/compliance"),
        OXIFLIPPER = Both("Oxiflipper", "Oxiflipper"),
        COMMIT = Both("Commit", "Commit"),
        HARDWARE = Both("Hardware", "Hardware"),
        FLIPPER_ZERO = Both("Flipper Zero FZ.1", "Flipper Zero FZ.1"),
        FLIPPER_DEVICES = Both("Flipper Devices Inc.", "Flipper Devices Inc."),
        FCC_ID = Both("FCC ID", "FCC ID"),
        FCC_NUMBER = Both("2A2V6-FZ", "2A2V6-FZ"),
        IC = Both("IC", "IC"),
        IC_NUMBER = Both("27624-FZ", "27624-FZ"),
        FCC = Both("FCC", "FCC"),
        CE = Both("CE, WEEE", "CE, WEEE"),
        UKCA = Both("UKCA", "UKCA"),
        RCM = Both("RCM", "RCM"),
        EAC = Both("EAC", "EAC"),
        MIC = Both("MIC 210-175991", "MIC 210-175991"),
        CHINA = Both("China", "China"),
        SRRC = Both("SRRC, CMIIT ID 2023DJ16420, 5.0 V, 1.0 A", "SRRC, CMIIT ID 2023DJ16420, 5.0 V, 1.0 A"),
        NOM = Both("NOM, NYCE", "NOM, NYCE"),
        TAIWAN = Both("Taiwan", "Taiwan"),
        NCC = Both("NCC CCAJ23LP34D0T3", "NCC CCAJ23LP34D0T3"),
        ON_THE_WEB = Both("On the web", "Na web"),
    }
}

/// The code of these screens.
pub(crate) struct OnlyTells;

impl Door<Settings> for OnlyTells {
    fn open(&self, area: &mut Settings, to: To<'_>, around: &mut Around<'_, '_>) -> Option<()> {
        let To::Screen(At { entry, about, .. }) = to else { return None };
        area.screen = match entry {
            "battery.details" => Screen::Battery(Scroll::default()),
            "about" => Screen::About(Some(Scroll::default())),
            _ => return None,
        };
        area.enter(about, around.settings());
        Some(())
    }

    fn ask(&self, area: &mut Settings, request: &Request<'_>, around: &mut Around<'_, '_>) -> Result<(), ProblemCode> {
        let Request::BatteryRead = request else { return Err(ProblemCode::Unsupported) };
        area.want(request, around.settings(), Screen::Battery(Scroll::default()), Work::Read(Topic::Power))
    }

    fn show(&self, area: &Settings, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &area.screen {
            Screen::Battery(scroll) => show_battery(&area.known, scroll, to, sight),
            Screen::About(None) => show_version(to, sight),
            Screen::About(Some(scroll)) => show_about(&area.known, scroll, to, sight),
            _ => {}
        }
    }

    fn touch(&self, area: &mut Settings, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Step {
        if touch == Touch::Press(Key::Back) {
            return area.back(around.settings());
        }
        match &mut area.screen {
            Screen::About(None) if is_ok || touch == Touch::Press(Key::Down) => {
                return area.show_next(Screen::About(Some(Scroll::default())));
            }
            Screen::About(Some(_)) if is_ok && around.has(INTRO) => return Step::Go(Route::to(INTRO)),
            Screen::Battery(scroll) | Screen::About(Some(scroll)) => scroll.touch(touch),
            _ => {}
        }
        Change::Stay.into()
    }

    fn stop(&self, area: &mut Settings, _: &mut Around<'_, '_>) -> Step {
        (area.doing, area.rests) = (None, true);
        Change::Stay.into()
    }

    fn work(&self, area: &Settings) -> Option<Work> {
        area.doing.or_else(|| area.watches().filter(|_| !area.rests))
    }

    fn heard(&self, area: &mut Settings, work: &Work, told: Told<Found>, _: &mut Around<'_, '_>) -> Step {
        match told {
            Told::Found(Found::Power(power)) => area.known.power = Some(power),
            Told::Found(Found::Facts(facts)) => area.known.facts = Some(facts),
            // What a program asked for, and the page goes on by itself.
            Told::Over(_) if area.doing == Some(*work) => area.doing = None,
            Told::Over(_) => area.rests = true,
            Told::Found(_) | Told::Progress { .. } => {}
        }
        Change::Stay.into()
    }

    fn sd_card(&self, area: &mut Settings, _: SdCard, _: &mut Around<'_, '_>) -> Step {
        area.rests = false;
        Change::Stay.into()
    }

    fn returned(&self, area: &mut Settings, _: Returned<'_>, _: &mut Around<'_, '_>) -> Step {
        (area.doing, area.rests) = (None, false);
        Change::Returned.into()
    }

    fn is_unsaved(&self, _: &Settings) -> bool {
        false
    }

    fn found<'a>(&self, area: &'a Settings) -> JobFound<'a> {
        area.battery_found().unwrap_or(JobFound::Unknown)
    }
}

/// Each version that brings something new has the name of a dolphin: see docs/design/brand.md. The boto is the one of the
/// Amazon.
const VERSION_NAME: &str = "Boto";

/// What the battery says, each as it is written. Without an answer all of them say nothing.
struct Written {
    charge: Short,
    state: Short,
    /// Without a cable what the device uses, and with one what the charger gives.
    flow: (Says, Short),
    health: Short,
    voltage: Short,
    temperature: Short,
    on_for: Short,
}

/// A device that uses more than this for long is soon empty, in milliamperes. As in Momentum.
const A_LOT: u16 = 100;

impl Written {
    fn new(power: Option<Power>, sight: &Sight<'_, NoOptions>) -> Self {
        let (language, settings) = (sight.language(), sight.settings);
        let nothing = Short::of(NOTHING);
        let mut written = Self {
            charge: nothing.clone(),
            state: nothing.clone(),
            flow: (USES, nothing.clone()),
            health: nothing.clone(),
            voltage: nothing.clone(),
            temperature: nothing.clone(),
            on_for: nothing,
        };
        let Some(power) = power else { return written };
        let state = match power.state {
            Charging::InUse => IN_USE,
            Charging::Charging => CHARGING,
            Charging::Full => IS_FULL,
            Charging::Held => HELD_AT,
            Charging::Resting => RESTING,
        };
        written.state = match power.state {
            Charging::Held => short!("{} {}%", state.of(language), settings.power.charge_up_to.get()),
            _ => Short::of(state.of(language)),
        };
        written.flow = match power.charger {
            Some(charger) => (CHARGER, say::charger(charger.millivolts, charger.milliamps, language)),
            None => {
                let used = power.milliamps.unsigned_abs();
                let much = if used > A_LOT { A_LOT_MORE.of(language) } else { "" };
                (USES, short!("{used}\u{a0}mA{much}"))
            }
        };
        (written.charge, written.health) = (say::percent(power.percent.into()), say::percent(power.health.into()));
        written.voltage = say::volts(power.millivolts, language);
        written.temperature = say::degrees(power.temperature, settings.advanced.units, language);
        written.on_for = say::duration(power.on_for);
        written
    }
}

fn show_battery(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let language = sight.language();
    let written = Written::new(known.power.flatten(), sight);
    let (flow, flows) = &written.flow;
    let has_no_answer = known.power == Some(None);
    let state = if has_no_answer { NO_ANSWER.of(language) } else { written.state.as_str() };
    let mut all = [
        (CHARGE, written.charge.as_str()),
        (STATE, state),
        (*flow, flows.as_str()),
        (HEALTH, written.health.as_str()),
        (VOLTAGE, written.voltage.as_str()),
        (TEMPERATURE, written.temperature.as_str()),
        (ON_FOR, written.on_for.as_str()),
    ];
    // What is wrong comes first.
    if has_no_answer {
        all.swap(0, 1);
    }
    details("battery.details", BATTERY.of(language), &facts::<_, 7>(&all, to.voice()), scroll, to);
}

/// What does not change, after all that somebody asks for who wants to help. The marks are those that the hardware was sold
/// with, as Momentum shows them. One that is only a picture there is its name here.
static MARKS: [(Says, Says); 15] = [
    (MODEL, FLIPPER_ZERO),
    (FCC_ID, FCC_NUMBER),
    (IC, IC_NUMBER),
    (MAKER, FLIPPER_DEVICES),
    (USA, FCC),
    (EUROPE, CE),
    (UK, UKCA),
    (AUSTRALIA, RCM),
    (EURASIA, EAC),
    (JAPAN, MIC),
    (CHINA, SRRC),
    (MEXICO, NOM),
    (TAIWAN, NCC),
    (ADDRESS, PHILADELPHIA),
    (ON_THE_WEB, COMPLIANCE),
];

fn show_version(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let version = short!("{} {}", sight.say(VERSION), env!("CARGO_PKG_VERSION"));
    let (picture, body) = (Picture::Act(Act::Floats), version.as_str());
    let message = Message { picture, heading: VERSION_NAME, body, progress: None };
    let more = Some(sight.say(DETAILS));
    to.view("version", &View { more, ..View::new("Oxiflipper", Content::Message(message)) });
}

fn show_about(known: &Known, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    const KNOWN: usize = 14;
    let language = sight.language();
    let settings = sight.settings;
    let mut texts = [NOTHING; 6];
    let [mut made, mut agents, mut own, mut apps] = [(); 4].map(|()| Short::of(NOTHING));
    if let Some(facts) = &known.facts {
        let case = match facts.case {
            Case::Unknown => NOTHING,
            Case::Black => BLACK.of(language),
            Case::White => WHITE.of(language),
            Case::Clear => CLEAR.of(language),
        };
        let (commit, radio, hardware) = (facts.commit.as_str(), facts.radio.as_str(), facts.hardware.as_str());
        texts = [commit, radio, hardware, facts.region.as_str(), case, facts.serial.as_str()];
        let free = |kilobytes: u32| short!("{kilobytes} {}", KB_FREE.of(language));
        made = say::date(facts.made, settings.clock.date);
        agents = short!("API {}", facts.api.as_str());
        own = facts.own_free_kilobytes.map_or(Short::of(USE_RESET.of(language)), free);
        apps = free(facts.apps_free_kilobytes);
    }
    let [commit, radio, hardware, region, case, serial] = texts;
    let first = [
        (DEBUG_MODE, DEBUG_ON.of(language)),
        (NAME, name(settings, known)),
        (VERSION, env!("CARGO_PKG_VERSION")),
        (MADE_ON, made.as_str()),
        (OXIFLIPPER, UNOFFICIAL.of(language)),
        (HARDWARE, hardware),
        (REGION, region),
        (CASE, case),
        (SERIAL, serial),
        (OWN_MEMORY, own.as_str()),
        (FOR_APPS, apps.as_str()),
        (COMMIT, commit),
        (FOR_AGENTS, agents.as_str()),
        (RADIO_STACK, radio),
    ];
    let mut facts = facts::<_, { KNOWN + MARKS.len() }>(&first, sight.voice());
    for (fact, (name, value)) in facts[KNOWN..].iter_mut().zip(&MARKS) {
        *fact = Fact::new(name.of(language), value.of(language));
    }
    // Debug mode is told only while it is on, and before all else: it is what makes this device other than it should be.
    let facts = &facts[usize::from(!settings.system.debug)..];
    // Held upright, the whole of it has no room at the foot.
    let see_the_start = if settings.turn == Turn::Portrait { SEE_INTRO } else { SEE_THE_START };
    let action = sight.has(INTRO).then(|| Action::press(see_the_start.of(language)));
    let content = Content::Details(Details { facts, scroll });
    to.view("about", &View { action, ..View::new(ABOUT.of(language), content) });
}
