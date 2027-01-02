// SPDX-License-Identifier: GPL-3.0-only

//! The header at the top of the device: its pins one by one, 5 V, the adapter from serial to USB, what is wired to it,
//! and its modules.
//!
//! Nothing is driven, powered or sent because a screen opened, but for the adapter, whose row says "Use". 5 V is a switch
//! of the device that goes on when the person leaves, because a board is often left working on it.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Touch, step};
use oxiflipper_protocol::oxi::{Effect, Operation, ProblemCode};
use oxiflipper_ui::{
    Area, Around, Arrival, Beside, Card, Change, Ending, Entry, Lasted, Lasting, Lead, NewNames, Posed, Route, Shown,
    Sight, Stays, Step, To, Told, Work as _,
};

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
mod own;
mod part;
mod serial;
mod sfp;
mod tool;
mod tv;
mod uart;
mod wired;
mod words;
mod work;

use chips::Chips;
use control::Control;
use door::Door;
pub use door::{Card as DoorCard, Code, Way};
use home::Home;
pub use job::{
    Parts, keep_five_volts, perform,
    uart::{UartParts, perform_uart},
    wired::{WiredParts, look_for_chips, perform_wired},
};
use list::Header;
use modules::Modules;
use monitor::Monitor;
use naming::{Naming, Next};
pub use options::*;
use over::{InUse, LostPower, Over};
use own::Own;
use part::{Asked, Tools};
use serial::Serial;
use sfp::Sfp;
pub use sfp::{Live, Module};
use tool::{Place, Went, is_back, is_move};
pub use tv::{ForTv, TvColors};
use uart::Uart;
use wired::Wired;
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

impl Current {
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
            Went::Back => self.back(),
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

