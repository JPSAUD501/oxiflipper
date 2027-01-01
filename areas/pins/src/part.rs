// SPDX-License-Identifier: GPL-3.0-only

//! The parts that the code of the area is in, one of which is loaded at a time. What the person did is in [`Pins`], which
//! stays, so the next part goes on with it.

use core::marker::PhantomData;

use oxiflipper_design::{Signal, Text, Touch};
use oxiflipper_protocol::oxi::{
    JobFound, ModulesLookResultListens, Operation, PinsPower, PinsPowerRail, ProblemCode, Request,
};
use oxiflipper_ui::{
    Around, At, Beside, Change, Door, Nature, Of, Returned, Says, Shown, Sight, Spot, Stays, Step, To, Told, Wrong,
};

use crate::{
    Current, Found, Options, Pins, Work,
    home::Home,
    list::Header,
    over::{Over, show_no_power, show_not_opened},
    own::Own,
    serial::Serial,
    tool::{Place, Tool, Went},
    uart::Uart,
    wired::Wired,
    work::{Does, Until},
};

/// What only one part has the code of. All else is in each of them.
pub(crate) trait Tools {
    const PART: u8;
    /// Whether anything of it can be saved. Only then the part has the keyboard.
    const SAVES: bool;

    /// Nothing for a tool of another part.
    fn tool(current: &Current) -> Option<&dyn Tool>;
    fn tool_mut(current: &mut Current) -> Option<&mut dyn Tool>;

    /// Puts the screen for what a program wants in place of this tool, and says when its work is over. Only debug mode
    /// has what can break the device.
    fn ask(request: &Request<'_>, options: &Options, is_debug: bool, tool: &mut Current) -> Result<Until, Wrong>;

    /// What a program brings for the work that goes on.
    fn takes(_: &Request<'_>, _: &mut Current) -> Option<Result<(), ProblemCode>> {
        None
    }

    /// Puts what the tool has in the shape that the program gets, while the work goes on.
    fn see(operation: Operation, tool: &mut Current, options: &Options, is_debug: bool) -> Lends;

    /// The answer. There is none when the person went to another tool meanwhile.
    fn found<'a>(asked: &'a Asked, tool: &'a Current) -> JobFound<'a>;
}

/// The door of a part.
pub(crate) struct Part<T>(PhantomData<T>);

pub(crate) const COUNT: u8 = 3;

pub(crate) const fn door(part: u8) -> &'static dyn Door<Pins> {
    match part {
        Wired::PART => &Part::<Wired>(PhantomData),
        Uart::PART => &Part::<Uart>(PhantomData),
        _ => &Part::<Own>(PhantomData),
    }
}

/// What a program asked for last, and what of the answer no screen has in the shape that the program gets.
#[derive(Stays)]
pub(crate) struct Asked {
    pub operation: Operation,
    pub lends: Lends,
}

#[derive(Stays)]
pub(crate) enum Lends {
    Nothing,
    /// So many of those that the header has, and what each is called.
    Holes(usize, Text<224>),
    Words(Text<192>),
    Listens(ModulesLookResultListens),
}

impl Asked {
    pub const fn new(operation: Operation) -> Self {
        Self { operation, lends: Lends::Nothing }
    }
}

/// When the work of a program is over that says so with a number. Without one it goes on.
pub(crate) const fn lasts(for_ms: u32) -> Until {
    if for_ms == 0 { Until::Stopped } else { Until::After(for_ms) }
}

impl<T: Tools> Door<Pins> for Part<T> {
    fn open(&self, pins: &mut Pins, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let options = &*around.options;
        let To::Screen(At { entry, about: "", row }) = to else { return None };
        match entry {
            "" => pins.tool = Current::Home(Home::new(row.unwrap_or(0))),
            // Only a key that says so makes it begin.
            "serial" => pins.tool = Current::Serial(Serial::new(options)),
            "pin" => pins.tool.opens(Place::Control, options),
            "chips" => pins.tool.opens(Place::Chips, options),
            "header" => pins.tool = Current::Header(row.map_or_else(Header::first, Header::new)),
            "monitor" => pins.tool.opens(Place::Monitor, options),
            "door" => pins.tool.opens(Place::Door, options),
            "sfp" => pins.tool.opens(Place::Sfp, options),
            "modules" => pins.tool.opens(Place::Modules, options),
            _ => return None,
        }
        pins.is_direct = !entry.is_empty();
        Some(())
    }

