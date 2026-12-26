// SPDX-License-Identifier: GPL-3.0-only

//! The scripts that type on a computer: one is read, checked, typed, paused and ended here, and here is with which
//! keyboard and as whom.
//!
//! On the display this has no name of its own. The list of all scripts is of another area, which is to lead here for a
//! script that types, and until it does the first screen of this one is a short list. It is begun and not finished, so the
//! device does not show it yet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Key, Line, Scroll, Signal, Text, Touch, step, within};
use oxiflipper_protocol::oxi::{
    BadusbCheckResult, BadusbLayoutsResult, BadusbTrouble, BadusbTypeBy, BadusbTypeResult, JobFound, Operation,
    ProblemCode, Request,
};
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, CardTrouble, Change, Ending, Entry, Errand, Kinds, Nature, Pick, Returned, Route,
    Says, Shown, Sight, Spot, Stays, Step, Title, To, Told,
};

mod chosen;
mod job;
mod keyboards;
mod options;
mod show;
mod text;
mod words;
mod work;

pub use job::{Held, Ports, work};
pub use keyboards::LayoutName;
pub use options::{Digits, Mine, Options, Pair, Way};
pub use work::{Begins, Checked, Doing, End, Found, Keys, Letters, Order, State, What, Without, Work};

use chosen::{Choosing, Reached, Setting};
use text::Part;
use words::*;
use work::{TROUBLES, duration, is_fault};

/// Where the scripts are, here and in Momentum.
pub const FOLDER: &str = "/ext/badusb";

#[derive(Stays)]
pub struct Badusb {
    screen: Screen,
    script: Script,
    /// What is typed or paused.
    going: Option<Going>,
    /// The person began at the list here, and goes back there.
    has_list: bool,
}

impl Default for Badusb {
    fn default() -> Self {
        let script = Script::new(What::default(), Keys::default());
        Self { screen: Screen::Opening, script, going: None, has_list: false }
    }
}

/// The one that is open.
#[derive(Stays)]
struct Script {
    what: What,
    keys: Keys,
    way: Way,
    checked: Checked,
    troubles: [BadusbTrouble; TROUBLES],
    part: Part,
    scroll: Scroll,
    /// A program asked for it, and it goes when it is over.
    is_asked: bool,
}

#[derive(Stays)]
struct Going {
    order: Order,
    state: State,
    /// From 0 to 100.
    percent: u8,
    called: Line,
    end: Option<End>,
    /// It cannot go on, because the file is another one.
    is_changed: bool,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
#[derive(Stays)]
enum Screen {
    Start {
        selected: usize,
    },
    /// One is paused, and the person wants another.
    Another,
    Opening,
    /// The keyboard that was chosen is gone, and this is its name.
    LayoutGone {
        name: LayoutName,
        without: Without,
    },
    Script,
    /// This line stopped it, or nothing did yet.
    Trouble {
        by: Option<BadusbTrouble>,
    },
    Troubles {
        scroll: Scroll,
        by: Option<BadusbTrouble>,
    },
    Taken {
        by: Text<32>,
        selected: usize,
    },
    Running,
    Paused,
    Stopped,
    Done,
    Lost(Lost),
    Choosing(Choosing),
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Lost {
    Computer,
    Card,
    File,
    /// There is no room for one more screen.
    TooMany,
    Radio,
    /// A program asked for a keyboard that is not there.
    Layout,
    /// A program asked, and something else has the cable or the radio.
    InUse,
}

impl Script {
    fn new(what: What, keys: Keys) -> Self {
        Self {
            what,
            keys,
            way: Way::Cable,
            checked: Checked::default(),
            troubles: [BadusbTrouble::default(); TROUBLES],
            part: Part::default(),
            scroll: Scroll::down(0),
            is_asked: false,
        }
    }

    fn troubles(&self) -> &[BadusbTrouble] {
        let count = usize::try_from(self.checked.count).unwrap_or(usize::MAX);
        &self.troubles[..count.min(TROUBLES)]
    }

