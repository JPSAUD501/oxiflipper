// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of a script shows.

use oxiflipper_badusb::Length;
use oxiflipper_design::{
    Act, Action, Content, Detail, Details, Fact, Icon, Label, Line, List, Message, Name, Page, Picture, Progress,
    Question, Row, Scroll, Text, Turn, View,
};
use oxiflipper_hid::{Name as Called, UsbIdentity};
use oxiflipper_protocol::oxi::{BadusbTrouble, BadusbTroubleKind as Kind};
use oxiflipper_ui::{
    Both, Language, Shared, Shown, Sight, Take,
    words::{card, common},
};

use crate::{
    Badusb, First, Going, Lost, Options, REPAIR, Screen, Script, Wrong,
    chosen::Choosing,
    keyboards::{LayoutName, called, is_ours},
    options::{Mine, Way},
    words::*,
    work::{Begins, Checked, Doing, Folders, Gone, Keys, Letters, Order, State, TROUBLES, What, Without, is_fault},
};

impl Script {
    /// Its name, or what we call one that has none.
    pub(crate) fn title(&self, language: Language) -> &str {
        match &self.what {
            What::File(path) => path.as_str().rsplit('/').next().unwrap_or_default(),
            What::Text(_) => SCRIPT.of(language),
        }
    }
}

const fn icon(way: Way) -> Icon {
    match way {
        Way::Cable => Icon::Usb,
        Way::Bluetooth => Icon::Bluetooth,
    }
}

/// What there is one of, and what the scripts of all programs want.
const fn shared(way: Way) -> Shared {
    match way {
        Way::Cable => Shared::Cable,
        Way::Bluetooth => Shared::Bluetooth,
    }
}

const fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

impl Badusb {
    /// What is of the first part.
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title = self.script.title(language);
        let view = |message| View::new(Name(title), Content::Message(message));
        let close = Some(Action::press(sight.say(CLOSE)));
        let warning = Picture::Icon(Icon::Warning);
        match &self.screen {
            Screen::Start { selected } => self.show_start(*selected, to, sight),
            Screen::Another => {
                let message = message(warning, sight.say(ANOTHER_WAITS), sight.say(IT_ENDS_FIRST));
                let action = Some(Action::press(sight.say(END_IT)).commits());
                to.view("paused.other", &View { action, ..view(message) });
            }
            Screen::Old { selected } => {
                let answers = [Action::press(sight.say(LEAVE_IT)), Action::press(sight.say(MOVE_IT)).commits()];
                let question = Question {
                    icon: Icon::Folder,
                    thing: Name("badkb"),
                    words: sight.say(OLD_ONES),
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("old", &View::new(sight.say(MOVE_THEM), Content::Question(question)));
            }
            Screen::Moving => {
                let view = View::new(Name("badkb"), Content::Loading(sight.say(MOVING)));
                to.view("old.moving", &View { back: Some(sight.say(common::STOP)), ..view });
            }
            Screen::Moved { renamed } => {
                let body = if *renamed > 0 { GOT_NUMBER } else { ALL_IN_BADUSB };
                let message = message(Picture::Icon(Icon::Folder), sight.say(MOVED), sight.say(body));
                let action = close.filter(|_| *renamed > 0);
                to.view("old.moved", &View { action, ..View::new(Name("badkb"), Content::Message(message)) });
            }
            Screen::NoneYet => {
                let (body, action) = match sight.has(REPAIR) {
                    true => (sight.say(HAS_EXAMPLES), Some(Action::press(sight.say(PUT_BACK)))),
                    false => ("", close),
                };
                let message = message(Picture::Icon(Icon::Keyboard), sight.say(NONE_YET), body);
                to.view("none", &View { action, ..View::new(sight.say(SCRIPTS), Content::Message(message)) });
            }
            Screen::Assigning(_) => {
                to.view("saving", &View::new(Name(title), Content::Loading(sight.say(SAVING))));
            }
            Screen::Lost(lost) => self.show_lost(*lost, to, sight),
            Screen::Choosing(choosing) => choosing.show(to, sight),
            // The other part has them.
            _ => {}
        }
    }

