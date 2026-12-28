// SPDX-License-Identifier: GPL-3.0-only

//! A made-up area, with one row for each kind of job. The tests here run it on a computer, and `jobs_test` of the
//! firmware on the real drivers.

use oxiflipper_design::{Action, Content, Icon, Key, List, Name, Row, Signal, Text, Touch, View, step};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{
    Area, Around, Both, Card, Change, Ending, Nature, Needs, NoOptions, NoWork, Says, Shown, Sight, Stays, Step, To,
    Told,
};

oxiflipper_ui::areas! {
    first trial: Trial = super::made_up::jobs::Trial;
    other: Other = super::made_up::jobs::Other;
}

impl From<jobs::Found> for Found {
    fn from(found: jobs::Found) -> Self {
        Self::Trial(found)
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

    const fn card(name: &'static str) -> Card {
        Card {
            name,
            title: Both("Trial", "Teste"),
            icon: Icon::Folder,
            is_in_menu: false,
            entries: &[],
            files: &[],
            operations: &[],
            guests: &[],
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
        const CARD: Card = card("trial");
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

    /// Nothing opens it. There has to be one more than the first.
    #[derive(Default, Stays)]
    pub struct Other;

    impl Area for Other {
        const CARD: Card = card("other");
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, _: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            None
        }

        fn show(&self, _: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {}

        fn touch(&mut self, _: Touch, _: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            Step::Leave
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self);
        }
    }
}
