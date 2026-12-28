// SPDX-License-Identifier: GPL-3.0-only

//! Remotes of TVs and of everything else that listens to infrared light. A saved one is a pad under the keys of the
//! device, a new one is learned button by button without a question in between, and one that nobody has any more is found
//! by trying the signals of many.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Line, Text, Touch};
use oxiflipper_protocol::oxi::Operation;
use oxiflipper_ui::{
    Area, Around, Both, Card, Choice, Door, Entry, Errand, Kinds, Lead, NewNames, Pick, Route, Shown, Sight, Stays,
    Step, Title, To as Opens, options,
};

mod act;
mod agent;
mod ask;
mod button;
mod editing;
mod held;
mod jobs;
mod keys;
mod learning;
mod light;
mod part;
mod remote;
mod saving;
mod scenes;
mod screen;
mod show;
mod universal;
mod words;
mod work;

pub use button::{Button, Kind};
pub use held::{Hearing, Held};
pub use jobs::{
    Ports, run, run_agent, run_commands, run_editing, run_file_commands, run_learning, run_saving, run_universal,
    run_universal_commands,
};
pub use keys::{Heard, Learned, State};
pub use light::{Light, Out};
pub use screen::Layer;
pub use work::{
    Edit, Found, Given, HearAs, How, Lengths, Looks, Piece, Reason, Through, To, Trouble, What, Which, Work,
};

use agent::Agent;
use keys::Keys;
use learning::Learning;
use part::Scenes as _;
use remote::Remote;
use saving::Saving;
use screen::{Goal, Pressed, Screen, Sent, Used};
use universal::Universal;
use work::ROWS;