    pub(crate) fn show_script(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title = self.script.title(language);
        let view = |message| View::new(Name(title), Content::Message(message));
        let close = Some(Action::press(sight.say(CLOSE)));
        let is_own = !self.script.is_asked;
        let run = |words| Some(Action::press(sight.say(words)).sends().commits());
        let warning = Picture::Icon(Icon::Warning);
        let other_keyboard = is_own.then_some(Action::press(sight.say(KEYBOARD)));
        match &self.screen {
            Screen::Opening => {
                to.view("opening", &View::new(Name(title), Content::Loading(sight.say(common::OPENING))));
            }
            Screen::LayoutGone(Gone { name, why, .. }) => {
                let file = Line::from_format(format_args!("{}.kl", name.as_str()));
                let heading = match why {
                    Without::NotThere => NOT_THERE,
                    Without::Damaged => DAMAGED,
                };
                let now = used_now(called(self.script.checked.layout.as_str(), language), language);
                let message = message(warning, sight.say(heading), now.as_str());
                let action = Some(Action::press(sight.say(GOT_IT)));
                let right = Some(Action::press(sight.say(KEYBOARD)));
                let view = View::new(Name(file.as_str()), Content::Message(message));
                to.view("layout.gone", &View { action, right, ..view });
            }
            Screen::Script => {
                let Script { checked, way, part, scroll, .. } = &self.script;
                let keyboard = called(checked.layout.as_str(), language);
                let mut notes = types_with(keyboard, *way, language);
                if !checked.shown_as().is_empty() {
                    notes = Line::from_format(format_args!(
                        "{}\n{}",
                        notes.as_str(),
                        shown_as(checked.shown_as(), language).as_str()
                    ));
                }
                let after = self.script.size().saturating_sub(part.end());
                let page =
                    Page { notes: notes.as_str(), before: part.before(), after, ..Page::new(part.text(), scroll) };
                to.view("script", &View { action: run(RUN), ..View::new(Name(title), Content::Page(page)) });
            }
            Screen::Trouble { by } => {
                let (heading, body) = self.script.trouble(*by, language);
                let message = message(warning, heading.as_str(), body.as_str());
                let lacks_letters = by.is_none() && self.script.lacks_letters();
                let action = match by {
                    // Nothing is in it to run.
                    None if self.script.checked.lines > 0 => run(if lacks_letters { RUN } else { RUN_ANYWAY }),
                    _ => close,
                };
                let more = if lacks_letters { LINES } else { common::DETAILS };
                let more = (self.script.checked.count > 0).then_some(sight.say(more));
                let right = (lacks_letters && is_own).then_some(Action::press(sight.say(OTHER)));
                to.view("trouble", &View { action, more, right, ..view(message) });
            }
            Screen::Troubles { selected, .. } => self.show_troubles(*selected, to, sight),
            Screen::Place { selected, scroll, .. } => {
                let Some(found) = self.script.troubles().get(*selected) else { return };
                let number = line(found.line, language);
                let what = trouble(found.kind, letter(found), language);
                let facts = [
                    Fact::new(sight.say(WHAT_IS_WRONG), what.as_str()),
                    Fact::new(number.as_str(), self.script.part.line(self.place())),
                ];
                let details = Details { facts: &facts, scroll };
                to.view("trouble.line", &View::new(Name(title), Content::Details(details)));
            }
            Screen::Taken { by, selected } => {
                let take = Take { by: by.as_str(), selected: *selected, sends: true };
                shared(self.script.way).ask("taken", take, to, language);
            }
            Screen::Running => {
                if let Some(going) = &self.going {
                    self.show_running(going, to, sight);
                }
            }
            Screen::Paused => {
                let Some(Going { state, percent, is_changed, .. }) = &self.going else { return };
                let is_by_cable = self.script.way == Way::Cable;
                let lacks_cable = is_by_cable && sight.condition().is_some_and(|condition| !condition.has_cable);
                let body = match state.doing {
                    _ if *is_changed => Line::of(sight.say(CHANGED)),
                    _ if lacks_cable => Line::of(sight.say(PLUG_IN)),
                    Doing::Waits(seconds) => seconds_left(seconds, language),
                    _ => line_of(state.line, self.script.checked.lines, language),
                };
                let message = Message {
                    progress: Some(Progress::Paused(*percent)),
                    ..message(Picture::Icon(Icon::Keyboard), sight.say(PAUSED), body.as_str())
                };
                let action = Some(Action::press(sight.say(END)).commits());
                let right = run(GO_ON).filter(|_| !is_changed);
                to.view("paused", &View { action, right, ..view(message) });
            }
            Screen::Stopped => {
                let body = at_line_of(self.line(), self.script.checked.lines, language);
                let message = message(Picture::Icon(Icon::Keyboard), sight.say(STOPPED), body.as_str());
                to.view("stopped", &View { action: close.filter(|_| is_own), right: other_keyboard, ..view(message) });
            }
            Screen::Done => {
                let seconds = self.going.as_ref().map_or(0, |going| going.state.seconds);
                let body = typed(self.script.checked.lines, seconds, language);
                let message = message(Picture::Act(Act::Cheers), sight.say(FINISHED), body.as_str());
                let action = Some(Action::press(sight.say(CLOSE)).commits());
                to.view("done", &View { action, right: other_keyboard, ..view(message) });
            }
            Screen::Lost(lost) => self.show_lost(*lost, to, sight),
            // The first part has them.
            _ => {}
        }
    }

