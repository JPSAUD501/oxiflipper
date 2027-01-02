// SPDX-License-Identifier: GPL-3.0-only

//! Two made-up areas. The first screen has one row for each kind of job. The tests here run it on a computer, and
//! `jobs_test` of the firmware on the real drivers. The other one is for what goes on beside the front.

use oxiflipper_design::{Action, Content, Icon, Key, List, Name, Row, Signal, Text, Touch, View, step};
use oxiflipper_protocol::oxi::{Effect, Operation, ProblemCode, Request, TagReadTechnology};
use oxiflipper_ui::{
    Area, Around, At, Beside, Both, Card, Change, Ending, Lasting, Lead, Nature, Needs, NoOptions, Route, Says, Shown,
    Sight, Stays, Step, To, Told, options::Number,
};

oxiflipper_ui::areas! {
    first trial: Trial = super::made_up::jobs::Trial;
    radio: Radio = super::made_up::radio::Radio;
}

impl From<jobs::Found> for Found {
    fn from(found: jobs::Found) -> Self {
        Self::Trial(found)
    }
}

impl From<radio::Found> for Found {
    fn from(found: radio::Found) -> Self {
        Self::Radio(found)
    }
}

const fn card(name: &'static str, operations: &'static [Operation]) -> Card {
    Card {
        name,
        title: Both("Trial", "Teste"),
        icon: Icon::Folder,
        is_in_menu: false,
        entries: &[],
        files: &[],
        operations,
        guests: &[],
    }
}

/// The first screen, with nothing over it.
pub mod jobs {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub enum Work {
        /// Listens with the radio until somebody stops it.
        Listen,
        /// Has the chip for cards on until somebody stops it.
        ReadCards,
        /// Fails at once.
        Fail,
        /// Goes on for as long as OK is down.
        Send,
        /// Turns the radio on, and breaks the firmware.
        BreakListening,
        /// The same with the chip for cards.
        BreakReading,
    }

    /// What OK does on each row. The one that fails sends for as long as OK is held.
    pub const ROWS: [(Work, &str); 5] = [
        (Work::Listen, "Listen"),
        (Work::ReadCards, "Read cards"),
        (Work::Fail, "Fail"),
        (Work::BreakListening, "Break listening"),
        (Work::BreakReading, "Break reading"),
    ];

    impl oxiflipper_ui::Work for Work {
        fn effect(&self) -> Effect {
            if *self == Self::Send { Effect::Sends } else { Effect::Listens }
        }

        fn name(&self) -> &'static str {
            "trial.work"
        }