    fn back(&mut self) -> Step {
        let is_from_header = matches!(&self.tool, Current::Control(control) if control.from_header);
        if self.is_direct && !is_from_header || !self.tool.goes_back() {
            return Step::Leave;
        }
        self.takes_over = false;
        Change::Returned.into()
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
    fn again<T: Tools>(&mut self) -> Step {
        self.over = None;
        if let Some(tool) = T::tool_mut(&mut self.tool) {
            tool.again();
        }
        Change::Opened.into()
    }

    fn touch_over<T: Tools>(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.over {
            Some(Over::Naming(naming)) if T::SAVES => {
                let next = naming.touch(touch, is_ok, around);
                self.next(next)
            }
            Some(Over::NoPower { is_switch: true, .. }) if is_ok => {
                around.turns(Beside::FiveVolts, true);
                self.over = None;
                Change::Opened.into()
            }
            Some(Over::NoPower { .. }) if is_ok => self.again::<T>(),
            Some(Over::NoPower { .. } | Over::NotOpened(_)) if is_back(touch) => self.uncover(),
            Some(Over::InUse(question)) if is_ok || is_back(touch) => {
                if question.is_yes && is_ok {
                    self.takes_over = true;
                    self.again::<T>()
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

    fn does<T: Tools>(&self) -> Option<Does> {
        match &self.over {
            Some(Over::Naming(naming)) if T::SAVES => naming.does(),
            Some(_) => None,
            None => T::tool(&self.tool)?.does(),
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

    fn hear<T: Tools>(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.over {
            Some(Over::Naming(naming)) if T::SAVES => {
                let next = naming.heard(told);
                return self.next(next);
            }
            Some(_) => return Change::Stay.into(),
            None => {}
        }
        let Some(tool) = T::tool_mut(&mut self.tool) else { return Change::Stay.into() };
        match told {
            Told::Found(Found::Taken(taken)) => {
                around.is_held_by(taken.by.as_str());
                self.taken = Some(taken);
                Change::Stay.into()
            }
            // Nobody can be asked to make room for what the 3.3 V are needed for.
            Told::Over(Ending::Failed(ProblemCode::Busy)) if !matches!(work.does, Does::LowRail { .. }) => {
                let taken = self.taken.take().unwrap_or_default();
                // It never began, and the screen under the question says so.
                tool.stop();
                let sends = work.effect() == Effect::Sends;
                self.cover(Over::InUse(InUse { taken, sends, is_yes: false }))
            }
            told => {
                let went = tool.heard(&work.does, told, around);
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
        operations: &[
            Operation::PinsLook,
            Operation::PinsSet,
            Operation::PinsPower,
            Operation::PinsWatch,
            Operation::SerialOpen,
            Operation::ChipsFind,
            Operation::ChipsRead,
            Operation::ChipsWrite,
            Operation::SfpRead,
            Operation::DoorRead,
            Operation::ModulesLook,
            Operation::SerialWrite,
            Operation::SerialRead,
            Operation::SerialPass,
        ],
        guests: &[],
    };
    const GUESTS: &'static [&'static dyn Posed] = &[&over::LOST_POWER];
    const PARTS: u8 = part::COUNT;
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::Entry("serial"), Uart::PART),
        (Lead::Entry("monitor"), Uart::PART),
        (Lead::Entry("chips"), Wired::PART),
        (Lead::Entry("sfp"), Wired::PART),
        (Lead::Entry("door"), Wired::PART),
        (Lead::Operation(Operation::SerialOpen), Uart::PART),
        (Lead::Operation(Operation::SerialWrite), Uart::PART),
        (Lead::Operation(Operation::SerialRead), Uart::PART),
        (Lead::Operation(Operation::SerialPass), Uart::PART),
        (Lead::Operation(Operation::ChipsFind), Wired::PART),
        (Lead::Operation(Operation::ChipsRead), Wired::PART),
        (Lead::Operation(Operation::ChipsWrite), Wired::PART),
        (Lead::Operation(Operation::SfpRead), Wired::PART),
        (Lead::Operation(Operation::DoorRead), Wired::PART),
    ];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        match self.tool {
            Current::Home(_) | Current::Header(_) | Current::Control(_) | Current::Modules(_) => Own::PART,
            Current::Chips(_) | Current::Sfp(_) | Current::Door(_) => Wired::PART,
            Current::Serial(_) | Current::Monitor(_) => Uart::PART,
        }
    }

    fn code(part: u8) -> &'static dyn oxiflipper_ui::Door<Self> {
        part::door(part)
    }

    /// This and the ones below are for whoever has all of the code.
    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        Self::code(0).open(self, to, around)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        Self::code(self.part()).show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        Self::code(self.part()).touch(self, touch, is_ok, around)
    }

    fn retreat(&mut self, _: &mut Around<'_, '_, Options>) -> bool {
        !matches!(self.back(), Step::Leave)
    }

    fn is_unsaved(&self) -> bool {
        Self::code(self.part()).is_unsaved(self)
    }

    fn lasted(_: &Lasting, told: Told<&Found>, _: &mut Options, _: u32) -> Option<Arrival> {
        let Told::Found(Found::Supply(Supply::Failed(fault))) = told else { return None };
        Some(LostPower::because(*fault))
    }

    fn lasting(beside: Beside, _: &Options) -> Option<Lasting> {
        (beside == Beside::FiveVolts).then_some(Lasting::FiveVolts)
    }

    fn work_of(lasting: &Lasting) -> Option<Work> {
        let does = (*lasting == Lasting::FiveVolts).then_some(Does::FiveVolts)?;
        Some(Work { does, takes_over: false, until: Until::Stopped })
    }

    fn found_of(lasted: Lasted) -> Option<Found> {
        if let Lasted::Supply(supply) = lasted { Some(Found::Supply(supply)) } else { None }
    }

    fn lasted_of(found: &Found) -> Option<Lasted> {
        if let Found::Supply(supply) = found { Some(Lasted::Supply(*supply)) } else { None }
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

        Naming::scenes(&mut |words, naming| {
            let over = Some(Over::Naming(naming));
            give(words, Self { over, ..Self::new(Current::Chips(Chips::new())) });
        });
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