    fn show_lost(&self, lost: Lost, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title = self.script.title(language);
        let is_own = !self.script.is_asked;
        let warning = Picture::Icon(Icon::Warning);
        let line = stopped_at(self.line(), language);
        let (heading, body) = match lost {
            Lost::Computer => (CONNECTION_LOST, line.as_str()),
            Lost::Card => (card::GONE, line.as_str()),
            Lost::File | Lost::NotOpened { is_full: false } => (common::DOES_NOT_OPEN, sight.say(CHECK_CARD)),
            Lost::NotOpened { is_full: true } => (common::TOO_MANY, sight.say(common::GO_BACK_A_FEW)),
            Lost::Radio => (NO_BLUETOOTH, sight.say(TRY_AGAIN)),
            Lost::Layout if is_own => (NO_KEYBOARD, sight.say(CHOOSE_ANOTHER)),
            Lost::Layout => (NO_KEYBOARD, sight.say(NOT_THERE)),
            Lost::InUse => (shared(self.script.way).is_in_use(), sight.say(STOP_IT_FIRST)),
            Lost::NotMoved => (NOT_MOVED, sight.say(REST_IN_BADKB)),
            Lost::LongPath => (NOT_SAVED, sight.say(NAME_TOO_LONG)),
            Lost::NotSaved => (NOT_SAVED, sight.say(CHECK_CARD)),
        };
        let message = message(warning, sight.say(heading), body);
        let title = if lost == Lost::NotMoved { "badkb" } else { title };
        let action = Action::press(sight.say(if is_own && lost == Lost::Layout { CHOOSE } else { CLOSE }));
        to.view("lost", &View { action: Some(action), ..View::new(Name(title), Content::Message(message)) });
    }

    fn line(&self) -> u32 {
        self.going.as_ref().map_or(0, |going| going.state.line)
    }

    fn show_start(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let open = Action::press(sight.say(common::OPEN));
        // Upright the value has a line of its own.
        let paused = self.paused().map(|going| match sight.settings.turn {
            Turn::Portrait => Line::from_format(format_args!("{}, {}%", sight.say(PAUSED), going.percent)),
            Turn::Landscape | Turn::LeftHanded => Line::of(sight.say(PAUSED)),
        });
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.row(at, sight.options) {
            First::Paused => {
                let title = self.script.title(sight.language());
                let detail = Detail::Text(paused.as_ref().map_or("", Line::as_str).into());
                show(Row::new(Name(title), open).detail(detail));
            }
            First::Last => {
                let name = sight.options.last.as_str().rsplit('/').next().unwrap_or_default();
                show(Row::new(Name(name), open).detail(Detail::Text(sight.say(LAST).into())));
            }
            First::Scripts => show(Row::new(sight.say(SCRIPTS), open)),
            First::Old => show(Row::new(Name("badkb"), open)),
            First::Options => show(Row::new(sight.say(OPTIONS), open)),
        };
        let list = List { count: self.rows(sight.options).count(), selected, row: &row, empty: None };
        to.view("", &View::new(sight.say(BADUSB), Content::List(list)));
    }

    fn show_troubles(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let script = &self.script;
        let open = Action::press(sight.say(common::OPEN));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match script.wrongs().nth(at) {
            Some(Wrong::Keyboard) => {
                let layout = script.checked.layout.as_str();
                let name = called(layout, language);
                let name = if is_ours(layout) { name.into() } else { Name(name).into() };
                show(Row::new(sight.say(KEYBOARD), open).detail(Detail::Text(name)));
            }
            Some(Wrong::Place(at)) => {
                let Some(found) = script.troubles().get(at) else { return };
                let (number, what) = (line(found.line, language), short(found.kind, letter(found), language));
                show(Row::new(number.as_str(), open).detail(Detail::Text(what.as_str().into())));
            }
            Some(Wrong::More) | None => show(Row::fact(more(script.unlisted(), language).as_str(), "")),
        };
        let list = List { count: script.wrongs().count(), selected, row: &row, empty: None };
        to.view("trouble.list", &View::new(Name(script.title(language)), Content::List(list)));
    }

