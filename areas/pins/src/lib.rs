// SPDX-License-Identifier: GPL-3.0-only

//! The header at the top of the device: its pins one by one, 5 V, the adapter from serial to USB, what is wired to it,
//! and its modules.
//!
//! Nothing is driven, powered or sent because a screen opened, but for the adapter, whose row says "Use". 5 V is a switch
//! of the device that goes on when the person leaves, because a board is often left working on it.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Signal, Touch, step};
use oxiflipper_protocol::oxi::{Effect, JobFound, PinsPower, PinsPowerRail, ProblemCode, Request};
use oxiflipper_ui::{
    Area, Around, Arrival, At, Beside, Card, Change, Ending, Entry, Nature, NewNames, Returned, Route, Says, Shown,
    Sight, Spot, Stays, Step, To, Told, Work as _,
};

mod agent;
mod baud;
mod chips;
mod control;
mod door;
mod header;
mod home;
mod job;
mod list;
mod log;
mod modules;
mod monitor;
mod naming;
mod options;
mod over;
mod serial;
mod sfp;
mod tool;
mod tv;
mod words;
mod work;

use agent::Asked;
use chips::Chips;
use control::Control;
use door::Door;
pub use door::{Card as DoorCard, Code, Way};
use home::Home;
pub use job::{Parts, keep_five_volts, perform};
use list::Header;
use modules::Modules;
use monitor::Monitor;
use naming::{Naming, Next};
pub use options::*;
use over::{InUse, LostPower, Over, show_no_power, show_not_opened};
use serial::Serial;
use sfp::Sfp;
pub use sfp::{Live, Module};
use tool::{Place, Tool, Went, is_back, is_move};
pub use tv::{ForTv, TvColors};
pub use work::{
    Bridge, Broken, ChipPart, Computer, Connected, Does, Drive, Expansion, Fault, Few, Found, Holder, Input, Keep,
    Lengths, Look, Many, ModuleEnd, NoModule, Outgoing, Passed, Pin, PinSet, Pull, Raised, Reading, Register,
    SerialLine, Supply, Taken, Talk, Unread, Until, Use, Wave, Work,
};

#[derive(Stays)]
pub struct Pins {
    tool: Current,
    /// It hears of everything while it is there.
    over: Option<Over>,
    /// It was opened by the name of the tool, so there is no list to go back to.
    is_direct: bool,
    /// The person said that what has the pins makes room for this tool.
    takes_over: bool,
    /// Who has what the work wants. It is about to end because of that.
    taken: Option<Taken>,
    /// When the work is over that a program asked for. What the person does with it goes on until they stop it.
    until: Until,
    asked: Option<Asked>,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the text of the monitor in")]
#[derive(Stays)]
enum Current {
    Home(Home),
    Control(Control),
    Header(Header),
    Serial(Serial),
    Monitor(Monitor),
    Chips(Chips),
    Sfp(Sfp),
    Door(Door),
    Modules(Modules),
}

/// Does the same with whichever tool is there.
macro_rules! each {
    ($current:expr, $tool:ident => $does:expr) => {
        match $current {
            Current::Home($tool) => $does,
            Current::Control($tool) => $does,
            Current::Header($tool) => $does,
            Current::Serial($tool) => $does,
            Current::Monitor($tool) => $does,
            Current::Chips($tool) => $does,
            Current::Sfp($tool) => $does,
            Current::Door($tool) => $does,
            Current::Modules($tool) => $does,
        }
    };
}

impl Current {
    fn tool(&self) -> &dyn Tool {
        each!(self, tool => tool)
    }

    fn tool_mut(&mut self) -> &mut dyn Tool {
        each!(self, tool => tool)
    }

    /// This tool instead. Each is made where it stays, because the largest take too much of the stack.
    fn opens(&mut self, place: Place, options: &Options) {
        match place {
            Place::Serial => *self = Self::Serial(Serial::started(options)),
            Place::Control => *self = Self::Control(Control::last(options)),
            Place::Chips => *self = Self::Chips(Chips::new()),
            Place::Header => *self = Self::Header(Header::first()),
            Place::Monitor => *self = Self::Monitor(Monitor::new(options)),
            Place::Door => *self = Self::Door(Door::new()),
            Place::Sfp => *self = Self::Sfp(Sfp::new()),
            Place::Modules => *self = Self::Modules(Modules::new()),
            Place::Pin(pin) => *self = Self::Control(Control::of(pin)),
        }
    }