    fn size(&self) -> usize {
        usize::try_from(self.checked.size).unwrap_or(usize::MAX)
    }

    /// What a person has to know before it runs.
    fn has_news(&self) -> bool {
        let Checked { lines, can_finish, ref missing, ref never, .. } = self.checked;
        lines == 0 || !can_finish || missing.lines > 0 || never.lines > 0
    }
}

impl Badusb {
    fn paused(&self) -> Option<&Going> {
        self.going.as_ref().filter(|_| !matches!(self.screen, Screen::Running))
    }

    /// Of the first list: the paused one, another one and the options.
    fn rows(&self) -> usize {
        2 + usize::from(self.paused().is_some())
    }

    fn open_script(&mut self, what: What, options: &Options) {
        (self.script, self.going) = (Script::new(what, usual(options)), None);
        self.screen = Screen::Opening;
    }

    /// Out of the script.
    fn leave(&mut self) -> Step {
        if !self.has_list {
            return Step::Leave;
        }
        self.screen = Screen::Start { selected: 0 };
        Change::Returned.into()
    }

    /// Back to the text, or to what is wrong in it.
    fn close(&mut self) -> Step {
        self.going = None;
        if self.script.is_asked || self.script.checked == Checked::default() {
            return self.leave();
        }
        self.screen = self.page();
        Change::Returned.into()
    }

    fn page(&self) -> Screen {
        if self.script.has_news() { Screen::Trouble { by: None } } else { Screen::Script }
    }

    /// The person said yes to what is on the screen.
    fn run(&mut self, options: &Options) -> Step {
        let Script { what, checked, way, .. } = &self.script;
        let keys = Keys { by_hand: checked.layout.clone(), usual: LayoutName::default() };
        self.start(Order {
            what: what.clone(),
            keys,
            way: Some(*way),
            mine: Mine::of(options),
            takes_over: false,
            anyway: true,
            begins: Begins::Start,
            turn: 0,
        });
        Change::Opened.into()
    }

    fn start(&mut self, order: Order) {
        self.screen = Screen::Running;
        let (state, called) = (State::default(), Line::default());
        self.going = Some(Going { order, state, percent: 0, called, end: None, is_changed: false });
    }

    /// Goes on with what is paused, or with what waits for the person.
    fn go_on(&mut self, begins: Begins) -> Step {
        let Some(going) = &mut self.going else { return Change::Stay.into() };
        going.order = Order { begins, turn: going.order.turn.wrapping_add(1), ..going.order.clone() };
        going.state.doing = Doing::Starts;
        self.screen = Screen::Running;
        Change::Opened.into()
    }

    fn pause(&mut self) -> Step {
        self.screen = Screen::Paused;
        Change::Opened.into()
    }

    fn end_it(&mut self) -> Step {
        self.screen = Screen::Stopped;
        Change::Opened.into()
    }

    fn lose(&mut self, lost: Lost) -> Step {
        self.screen = Screen::Lost(lost);
        Change::Opened.into()
    }

    /// The file was read whole.
    fn opened(&mut self, options: &mut Options) -> Step {
        let Checked { without, identity, .. } = &self.script.checked;
        self.script.way = Mine::of(options).way(identity.as_ref());
        self.screen = match *without {
            Some(without) => {
                // It is said once.
                Screen::LayoutGone { name: core::mem::take(&mut options.layout), without }
            }
            None => self.page(),
        };
        Change::Opened.into()
    }