    fn show_running(&self, going: &Going, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title: Label<'_> = Name(self.script.title(language)).into();
        let Going { order, state, percent, called, .. } = going;
        let (way, is_asked) = (self.script.way, self.script.is_asked);
        let is_first = order.begins == Begins::Start;
        let back = match state.doing {
            _ if is_asked => common::STOP,
            Doing::AwaitsComputer | Doing::Starts if is_first => CANCEL,
            _ => PAUSE,
        };
        let back = Some(sight.say(back));
        let nears = Picture::Receiving(icon(way));
        match state.doing {
            Doing::AwaitsComputer => {
                let message = match way {
                    Way::Cable => message(nears, sight.say(PLUG_IN), sight.say(AS_SOON_AS)),
                    // The name is what the person looks for over there.
                    Way::Bluetooth => message(nears, called.as_str(), sight.say(common::CHOOSE_IN_BLUETOOTH)),
                };
                let right = Action::press(way.other().words_of(language)).sends();
                let right = (is_first && !is_asked).then_some(right);
                to.view("waiting", &View { back, right, ..View::new(title, Content::Message(message)) });
            }
            Doing::Starts => {
                let message = message(nears, sight.say(STARTING), sight.say(DO_NOT_TOUCH));
                to.view("waiting", &View { back, ..View::new(title, Content::Message(message)) });
            }
            Doing::Types | Doing::Waits(_) | Doing::AwaitsKey => {
                let (heading, body) = match state.doing {
                    Doing::Waits(seconds) => (Line::of(sight.say(IT_WAITS)), seconds_left(seconds, language)),
                    Doing::AwaitsKey => (Line::of(sight.say(YOUR_TURN)), Line::of(sight.say(PRESS_OK))),
                    _ => {
                        let left = self.script.seconds_left(state.seconds);
                        let body = on_the_way(state.line, self.script.checked.lines, left, language);
                        (Line::of(sight.say(IT_TYPES)), body)
                    }
                };
                let message = Message {
                    progress: Some(Progress::Known(*percent)),
                    ..message(Picture::Emitting(Icon::Keyboard), heading.as_str(), body.as_str())
                };
                let action = match state.doing {
                    Doing::AwaitsKey => Some(Action::press(sight.say(GO_ON)).sends().commits()),
                    _ => (!is_asked).then_some(Action::press(sight.say(END))),
                };
                let right = (!is_asked).then_some(Action::press(sight.say(PAUSE)));
                to.view("running", &View { action, back, right, ..View::new(title, Content::Message(message)) });
            }
        }
    }
}

impl Script {
    /// The one thing that the person has to know, in a heading and a sentence.
    fn trouble(&self, by: Option<BadusbTrouble>, language: Language) -> (Line, Line) {
        let words = |heading: Both, body: Line| (Line::of(heading.of(language)), body);
        let Checked { lines, missing, never, .. } = &self.checked;
        let first = by.or_else(|| self.troubles().iter().copied().find(is_fault));
        match first {
            Some(found) => {
                let body = trouble(found.kind, letter(&found), language);
                (stops_at(found.line, by.is_some(), language), Line::of(body.as_str()))
            }
            None if *lines == 0 => words(NOTHING_IN_IT, Line::of(WRITE_IT.of(language))),
            None if missing.lines > 0 => {
                let keyboard = called(self.checked.layout.as_str(), language);
                (are_missing(missing, language), not_on(keyboard, missing, language))
            }
            None => words(LEFT_OUT, letters_in(never, language)),
        }
    }
}

fn letter(trouble: &BadusbTrouble) -> Option<char> {
    char::from_u32(trouble.letter)
}

const TEXT: &str = "REM Hello\nGUI r\nDELAY 500\nSTRINGLN notepad\nDELAY 700\nSTRING Hello, world\nENTER\n";