    /// Goes to the list that leads here, on the row of this. It says whether there is one.
    fn goes_back(&mut self) -> bool {
        let row = match self {
            Self::Home(_) => return false,
            Self::Control(control) if control.from_header => {
                *self = Self::Header(control.number().map_or_else(Header::first, Header::at));
                return true;
            }
            Self::Control(_) => Place::Control,
            Self::Header(_) => Place::Header,
            Self::Serial(_) => Place::Serial,
            Self::Monitor(_) => Place::Monitor,
            Self::Chips(_) => Place::Chips,
            Self::Sfp(_) => Place::Sfp,
            Self::Door(_) => Place::Door,
            Self::Modules(_) => Place::Modules,
        };
        *self = Self::Home(Home::at(row));
        true
    }
}

impl Default for Pins {
    fn default() -> Self {
        Self::new(Current::Home(Home::new(0)))
    }
}

impl Pins {
    const fn new(tool: Current) -> Self {
        Self { tool, over: None, is_direct: false, takes_over: false, taken: None, until: Until::Stopped, asked: None }
    }

    fn went(&mut self, went: Went, around: &Around<'_, '_, Options>) -> Step {
        match went {
            Went::Here(change) => change.into(),
            Went::Back => {
                let is_from_header = matches!(&self.tool, Current::Control(control) if control.from_header);
                if self.is_direct && !is_from_header || !self.tool.goes_back() {
                    return Step::Leave;
                }
                self.takes_over = false;
                Change::Returned.into()
            }
            Went::Open(place) => {
                self.tool.opens(place, around.options);
                self.takes_over = false;
                Change::Opened.into()
            }
            Went::NoPower(fault) => {
                let is_switch = matches!(self.tool, Current::Home(_));
                self.cover(Over::NoPower { fault, is_switch })
            }
            Went::Go(screen) => Step::Go(Route::to(screen)),
            Went::Card(trouble) => Step::Card(trouble),
            Went::Save(keep, word) => {
                self.cover(Over::Naming(Naming::new(keep, word, NewNames::of(around.settings()))))
            }
        }
    }

    fn cover(&mut self, over: Over) -> Step {
        self.over = Some(over);
        Change::Opened.into()
    }

    /// Back to the tool under what came over it.
    fn uncover(&mut self) -> Step {
        self.over = None;
        Change::Returned.into()
    }

    fn next(&mut self, next: Next) -> Step {
        match next {
            Next::Here(change) => change.into(),
            Next::Close => self.uncover(),
            Next::Card(trouble) => Step::Card(trouble),
        }
    }

    /// The person wants what could not begin after all, with a key that says so.
    fn again(&mut self) -> Step {
        self.over = None;
        self.tool.tool_mut().again();
        Change::Opened.into()
    }