    /// How it ended is on the way to the screen since before.
    fn ended(&mut self, code: Option<ProblemCode>) -> Step {
        let line = self.going.as_ref().map_or(0, |going| going.state.line);
        let end = self.going.as_mut().and_then(|going| going.end.take());
        match (end, code) {
            (Some(End::Done), _) | (None, None) => {
                self.screen = Screen::Done;
                Change::Opened.into()
            }
            (Some(End::Trouble(trouble)), _) => {
                self.screen = Screen::Trouble { by: Some(trouble) };
                Change::Opened.into()
            }
            (Some(End::InUse(_)), _) if self.script.is_asked => self.lose(Lost::InUse),
            (Some(End::InUse(by)), _) => {
                self.screen = Screen::Taken { by, selected: 0 };
                Change::Opened.into()
            }
            (Some(End::Lost), _) => self.lose(Lost::Computer),
            (Some(End::Unreadable), _) if line > 0 => self.lose(Lost::Card),
            (Some(End::NotStarted), _) => self.lose(Lost::Radio),
            (Some(End::NobodyCame), _)
                if self.going.as_ref().is_some_and(|going| going.order.begins != Begins::Start) =>
            {
                self.pause()
            }
            (Some(End::NobodyCame), _) => self.close(),
            (Some(End::Changed), _) => {
                if let Some(going) = &mut self.going {
                    going.is_changed = true;
                }
                self.pause()
            }
            (None, Some(ProblemCode::Invalid)) if self.script.has_news() && self.script.checked.lines > 0 => {
                let first =
                    self.script.troubles().iter().find(|trouble| is_fault(trouble)).map_or(0, |first| first.line);
                self.going.iter_mut().for_each(|going| going.state.line = first);
                self.screen = Screen::Trouble { by: None };
                Change::Opened.into()
            }
            (None, Some(ProblemCode::Invalid)) => self.lose(Lost::Layout),
            (Some(End::Unreadable), _) | (None, Some(_)) => self.lose(Lost::File),
        }
    }

    fn choose(&mut self, choosing: Choosing) -> Step {
        self.screen = Screen::Choosing(choosing);
        Change::Opened.into()
    }

    /// What came of the options, whose screens are the same wherever they were opened.
    fn chose(&mut self, reached: Reached) -> Step {
        match reached {
            Reached::Here(change) => change.into(),
            Reached::Go(route) => Step::Go(route),
            Reached::Out => match self.has_list {
                true => {
                    self.screen = Screen::Start { selected: self.rows() - 1 };
                    Change::Returned.into()
                }
                false => Step::Leave,
            },
            // Another keyboard is another check.
            Reached::Script(layout) => {
                if let Some(layout) = layout {
                    self.script.keys.by_hand = layout;
                    self.screen = Screen::Opening;
                    return Change::Opened.into();
                }
                self.screen = self.page();
                Change::Returned.into()
            }
        }
    }

    fn pick() -> Step {
        let files = Kinds::new(Self::CARD.files).unwrap_or_default();
        let pick = Pick { title: Title::Ours(WHICH.into()), files, takes_folder: false, folder: Line::of(FOLDER) };
        Step::Go(Route::Errand(Errand::Pick(pick)))
    }