pub fn scenes(give: &mut dyn FnMut(&'static str, Badusb)) {
    let trouble = |line, kind, letter: char| BadusbTrouble {
        line,
        offset: 0,
        kind,
        letter: if letter == '\0' { 0 } else { letter.into() },
    };
    let script = || {
        let mut script = Script::new(What::File(Line::of("/ext/badusb/demo.txt")), Keys::default());
        script.part.put(0, TEXT.as_bytes());
        let size = u32::try_from(TEXT.len()).unwrap_or(0);
        let length = Length { waits_ms: 180_000, strokes: 0 };
        script.checked = Checked { size, lines: 30, length, can_finish: true, ..Checked::default() };
        script
    };
    let with = |screen, change: &dyn Fn(&mut Script)| {
        let mut script = script();
        change(&mut script);
        Badusb { screen, script, ..Badusb::default() }
    };
    let nothing = |_: &mut Script| {};
    let going = |screen, begins, doing, percent, change: &dyn Fn(&mut Going, &mut Script)| {
        let mut area = with(screen, &nothing);
        area.start(Order {
            what: area.script.what.clone(),
            keys: Keys::default(),
            way: None,
            mine: Mine::of(&Options::default()),
            takes_over: false,
            anyway: true,
            begins,
            turn: 0,
        });
        if let Some(going) = &mut area.going {
            going.state = State { line: 12, seconds: 90, doing };
            going.percent = percent;
            change(going, &mut area.script);
        }
        area
    };
    let same = |_: &mut Going, _: &mut Script| {};
    let running = |doing| going(Screen::Running, Begins::Start, doing, 40, &same);
    // What is not typed any more is on another screen.
    let over = |screen, doing| Badusb { screen, ..running(doing) };

    give("", Badusb { screen: Screen::Start { selected: 0 }, has_list: true, ..Badusb::default() });
    give("paused", Badusb { screen: Screen::Start { selected: 0 }, has_list: true, ..running(Doing::Types) });
    give("", Badusb { screen: Screen::Another, has_list: true, ..running(Doing::Types) });
    let folders = Folders { has_scripts: true, has_old: true };
    let old = Badusb { screen: Screen::Start { selected: 1 }, has_list: true, folders, ..Badusb::default() };
    give("old", Badusb { is_looked: true, ..old });
    give("", with(Screen::Old { selected: 0 }, &nothing));
    give("move", with(Screen::Old { selected: 1 }, &nothing));
    give("", with(Screen::Moving, &nothing));
    give("", with(Screen::Moved { renamed: 0 }, &nothing));
    give("renamed", with(Screen::Moved { renamed: 2 }, &nothing));
    give("", with(Screen::NoneYet, &nothing));
    give("", with(Screen::Opening, &nothing));
    give("", with(Screen::Assigning(LayoutName::of("pt-BR")), &nothing));

    give("", with(Screen::Script, &nothing));
    give(
        "other-name",
        with(Screen::Script, &|script| {
            let (manufacturer, name) = (Called::new("Acme"), Called::new("Acme Keyboard"));
            let usb = UsbIdentity { manufacturer, name, ..UsbIdentity::default() };
            script.checked.identity = Some(oxiflipper_badusb::Identity::Usb(usb));
            script.checked.layout = LayoutName::of("pt-BR");
        }),
    );
    let unknown = trouble(12, Kind::Unknown, '\0');
    let stops = |script: &mut Script| {
        (script.checked.can_finish, script.checked.count) = (false, 1);
        script.add(unknown);
    };
    give("", with(Screen::Trouble { by: None }, &stops));
    let lacks = |script: &mut Script| {
        script.checked.missing = Letters { all: Text::of("~^"), lines: 4 };
        script.checked.count = 62;
        for (line, letter) in (3..).zip("~^".chars().cycle()).take(TROUBLES) {
            script.add(trouble(line, Kind::NotTyped, letter));
        }
    };
    give("letters", with(Screen::Trouble { by: None }, &lacks));
    let leaves_out = |script: &mut Script| {
        script.checked.never = Letters { all: Text::of("çãé"), lines: 4 };
        script.checked.count = 4;
        (3..).zip("çãéç".chars()).for_each(|(line, letter)| script.add(trouble(line, Kind::NotTyped, letter)));
    };
    give("left-out", with(Screen::Trouble { by: None }, &leaves_out));
    give("empty", with(Screen::Trouble { by: None }, &|script| script.checked = Checked::default()));
    let stopped = Badusb {
        screen: Screen::Trouble { by: Some(unknown) },
        ..going(Screen::Running, Begins::Start, Doing::Types, 40, &|_, script| stops(script))
    };
    give("while-typing", stopped);
    let list = |selected| Screen::Troubles { selected, by: None };
    let all = [
        Kind::Unknown,
        Kind::LineTooLong,
        Kind::MissingValue,
        Kind::NotANumber,
        Kind::NumberTooBig,
        Kind::NoKey,
        Kind::TooManyKeys,
        Kind::MoreText,
        Kind::NothingToType,
        Kind::NotTyped,
        Kind::SpacesAtEnd,
        Kind::NotHeld,
        Kind::NothingToRepeat,
        Kind::IdentityTooLate,
        Kind::IdentityNotUnderstood,
        Kind::NameCut,
    ];
    let each = |script: &mut Script| {
        (1..).zip(all).for_each(|(line, kind)| script.add(trouble(line, kind, 'ç')));
        script.checked.count = 16;
    };
    for (words, selected) in [("", 0), ("middle", 6), ("end", 15)] {
        give(words, with(list(selected), &each));
    }
    give("letters", with(list(0), &lacks));
    give("more", with(list(TROUBLES), &lacks));
    let place = || Screen::Place { selected: 0, by: None, scroll: Scroll::down(0) };
    let types = |script: &mut Script| {
        let offset = TEXT.find("STRINGLN").and_then(|at| u32::try_from(at).ok()).unwrap_or(0);
        script.checked.count = 1;
        script.add(BadusbTrouble { offset, ..trouble(4, Kind::SpacesAtEnd, '\0') });
    };
    give("", with(place(), &types));
    for (words, why, is_own) in [("", Without::NotThere, false), ("damaged", Without::Damaged, true)] {
        let gone = Gone { name: LayoutName::of("meu teclado"), is_own, why };
        let has_other = |script: &mut Script| {
            script.checked.layout = LayoutName::of(if is_own { "pt-BR" } else { "en-US" });
        };
        give(words, with(Screen::LayoutGone(gone), &has_other));
    }

    let taken = |selected| Screen::Taken { by: Text::of("oxi on desk"), selected };
    give("", over(taken(0), Doing::Starts));
    give("use", over(taken(1), Doing::Starts));
    give("", running(Doing::AwaitsComputer));
    let by_bluetooth = |going: &mut Going, script: &mut Script| {
        (script.way, going.called) = (Way::Bluetooth, Line::of("Keyboard Abcde"));
    };
    give("bluetooth", going(Screen::Running, Begins::Start, Doing::AwaitsComputer, 0, &by_bluetooth));
    give("again", going(Screen::Running, Begins::Pause, Doing::AwaitsComputer, 40, &same));
    give("starts", running(Doing::Starts));
    give("", running(Doing::Types));
    let long = |going: &mut Going, script: &mut Script| {
        (going.state.seconds, going.state.line, script.checked.lines) = (3750, 1234, 5678);
        script.checked.length.waits_ms = 9_000_000;
    };
    give("long", going(Screen::Running, Begins::Start, Doing::Types, 40, &long));
    // A script that waits for the person somewhere has no time.
    let unknown_length = |_: &mut Going, script: &mut Script| script.checked.awaits_person = true;
    give("no-time", going(Screen::Running, Begins::Start, Doing::Types, 40, &unknown_length));
    give("wait", running(Doing::Waits(12)));
    give("key", running(Doing::AwaitsKey));
    // No cable is in the one of the pictures.
    give("cable", over(Screen::Paused, Doing::Types));
    let without_cable = |_: &mut Going, script: &mut Script| script.way = Way::Bluetooth;
    for (words, doing) in [("", Doing::Types), ("wait", Doing::Waits(12))] {
        let paused = going(Screen::Running, Begins::Start, doing, 40, &without_cable);
        give(words, Badusb { screen: Screen::Paused, ..paused });
    }
    let mut changed = over(Screen::Paused, Doing::Types);
    changed.going.iter_mut().for_each(|going| going.is_changed = true);
    give("changed", changed);
    give("", over(Screen::Stopped, Doing::Types));
    give("", over(Screen::Done, Doing::Types));
    for (words, lost) in [
        ("", Lost::Computer),
        ("card", Lost::Card),
        ("file", Lost::File),
        ("too-many", Lost::NotOpened { is_full: true }),
        ("radio", Lost::Radio),
        ("layout", Lost::Layout),
        ("in-use", Lost::InUse),
        ("not-moved", Lost::NotMoved),
        ("long-path", Lost::LongPath),
        ("not-saved", Lost::NotSaved),
    ] {
        give(words, over(Screen::Lost(lost), Doing::Types));
    }

    Choosing::scenes(&mut |words, choosing| {
        give(words, Badusb { screen: Screen::Choosing(choosing), ..Badusb::default() });
    });
}