    fn touch_over(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.over {
            Some(Over::Naming(naming)) => {
                let next = naming.touch(touch, is_ok, around);
                self.next(next)
            }
            Some(Over::NoPower { is_switch: true, .. }) if is_ok => {
                around.turns(Beside::FiveVolts, true);
                self.over = None;
                Change::Opened.into()
            }
            Some(Over::NoPower { .. }) if is_ok => self.again(),
            Some(Over::NoPower { .. } | Over::NotOpened(_)) if is_back(touch) => self.uncover(),
            Some(Over::InUse(question)) if is_ok || is_back(touch) => {
                if question.is_yes && is_ok {
                    self.takes_over = true;
                    self.again()
                } else {
                    self.uncover()
                }
            }
            Some(Over::InUse(question)) if is_move(touch) => {
                question.is_yes = step(usize::from(question.is_yes), 2, touch) == 1;
                Change::Moved.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn does(&self) -> Option<Does> {
        match &self.over {
            Some(Over::Naming(naming)) => naming.does(),
            Some(_) => None,
            None => self.tool.tool().does(),
        }
    }

    /// What the switch of 5 V says, whichever tool is there. It says so once the person is done with what they type.
    fn hear_switch(&mut self, told: Told<Found>) -> Step {
        let Told::Found(Found::Supply(Supply::Failed(fault))) = told else { return Change::Stay.into() };
        let is_asking = matches!(&self.tool, Current::Home(home) if home.is_asking());
        if is_asking || matches!(self.over, Some(Over::NoPower { .. })) {
            // It says so already, or is about to.
            return Change::Progress.into();
        }
        if self.over.is_some() {
            return Change::Stay.into();
        }
        self.cover(Over::NoPower { fault, is_switch: true })
    }

    fn hear(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if let Some(over) = &mut self.over {
            let Over::Naming(naming) = over else { return Change::Stay.into() };
            let next = naming.heard(told);
            return self.next(next);
        }
        match told {
            Told::Found(Found::Taken(taken)) => {
                self.taken = Some(taken);
                Change::Stay.into()
            }
            // Nobody can be asked to make room for what the 3.3 V are needed for.
            Told::Over(Ending::Failed(ProblemCode::Busy)) if !matches!(work.does, Does::LowRail { .. }) => {
                let taken = self.taken.take().unwrap_or_default();
                // It never began, and the screen under the question says so.
                self.tool.tool_mut().stop();
                let sends = work.effect() == Effect::Sends;
                self.cover(Over::InUse(InUse { taken, sends, is_yes: false }))
            }
            told => {
                let went = self.tool.tool_mut().heard(&work.does, told, around);
                self.went(went, around)
            }
        }
    }
}

impl Area for Pins {
    const CARD: Card = Card {
        name: "pins",
        title: words::PINS,
        icon: Icon::Pins,
        is_in_menu: true,
        entries: &[
            Entry { name: "serial", words: words::SERIAL },
            Entry { name: "pin", words: words::CONTROL },
            Entry { name: "chips", words: words::CHIPS },
            Entry { name: "header", words: words::ALL_PINS },
            Entry { name: "monitor", words: words::MONITOR },
            Entry { name: "door", words: words::DOOR },
            Entry { name: "sfp", words: words::SFP },
            Entry { name: "modules", words: words::MODULES },
        ],
        files: &[],
        operations: agent::OPERATIONS,
        guests: &[&over::LOST_POWER],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let options = &*around.options;
        let To::Screen(At { entry, about: "", row }) = to else { return None };
        match entry {
            "" => self.tool = Current::Home(Home::new(row.unwrap_or(0))),
            // Only a key that says so makes it begin.
            "serial" => self.tool = Current::Serial(Serial::new(options)),
            "pin" => self.tool.opens(Place::Control, options),
            "chips" => self.tool.opens(Place::Chips, options),
            "header" => self.tool = Current::Header(row.map_or_else(Header::first, Header::new)),
            "monitor" => self.tool.opens(Place::Monitor, options),
            "door" => self.tool.opens(Place::Door, options),
            "sfp" => self.tool.opens(Place::Sfp, options),
            "modules" => self.tool.opens(Place::Modules, options),
            _ => return None,
        }
        self.is_direct = !entry.is_empty();
        Some(())
    }

    fn nature(&self) -> Nature {
        match &self.over {
            Some(Over::Naming(naming)) => naming.nature(),
            Some(Over::NoPower { .. } | Over::NotOpened(_)) => {
                Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL }
            }
            Some(Over::InUse(_)) => Nature::STILL,
            None => self.tool.tool().nature(),
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &self.over {
            Some(Over::Naming(naming)) => naming.show(to, sight),
            Some(Over::NoPower { fault, .. }) => show_no_power(*fault, to, sight),
            Some(Over::NotOpened(why)) => show_not_opened(*why, to, sight),
            Some(Over::InUse(question)) => question.show(to, sight),
            None => self.tool.tool().show(to, sight),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let before = (self.until != Until::Stopped).then(|| self.does());
        let step = if self.over.is_some() {
            self.touch_over(touch, is_ok, around)
        } else {
            let went = self.tool.tool_mut().touch(touch, is_ok, around);
            self.went(went, around)
        };
        if before.is_some_and(|before| before != self.does()) {
            self.until = Until::Stopped;
        }
        step
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        if let Some(Over::Naming(naming)) = &self.over {
            let next = naming.end();
            return self.next(next);
        }
        self.tool.tool_mut().end().into()
    }

    fn stop(&mut self, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.over {
            Some(Over::Naming(naming)) => {
                let next = naming.stop();
                self.next(next)
            }
            Some(_) => self.uncover(),
            None => {
                let went = self.tool.tool_mut().stop();
                self.went(went, around)
            }
        }
    }

    fn work(&self) -> Option<Work> {
        self.does().map(|does| Work { does, takes_over: self.takes_over, until: self.until })
    }

    fn lasted(_: &Work, told: Told<&Found>, _: &mut Options, _: u32) -> Option<Arrival> {
        let Told::Found(Found::Supply(Supply::Failed(fault))) = told else { return None };
        Some(LostPower::because(*fault))
    }

    fn lasting(beside: Beside, _: &Options) -> Option<Work> {
        let does = (beside == Beside::FiveVolts).then_some(Does::FiveVolts)?;
        Some(Work { does, takes_over: false, until: Until::Stopped })
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        if let Returned::NotOpened(why) = with {
            return self.cover(Over::NotOpened(why));
        }
        Change::Returned.into()
    }

    fn begins(&mut self, work: &Work) {
        if self.over.is_none() {
            self.tool.tool_mut().begins(&work.does);
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if work.does == Does::FiveVolts {
            return self.hear_switch(told);
        }
        let is_over = matches!(told, Told::Over(_));
        let step = self.hear(work, told, around);
        if let Some(asked) = &mut self.asked {
            let is_debug = around.settings().system.debug;
            asked.see(&mut self.tool, around.options, is_debug);
        }
        if is_over {
            self.until = Until::Stopped;
        }
        step
    }

    fn fold(&self) -> Option<Spot> {
        if self.over.is_some() {
            return None;
        }
        match &self.tool {
            Current::Home(home) => Some(Spot::new("pins").on_row(home.selected)),
            Current::Header(header) if self.is_direct => header.row().map(|row| Spot::new("pins.header").on_row(row)),
            // A code that somebody showed does not come again.
            Current::Door(_) | Current::Header(_) => None,
            Current::Monitor(monitor) if monitor.has_heard() => None,
            // The program has its answer, and what is wired is still there for the next look.
            tool => self.asked.as_ref().map(|_| {
                Spot::new(match tool {
                    Current::Serial(_) => "pins.serial",
                    Current::Control(_) => "pins.pin",
                    Current::Chips(_) => "pins.chips",
                    Current::Sfp(_) => "pins.sfp",
                    Current::Monitor(_) => "pins.monitor",
                    _ => "pins.modules",
                })
            }),
        }
    }

    /// What was heard does not come again, and a name was typed.
    fn is_unsaved(&self) -> bool {
        matches!(self.over, Some(Over::Naming(_)))
            || match &self.tool {
                Current::Door(door) => !door.codes().is_empty(),
                Current::Monitor(monitor) => monitor.has_heard(),
                _ => false,
            }
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        let is_debug = around.settings().system.debug;
        self.until = agent::open(request, around.options, is_debug, &mut self.tool)?;
        if let Request::PinsPower(PinsPower { is_on, rail: PinsPowerRail::FiveVolts }) = request {
            // The work of the screen says what came of it, and the switch keeps it so.
            around.turns(Beside::FiveVolts, *is_on);
        }
        (self.is_direct, self.asked) = (true, request.operation().map(Asked::new));
        Ok(())
    }

    fn takes(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        match (request, &mut self.tool) {
            (Request::SerialInsert(insert), Current::Serial(serial)) => Some(serial.say(insert.data)),
            _ => None,
        }
    }

    fn found(&self) -> JobFound<'_> {
        self.asked.as_ref().map_or(JobFound::Unknown, |asked| asked.found(&self.tool))
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        Home::scenes(&mut |words, tool| give(words, Self::new(Current::Home(tool))));
        Serial::scenes(&mut |words, tool| give(words, Self::new(Current::Serial(tool))));
        Control::scenes(&mut |words, tool| give(words, Self::new(Current::Control(tool))));
        Chips::scenes(&mut |words, tool| give(words, Self::new(Current::Chips(tool))));
        Header::scenes(&mut |words, tool| give(words, Self::new(Current::Header(tool))));
        Monitor::scenes(&mut |words, tool| give(words, Self::new(Current::Monitor(tool))));
        Door::scenes(&mut |words, tool| give(words, Self::new(Current::Door(tool))));
        Sfp::scenes(&mut |words, tool| give(words, Self::new(Current::Sfp(tool))));
        Modules::scenes(&mut |words, tool| give(words, Self::new(Current::Modules(tool))));

        let mut over = |words, over| {
            give(words, Self { over: Some(over), ..Self::new(Current::Home(Home::new(0))) });
        };
        let mut no_power = |words, fault| over(words, Over::NoPower { fault, is_switch: true });
        no_power("too-much", Fault::TooMuchCurrent);
        no_power("battery", Fault::BatteryLow);
        no_power("charging", Fault::Charging);
        over("", Over::NotOpened(ProblemCode::TooManyOpen));
        let taken = |by, is_cable| {
            let taken = Taken { by: Holder::of(by), is_cable };
            Over::InUse(InUse { taken, sends: true, is_yes: false })
        };
        over("", taken("", false));
        over("cable", taken("qFlipper", true));
        Naming::scenes(&mut |words, naming| over(words, Over::Naming(naming)));
    }
}

/// What was read and is too much to give twice: whoever does the work puts it here, whole, and saves it from here.
#[derive(Clone, Debug, Stays)]
pub struct Held {
    pub(crate) registers: [u8; 256],
    /// Which registers they are. There is none until all of them are there.
    pub(crate) part: Option<ChipPart>,
    pub(crate) module: Option<Module>,
}

impl Default for Held {
    fn default() -> Self {
        Self { registers: [0; 256], part: None, module: None }
    }
}