        fn needs(&self) -> Needs {
            match self {
                Self::Listen | Self::BreakListening | Self::Send => Needs::SUBGHZ,
                Self::ReadCards | Self::BreakReading => Needs::NFC,
                Self::Fail => Needs::NOTHING,
            }
        }
    }

    /// How often it heard something.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub struct Found(pub u32);

    #[derive(Default, Stays)]
    pub struct Trial {
        row: usize,
        on: Option<Work>,
        heard: u32,
        problem: Option<ProblemCode>,
    }

    impl Area for Trial {
        const CARD: Card = card("trial", &[]);
        type Options = NoOptions;
        type Work = Work;
        type Found = Found;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            matches!(to, To::Screen(_)).then_some(())
        }

        fn nature(&self) -> Nature {
            let says = match self.on {
                None => Says::Nothing,
                Some(Work::Send) => Says::SendingWhileHeld,
                Some(_) => Says::Signal(Signal::Working),
            };
            Nature { says, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let (work, name) = ROWS[at];
                let row = Row::new(Name(name), Action::press("Start"));
                show(if work == Work::Fail { row.held(Action::hold("Send").sends()) } else { row });
            };
            let title: Text<32> = match (self.on, self.problem) {
                (Some(_), _) => Text::from_format(format_args!("Heard {}", self.heard)),
                (None, Some(_)) => Text::of("Failed"),
                (None, None) => Text::of("Still"),
            };
            let list = List { count: ROWS.len(), selected: self.row, row: &row, empty: None };
            to.view(if self.on.is_some() { "on" } else { "" }, &View::new(title.as_str(), Content::List(list)));
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match (self.on, touch) {
                (Some(Work::Send), Touch::Release(Key::Ok)) => self.on = None,
                (None, Touch::Press(Key::Right)) => return Step::Go(Route::to("radio")),
                (Some(_), _) => return Change::Stay.into(),
                (None, _) if is_ok => {
                    let (work, change) = match (ROWS[self.row].0, touch) {
                        (Work::Fail, Touch::Hold(_)) => (Work::Send, Change::Moved),
                        (work, _) => (work, Change::Opened),
                    };
                    *self = Self { row: self.row, on: Some(work), ..Self::default() };
                    return change.into();
                }
                (None, _) => self.row = step(self.row, ROWS.len(), touch),
            }
            Change::Moved.into()
        }

        fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
            self.on = None;
            Change::Returned.into()
        }

        fn work(&self) -> Option<Work> {
            self.on
        }

        fn heard(&mut self, _: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match told {
                Told::Found(Found(count)) => {
                    self.heard = count;
                    Change::Progress.into()
                }
                Told::Over(ending) => {
                    self.on = None;
                    if let Ending::Failed(code) = ending {
                        self.problem = Some(code);
                    }
                    Change::Returned.into()
                }
                Told::Progress { .. } => Change::Stay.into(),
            }
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// Two switches of the device, a radio that listens for as long as the area is open, a sweep that needs the same radio and
/// takes another speed while it goes, and an operation without a screen.
pub mod radio {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub enum Work {
        Power,
        Beacon,
        Listen,
        Sweep {
            speed: u32,
        },
        /// It is asked for by a program, and has no screen.
        Look,
    }

    impl oxiflipper_ui::Work for Work {
        fn effect(&self) -> Effect {
            match self {
                Self::Power | Self::Beacon => Effect::Sends,
                Self::Listen | Self::Sweep { .. } => Effect::Listens,
                Self::Look => Effect::Reads,
            }
        }

        fn name(&self) -> &'static str {
            "radio.work"
        }

        fn needs(&self) -> Needs {
            match self {
                Self::Power | Self::Beacon => Needs::NOTHING,
                Self::Listen | Self::Sweep { .. } | Self::Look => Needs::SUBGHZ,
            }
        }

        fn becomes(&self, next: &Self) -> bool {
            matches!((self, next), (Self::Sweep { .. }, Self::Sweep { .. }))
        }
    }

    /// How many jobs had what the area keeps, with this one.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub struct Found(pub u32);

    #[derive(Default, Stays)]
    pub struct Held {
        pub jobs: u32,
    }

    pub const ROWS: [&str; 3] = ["5 V", "Beacon", "Sweep"];

    #[derive(Default, Stays)]
    pub struct Radio {
        row: usize,
        /// While it sweeps.
        speed: Option<u32>,
        jobs: u32,
        problem: Option<ProblemCode>,
    }

    impl Area for Radio {
        const CARD: Card = card("radio", &[Operation::TagRead]);
        const LEADS: &'static [(Lead, u8)] = &[(Lead::Tag(TagReadTechnology::Nfc), 0)];
        const DOES: &'static [Operation] = &[Operation::TagRead];
        type Options = NoOptions;
        type Work = Work;
        type Found = Found;
        type Held = Held;

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            (to == To::Screen(At::START)).then_some(())
        }

        fn nature(&self) -> Nature {
            let says = if self.speed.is_some() { Says::Signal(Signal::Working) } else { Says::Nothing };
            Nature { says, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let action = Action::press("Start");
                show(Row::new(Name(ROWS[at]), if at == 2 { action } else { action.sends() }));
            };
            let title: Text<32> = match self.problem {
                Some(_) => Text::of("Failed"),
                None => Text::from_format(format_args!("Jobs {}", self.jobs)),
            };
            let list = List { count: ROWS.len(), selected: self.row, row: &row, empty: None };
            to.view(if self.speed.is_some() { "sweep" } else { "" }, &View::new(title.as_str(), Content::List(list)));
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
            match (&mut self.speed, touch) {
                (Some(speed), Touch::Press(Key::Up)) => *speed += 1,
                (Some(_), _) => return Change::Stay.into(),
                (None, Touch::Press(Key::Back)) => return Step::Leave,
                (None, _) if is_ok && self.row == 2 => {
                    (self.speed, self.problem) = (Some(1), None);
                    return Change::Opened.into();
                }
                (None, _) if is_ok => {
                    let beside = [Beside::FiveVolts, Beside::Beacon][self.row];
                    around.turns(beside, !around.is_on(beside));
                }
                (None, _) => self.row = step(self.row, ROWS.len(), touch),
            }
            Change::Moved.into()
        }

        fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
            self.speed = None;
            Change::Returned.into()
        }

        fn work(&self) -> Option<Work> {
            self.speed.map(|speed| Work::Sweep { speed })
        }

        fn beside(&self, beside: Beside) -> Option<Work> {
            (beside == Beside::Listening).then_some(Work::Listen)
        }

        fn lasting(beside: Beside, _: &NoOptions) -> Option<Lasting> {
            match beside {
                Beside::FiveVolts => Some(Lasting::FiveVolts),
                Beside::Beacon => Some(Lasting::Beacon { every: Number::near(1), strength: Number::near(0) }),
                _ => None,
            }
        }

        fn work_of(lasting: &Lasting) -> Option<Work> {
            match lasting {
                Lasting::FiveVolts => Some(Work::Power),
                Lasting::Beacon { .. } => Some(Work::Beacon),
                Lasting::Disk { .. } => None,
            }
        }

        fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match told {
                Told::Found(Found(jobs)) => {
                    self.jobs = jobs;
                    Change::Progress.into()
                }
                Told::Over(ending) if matches!(work, Work::Sweep { .. }) => {
                    self.speed = None;
                    if let Ending::Failed(code) = ending {
                        self.problem = Some(code);
                    }
                    Change::Returned.into()
                }
                _ => Change::Stay.into(),
            }
        }

        fn does(request: &Request<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Result<Work, ProblemCode>> {
            matches!(request, Request::TagRead(_)).then_some(Ok(Work::Look))
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}