    fn open_paused(&mut self) -> Step {
        self.screen = Screen::Paused;
        Change::Opened.into()
    }
}

/// With the keyboard that the script says, or the usual one.
fn usual(options: &Options) -> Keys {
    Keys { by_hand: LayoutName::default(), usual: options.layout.clone() }
}

/// Whether it is a script that types, by where it is. The same end is that of any text.
fn is_script(path: &str) -> bool {
    path.strip_prefix(FOLDER).is_some_and(|rest| rest.starts_with('/'))
}

impl Area for Badusb {
    const CARD: Card = Card {
        name: "badusb",
        title: TYPING,
        icon: Icon::Keyboard,
        is_in_menu: false,
        entries: &[Entry { name: "options", words: OPTIONS }, Entry { name: "layout", words: KEYBOARD }],
        files: &[".txt"],
        operations: &[Operation::BadusbCheck, Operation::BadusbType, Operation::BadusbLayouts],
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        self.screen = match to {
            To::Screen(At { entry: "", about: "", row }) => {
                self.has_list = true;
                Screen::Start { selected: within(row.unwrap_or(0), 2) }
            }
            To::Screen(At { entry: "options", row, .. }) => {
                let row = within(row.unwrap_or(0), Setting::all(around.options.by).len());
                Screen::Choosing(Choosing::options(row))
            }
            To::Screen(At { entry: "layout", .. }) => Screen::Choosing(Choosing::layouts(false)),
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) if is_script(path) => {
                self.script.what = What::File(Line::whole(path)?);
                self.script.keys = usual(around.options);
                Screen::Opening
            }
            // Its text is there before it runs.
            To::File(_) | To::Screen(_) | To::Use(_) | To::Errand(_) => return None,
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            // Also while it waits for the computer: that is the same work, which one yes let begin.
            Screen::Running => Says::Signal(Signal::Sending),
            Screen::Done => Says::Signal(Signal::Done),
            Screen::Lost(_) | Screen::LayoutGone { .. } | Screen::Trouble { by: Some(_) } => {
                Says::Signal(Signal::Failed)
            }
            Screen::Trouble { by: None } if self.script.is_asked => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match &self.screen {
            Screen::Stopped => Some(oxiflipper_ui::End::Screen(1000)),
            Screen::Done if self.script.is_asked => Some(oxiflipper_ui::End::Screen(1000)),
            Screen::Choosing(choosing) if choosing.is_marked() => Some(oxiflipper_ui::End::Mark(1000)),
            _ => None,
        };
        Nature {
            says,
            end,
            is_awaited: matches!(self.screen, Screen::Running),
            is_only_for_person: matches!(self.screen, Screen::Taken { selected: 1, .. }),
            is_meeting: matches!(self.screen, Screen::Running)
                && self.going.as_ref().is_some_and(|going| going.state.doing == Doing::AwaitsComputer),
            ..Nature::STILL
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        self.show_screen(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let is_right = touch == Touch::Press(Key::Right);
        let is_down = touch == Touch::Press(Key::Down);
        let rows = self.rows();
        let has_paused = self.paused().is_some();
        // What came up with a key goes with it.
        if !is_ok
            && !matches!((&self.screen, touch), (Screen::Choosing(_), _) | (_, Touch::Press(_) | Touch::Repeat(_)))
        {
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::Start { .. } if is_back => Step::Leave,
            Screen::Start { selected } if is_ok => match (*selected, has_paused) {
                (0, true) => self.open_paused(),
                (1, true) => {
                    self.screen = Screen::Another;
                    Change::Opened.into()
                }
                (0, false) => Self::pick(),
                _ => self.choose(Choosing::options(0)),
            },
            Screen::Start { selected } => {
                *selected = step(*selected, rows, touch);
                Change::Moved.into()
            }
            Screen::Another if is_ok => {
                (self.going, self.screen) = (None, Screen::Start { selected: 0 });
                Change::Returned.into()
            }
            Screen::Another if is_back => {
                self.screen = Screen::Start { selected: 1 };
                Change::Returned.into()
            }
            Screen::Opening | Screen::Script | Screen::Trouble { by: None } if is_back => self.leave(),
            Screen::Script | Screen::Trouble { by: None } if is_ok => self.run(around.options),
            Screen::Script => {
                self.script.scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::Trouble { by } if is_down && self.script.checked.count > 0 => {
                self.screen = Screen::Troubles { scroll: Scroll::down(0), by: *by };
                Change::Opened.into()
            }
            Screen::Trouble { .. } if is_ok || is_back => self.close(),
            Screen::Troubles { .. } if is_ok => self.choose(Choosing::layouts(true)),
            Screen::Troubles { by, .. } if is_back => {
                self.screen = Screen::Trouble { by: *by };
                Change::Returned.into()
            }
            Screen::Troubles { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::LayoutGone { .. } if is_ok => {
                self.screen = self.page();
                Change::Opened.into()
            }
            Screen::LayoutGone { .. } if is_back => self.leave(),
            Screen::LayoutGone { .. } if is_right => self.choose(Choosing::layouts(true)),
            Screen::Taken { selected: 1, .. } if is_ok => {
                let Some(going) = &mut self.going else { return self.close() };
                (going.order.takes_over, going.order.turn) = (true, going.order.turn.wrapping_add(1));
                going.state.doing = Doing::Starts;
                self.screen = Screen::Running;
                Change::Opened.into()
            }
            Screen::Taken { .. } if is_ok || is_back => {
                // One that was paused still is.
                match self.going.as_ref().is_some_and(|going| going.order.begins != Begins::Start) {
                    true => {
                        self.screen = Screen::Paused;
                        Change::Returned.into()
                    }
                    false => self.close(),
                }
            }
            Screen::Taken { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Screen::Running => self.touch_running(is_ok, is_right, around),
            Screen::Paused if is_ok => self.end_it(),
            Screen::Paused if is_right => match &self.going {
                Some(Going { is_changed: false, .. }) => self.go_on(Begins::Pause),
                _ => Change::Stay.into(),
            },
            Screen::Paused if is_back => {
                // It waits in the list, also when the person came from somewhere else.
                self.has_list = true;
                self.leave()
            }
            Screen::Stopped if matches!(touch, Touch::Press(_)) => self.close(),
            Screen::Done | Screen::Lost(_) if is_ok || is_back => self.close(),
            Screen::Choosing(choosing) => {
                let reached = choosing.touch(touch, is_ok, around);
                self.chose(reached)
            }
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Stopped | Screen::Done => self.close(),
            Screen::Choosing(choosing) => {
                choosing.unmark();
                Change::Moved.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Opening => self.leave(),
            // There is no more of it.
            Screen::Script => {
                self.script.checked.size = u32::try_from(self.script.part.end()).unwrap_or(u32::MAX);
                Change::Stay.into()
            }
            Screen::Choosing(choosing) => {
                choosing.stop();
                Change::Stay.into()
            }
            Screen::Running if self.script.is_asked => self.end_it(),
            Screen::Running => {
                match &self.going {
                    Some(Going {
                        order, state: State { doing: Doing::AwaitsComputer | Doing::Starts, .. }, ..
                    }) if order.begins == Begins::Start => self.close(),
                    _ => self.pause(),
                }
            }
            _ => Change::Stay.into(),
        }
    }

    fn work(&self) -> Option<Work> {
        let Script { what, keys, part, scroll, .. } = &self.script;
        match &self.screen {
            Screen::Opening => Some(Work::Open { what: what.clone(), keys: keys.clone() }),
            Screen::Script => {
                let from = u32::try_from(part.wants(scroll.place(), self.script.size())?).ok()?;
                Some(Work::Read { what: what.clone(), from })
            }
            Screen::Running => Some(Work::Type(self.going.as_ref()?.order.clone())),
            Screen::Choosing(choosing) => choosing.work(),
            _ => None,
        }
    }

    fn begins(&mut self, work: &Work) {
        match work {
            Work::Open { .. } => (self.script.part, self.script.checked) = (Part::default(), Checked::default()),
            Work::Read { from, .. } => self.script.part.go_to(usize::try_from(*from).unwrap_or(0)),
            Work::Layouts => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.begins();
                }
            }
            Work::Type(Order { begins: Begins::Start, .. }) => self.script.checked.count = 0,
            Work::Shuffle | Work::Type(_) => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match told {
            Told::Found(found) => self.found_out(found, around),
            Told::Progress { done, .. } => {
                let Some(going) = &mut self.going else { return Change::Stay.into() };
                going.percent = u8::try_from(done / 10).unwrap_or(0).min(100);
                Change::Progress.into()
            }
            Told::Over(ending) => {
                let code = match ending {
                    Ending::Done => None,
                    Ending::Failed(code) => Some(code),
                    Ending::Stopped => return Change::Stay.into(),
                };
                if let (Work::Open { .. } | Work::Read { .. } | Work::Layouts, Some(code)) = (work, code)
                    && let Some(trouble) = CardTrouble::of(code)
                {
                    return Step::Card(trouble);
                }
                match (work, code) {
                    (Work::Open { .. }, None) => self.opened(around.options),
                    (Work::Open { .. }, Some(ProblemCode::Invalid)) => self.lose(Lost::Layout),
                    (Work::Open { .. } | Work::Read { .. }, Some(_)) => self.lose(Lost::File),
                    (Work::Read { .. }, None) => {
                        let part = &self.script.part;
                        if part.wants(self.script.scroll.place(), self.script.size()).is_some() {
                            // The file is shorter by now.
                            self.script.checked.size = u32::try_from(part.end()).unwrap_or(u32::MAX);
                        }
                        Change::Progress.into()
                    }
                    (Work::Layouts | Work::Shuffle, _) => {
                        if let Screen::Choosing(choosing) = &mut self.screen {
                            choosing.stop();
                        }
                        Change::Moved.into()
                    }
                    (Work::Type(_), code) => self.ended(code),
                }
            }
        }
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_, Options>) -> Step {
        match with {
            Returned::Answer(Answer::Path(path)) => {
                self.open_script(What::File(path.clone()), around.options);
                Change::Opened.into()
            }
            Returned::Left | Returned::Answer(_) => Change::Returned.into(),
            Returned::NotOpened(code) => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.did_not_open(code);
                } else {
                    self.screen =
                        Screen::Lost(if code == ProblemCode::TooManyOpen { Lost::TooMany } else { Lost::File });
                }
                Change::Opened.into()
            }
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = Spot::new("badusb");
        match (&self.screen, &self.script.what) {
            _ if self.going.is_some() => None,
            (Screen::Start { selected }, _) => Some(spot.on_row(*selected)),
            (Screen::Script | Screen::Trouble { by: None }, What::File(path)) if !self.has_list => {
                Some(spot.about(path.clone()))
            }
            (Screen::Choosing(choosing), _) if !self.has_list => {
                Some(Spot::new("badusb.options").on_row(choosing.row()?))
            }
            _ => None,
        }
    }

    /// A paused script goes on where it was.
    fn is_unsaved(&self) -> bool {
        self.paused().is_some() && !matches!(self.screen, Screen::Stopped | Screen::Done | Screen::Lost(_))
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        let keys = |name| {
            let by_hand = LayoutName::whole(name).ok_or(ProblemCode::Invalid)?;
            Ok(Keys { by_hand, ..usual(around.options) })
        };
        let text = |text| Line::whole(text).map(What::Text).ok_or(ProblemCode::TooLong);
        match request {
            Request::BadusbCheck(request) => {
                self.script.what = match request.path {
                    "" => text(request.text)?,
                    path if is_script(path) => What::File(Line::whole(path).ok_or(ProblemCode::NotFound)?),
                    _ => return Err(ProblemCode::NotFound),
                };
                self.script.keys = keys(request.layout)?;
                self.screen = Screen::Opening;
            }
            Request::BadusbType(request) => {
                self.script.what = text(request.text)?;
                self.script.keys = keys(request.layout)?;
                self.script.is_asked = true;
                self.start(Order {
                    what: self.script.what.clone(),
                    keys: self.script.keys.clone(),
                    way: match request.by {
                        BadusbTypeBy::Usual => None,
                        BadusbTypeBy::Cable => Some(Way::Cable),
                        BadusbTypeBy::Bluetooth => Some(Way::Bluetooth),
                    },
                    mine: Mine::of(around.options),
                    takes_over: false,
                    anyway: request.anyway,
                    begins: Begins::Start,
                    turn: 0,
                });
            }
            Request::BadusbLayouts => self.screen = Screen::Choosing(Choosing::layouts(false)),
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        if let Screen::Choosing(choosing) = &self.screen {
            return choosing.on_card().map_or(JobFound::Unknown, |on_card| {
                JobFound::BadusbLayouts(BadusbLayoutsResult { on_card: on_card.whole(), damaged: on_card.damaged() })
            });
        }
        if let Some(Going { state: State { line, seconds, .. }, .. }) = self.going {
            return JobFound::BadusbType(BadusbTypeResult { line, seconds });
        }
        let Script { checked, way, .. } = &self.script;
        JobFound::BadusbCheck(BadusbCheckResult {
            lines: checked.lines,
            seconds: u32::try_from(duration(checked.length, *way).div_ceil(1000)).unwrap_or(u32::MAX),
            can_finish: checked.can_finish,
            troubles: self.script.troubles(),
            count: checked.count,
            missing: checked.missing.all.as_str(),
            never_typed: checked.never.all.as_str(),
            shown_as: checked.shown_as(),
        })
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        show::scenes(give);
    }

    fn scenes_with(give: &mut dyn FnMut(&'static str, Self, Options)) {
        Choosing::scenes_with(&mut |words, choosing, options| {
            give(words, Self { screen: Screen::Choosing(choosing), ..Self::default() }, options);
        });
    }
}

impl Badusb {
    fn touch_running(&mut self, is_ok: bool, is_right: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let Some(going) = &mut self.going else { return self.close() };
        let is_first = going.order.begins == Begins::Start;
        match going.state.doing {
            Doing::AwaitsKey if is_ok => return self.go_on(Begins::Key),
            Doing::AwaitsComputer if is_right && is_first && !self.script.is_asked => {
                let way = self.script.way.other();
                (self.script.way, around.options.by) = (way, way);
                let order = Order { way: Some(way), turn: going.order.turn.wrapping_add(1), ..going.order.clone() };
                self.start(order);
                return Change::Moved.into();
            }
            Doing::AwaitsComputer | Doing::Starts => {}
            _ if self.script.is_asked => {}
            _ if is_ok => return self.end_it(),
            _ if is_right => return self.pause(),
            _ => {}
        }
        Change::Stay.into()
    }

    fn found_out(&mut self, found: Found, around: &mut Around<'_, '_, Options>) -> Step {
        match found {
            Found::Piece { at, bytes, length } => {
                let bytes = bytes.get(..length).unwrap_or_default();
                self.script.part.put(usize::try_from(at).unwrap_or(usize::MAX), bytes);
            }
            Found::Trouble(trouble) => {
                let at = usize::try_from(self.script.checked.count).unwrap_or(TROUBLES);
                if let Some(place) = self.script.troubles.get_mut(at) {
                    *place = trouble;
                    self.script.checked.count += 1;
                }
            }
            Found::Checked(checked) => {
                if let Some(Going { order: Order { way, mine, .. }, .. }) = &self.going {
                    self.script.way = way.unwrap_or_else(|| mine.way(checked.identity.as_ref()));
                }
                self.script.checked = checked;
            }
            Found::Layout { name, is_whole } => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.found(name.as_str(), is_whole);
                }
            }
            Found::Random(bytes) => {
                if let Screen::Choosing(choosing) = &mut self.screen {
                    choosing.shuffled(bytes, around.options);
                    return Change::Moved.into();
                }
            }
            Found::Called(name) => {
                if let Some(going) = &mut self.going {
                    going.called = Line::of(name.as_str());
                    return Change::Progress.into();
                }
            }
            Found::State(state) => {
                if let Some(going) = &mut self.going {
                    let is_new = going.state.doing != state.doing;
                    going.state = state;
                    let wants_person = is_new && state.doing == Doing::AwaitsKey;
                    return if wants_person { Change::Heard(Signal::Attention) } else { Change::Progress }.into();
                }
            }
            Found::Ended(end) => {
                if let Some(going) = &mut self.going {
                    going.end = Some(end);
                }
            }
        }
        Change::Stay.into()
    }
}