options! {
    pub struct Options on "infrared.options" {
        /// What the last remote that was learned is for.
        pub kind: Kind = Kind::Tv => words::KIND,
        /// Where the light goes out.
        pub send_from: SendFrom = SendFrom::Inside => words::SEND_FROM,
        /// Whether a module on pin 2 gets 5 V from pin 1 while it sends.
        pub power_module: bool = false => words::POWER_MODULE,
        pub hear_as: HearAs = HearAs::Automatic => words::HEAR_AS,
        /// The keys that were used last, which are those that a remote opens on when it has them.
        pub layer: Layer = Layer::First => words::OPENS_ON,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum SendFrom {
    Inside,
    Pin2,
    Automatic,
}

impl Choice for SendFrom {
    const ALL: &'static [Self] = &[Self::Inside, Self::Pin2, Self::Automatic];

    fn key(self) -> &'static str {
        match self {
            Self::Inside => "inside",
            Self::Pin2 => "pin_2",
            Self::Automatic => "automatic",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Inside => Both("Inside", "Interno"),
            Self::Pin2 => Both("Pin 2", "Pino 2"),
            Self::Automatic => Both("Automatic", "Automático"),
        }
    }
}

impl Options {
    const fn through(&self, takes_over: bool) -> Through {
        match self.send_from {
            SendFrom::Inside => Through::Inside,
            SendFrom::Pin2 => Through::Pin2 { is_powered: self.power_module, takes_over },
            SendFrom::Automatic => Through::Automatic,
        }
    }
}

#[derive(Stays)]
pub struct Infrared {
    screen: Screen,
    /// The part that came to this screen, for those that every part has.
    on: u8,
    keys: Keys,
    /// Of the remote or the library. It is empty for a remote that is not saved.
    path: Line,
    /// Where Back goes from the remote.
    from: Goal,
    /// The person began on the first screen of the area.
    is_rooted: bool,
    through: Through,
    hear_as: HearAs,
    /// How the person wants what is new to be called.
    names: NewNames,
    layer: Layer,
    used: Used,
    /// Another one for each remote that is learned.
    session: u8,
    /// How many different signals a program wants to hear.
    most: Option<u8>,
    /// What the work that goes on said before it fails.
    trouble: Option<Trouble>,
    /// Whether there was a module on pin 2 when something looked last.
    has_module: Option<bool>,
    /// What had pin 2, and whether the person said that it makes room.
    held_by: Line,
    takes_over: bool,
    gave: Gave,
}

/// What a program that asked for something gets.
#[derive(Default, Stays)]
struct Gave {
    /// What it asked for. There is none after somebody pressed a key, because what is on then is something else.
    operation: Option<Operation>,
    text: Text<ROWS>,
    /// How many went out, the last one that did, or where to go on.
    number: u32,
    revision: u32,
}

/// Where remotes are saved, here and in Momentum.
const FOLDER: &str = "/ext/infrared";
/// Where the libraries that come with the firmware are.
const ASSETS: &str = "/ext/infrared/assets/";
const REMOTE: &str = ".ir";

/// Nothing is open or learned yet.
impl Default for Infrared {
    fn default() -> Self {
        Self::new(Screen::Root { selected: 0, waits: None }, Keys::Learned(Learned::new(Kind::Any)))
    }
}

impl Infrared {
    fn new(screen: Screen, keys: Keys) -> Self {
        Self {
            screen,
            on: 0,
            keys,
            path: Line::default(),
            from: Goal::Leave,
            is_rooted: false,
            through: Through::Inside,
            hear_as: HearAs::Automatic,
            names: NewNames::START,
            layer: Layer::First,
            used: Used::default(),
            session: 0,
            most: None,
            trouble: None,
            has_module: None,
            held_by: Line::default(),
            takes_over: false,
            gave: Gave::default(),
        }
    }

    const fn goes_by(&mut self, options: &Options) {
        (self.through, self.hear_as, self.layer) = (options.through(self.takes_over), options.hear_as, options.layer);
    }

    const fn is_sending(&self) -> bool {
        matches!(
            self.screen,
            Screen::Learn { sent: Sent::Now, .. }
                | Screen::Keys { sent: Sent::Now, .. }
                | Screen::Key { is_sending: true, .. }
                | Screen::Tried { is_sending: true, .. }
                | Screen::Pad { pressed: Some(Pressed { is_held: true, .. }), .. }
                | Screen::Sending { .. }
                | Screen::Trying { .. }
        )
    }
}

impl Area for Infrared {
    const CARD: Card = Card {
        name: "infrared",
        title: words::REMOTES,
        icon: Icon::Remote,
        is_in_menu: true,
        entries: &[
            Entry { name: "learn", words: words::LEARN_REMOTE },
            Entry { name: "learn.kind", words: words::KIND },
            Entry { name: "learned", words: words::WAITS },
            Entry { name: "universal", words: words::UNIVERSAL },
            Entry { name: "options", words: words::SETTINGS },
        ],
        files: &[REMOTE],
        operations: &[
            Operation::SignalSend,
            Operation::InfraredFacts,
            Operation::InfraredSend,
            Operation::InfraredTry,
            Operation::InfraredListen,
            Operation::InfraredSave,
            Operation::InfraredEdit,
            Operation::InfraredLibraries,
        ],
        guests: &[],
    };
    const PARTS: u8 = part::COUNT;
    /// A file and what sends lead to the first part.
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::Entry("learn"), Learning::PART),
        (Lead::Entry("learn.kind"), Learning::PART),
        (Lead::Entry("learned"), Saving::PART),
        (Lead::Operation(Operation::InfraredListen), Learning::PART),
        (Lead::Entry("universal"), Universal::PART),
        (Lead::Operation(Operation::InfraredTry), Universal::PART),
        (Lead::Operation(Operation::InfraredLibraries), Universal::PART),
        (Lead::Operation(Operation::InfraredFacts), Agent::PART),
        (Lead::Operation(Operation::InfraredSave), Agent::PART),
        (Lead::Operation(Operation::InfraredEdit), Agent::PART),
    ];
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn part(&self) -> u8 {
        self.part_of_screen()
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        part::door(part)
    }

    /// This and the ones below are for whoever has all of the code.
    fn open(&mut self, to: Opens<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        Self::code(Remote::PART).open(self, to, around)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        Self::code(self.part()).show(self, to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        Self::code(self.part()).touch(self, touch, is_ok, around)
    }

    fn retreat(&mut self, _: &mut Around<'_, '_, Options>) -> bool {
        let step = match (&self.screen, &self.keys) {
            // Nothing was listened to, and what was heard before is there.
            (Screen::Learn { .. }, Keys::Learned(learned)) if learned.count() > 0 => self.go(Goal::Learned),
            (Screen::Learn { .. }, _) => self.go(self.from),
            // The name that was typed is nowhere else.
            (Screen::Typing { .. }, _) => return false,
            _ => self.back(),
        };
        !matches!(step, Step::Leave)
    }

    fn is_unsaved(&self) -> bool {
        Self::code(self.part()).is_unsaved(self)
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::all(give);
    }
}

impl Infrared {
    /// The person picks a file of a remote on the card. It begins on the last one, when there is one.
    fn pick(title: Both, last: Option<&Line>) -> Step {
        let files = Kinds::new(Self::CARD.files).unwrap_or_default();
        let folder = last.cloned().unwrap_or_else(|| Line::of(FOLDER));
        let pick = Pick::new(Title::Ours(title.into()), files, folder);
        Step::Go(Route::Errand(Errand::Pick(pick)))
    }
}