    fn nature(&self, pins: &Pins) -> Nature {
        match &pins.over {
            Some(Over::Naming(naming)) if T::SAVES => naming.nature(),
            Some(Over::NoPower { .. } | Over::NotOpened(_)) => {
                Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL }
            }
            Some(Over::InUse(_) | Over::Naming(_)) => Nature::STILL,
            None => T::tool(&pins.tool).map_or(Nature::STILL, |tool| tool.nature()),
        }
    }

    fn show(&self, pins: &Pins, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &pins.over {
            Some(Over::Naming(naming)) if T::SAVES => naming.show(to, sight),
            Some(Over::Naming(_)) => {}
            Some(Over::NoPower { fault, .. }) => show_no_power(*fault, to, sight),
            Some(Over::NotOpened(why)) => show_not_opened(*why, to, sight),
            Some(Over::InUse(question)) => question.show(to, sight),
            None => {
                if let Some(tool) = T::tool(&pins.tool) {
                    tool.show(to, sight);
                }
            }
        }
    }

    fn touch(&self, pins: &mut Pins, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let before = (pins.until != Until::Stopped).then(|| pins.does::<T>());
        let step = if pins.over.is_some() {
            pins.touch_over::<T>(touch, is_ok, around)
        } else {
            let went =
                T::tool_mut(&mut pins.tool).map_or(Went::Here(Change::Stay), |tool| tool.touch(touch, is_ok, around));
            pins.went(went, around)
        };
        if before.is_some_and(|before| before != pins.does::<T>()) {
            pins.until = Until::Stopped;
        }
        step
    }

    fn end(&self, pins: &mut Pins, _: &mut Around<'_, '_, Options>) -> Step {
        match &pins.over {
            Some(Over::Naming(naming)) if T::SAVES => {
                let next = naming.end();
                pins.next(next)
            }
            Some(_) => Change::Stay.into(),
            None => T::tool_mut(&mut pins.tool).map_or(Change::Stay, |tool| tool.end()).into(),
        }
    }

    fn stop(&self, pins: &mut Pins, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut pins.over {
            Some(Over::Naming(naming)) if T::SAVES => {
                let next = naming.stop();
                pins.next(next)
            }
            Some(_) => pins.uncover(),
            None => {
                let went = T::tool_mut(&mut pins.tool).map_or(Went::Here(Change::Stay), |tool| tool.stop());
                pins.went(went, around)
            }
        }
    }

    fn work(&self, pins: &Pins) -> Option<Work> {
        pins.does::<T>().map(|does| Work { does, takes_over: pins.takes_over, until: pins.until })
    }

    fn returned(&self, pins: &mut Pins, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        if let Returned::NotOpened(why) = with {
            return pins.cover(Over::NotOpened(why));
        }
        Change::Returned.into()
    }

    fn begins(&self, pins: &mut Pins, work: &Work) {
        if pins.over.is_none()
            && let Some(tool) = T::tool_mut(&mut pins.tool)
        {
            tool.begins(&work.does);
        }
    }

    fn heard(&self, pins: &mut Pins, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if work.does == Does::FiveVolts {
            return pins.hear_switch(told);
        }
        let is_over = matches!(told, Told::Over(_));
        let step = pins.hear::<T>(work, told, around);
        if let Some(asked) = &mut pins.asked {
            let is_debug = around.settings().system.debug;
            asked.lends = T::see(asked.operation, &mut pins.tool, around.options, is_debug);
        }
        if is_over {
            pins.until = Until::Stopped;
        }
        step
    }

    fn takes(&self, pins: &mut Pins, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        T::takes(request, &mut pins.tool)
    }

    fn fold(&self, pins: &Pins) -> Option<Spot> {
        if pins.over.is_some() {
            return None;
        }
        match &pins.tool {
            Current::Home(home) => Some(Spot::new("pins").on_row(home.selected)),
            Current::Header(header) if pins.is_direct => header.row().map(|row| Spot::new("pins.header").on_row(row)),
            // A code that somebody showed does not come again.
            Current::Door(_) | Current::Header(_) => None,
            Current::Monitor(monitor) if monitor.has_heard() => None,
            // The program has its answer, and what is wired is still there for the next look.
            tool => pins.asked.as_ref().map(|_| {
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
    fn is_unsaved(&self, pins: &Pins) -> bool {
        matches!(pins.over, Some(Over::Naming(_)))
            || match &pins.tool {
                Current::Door(door) => !door.codes().is_empty(),
                Current::Monitor(monitor) => monitor.has_heard(),
                _ => false,
            }
    }

    fn ask(
        &self,
        pins: &mut Pins,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        let is_debug = around.settings().system.debug;
        let until = T::ask(request, around.options, is_debug, &mut pins.tool);
        pins.until = until.map_err(|wrong| around.refuses(wrong))?;
        if let Request::PinsPower(PinsPower { is_on, rail: PinsPowerRail::FiveVolts }) = request {
            // The work of the screen says what came of it, and the switch keeps it so.
            around.turns(Beside::FiveVolts, *is_on);
        }
        (pins.is_direct, pins.asked) = (true, request.operation_for::<Of<Pins>>().map(Asked::new));
        Ok(())
    }

    fn found<'a>(&self, pins: &'a Pins) -> JobFound<'a> {
        pins.asked.as_ref().map_or(JobFound::Unknown, |asked| T::found(asked, &pins.tool))
    }
}
