// SPDX-License-Identifier: GPL-3.0-only

//! What each screen of a script shows.

use core::array;

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Label, Line, List, Message, Name, Page, Picture, Progress, Question,
    Row, Scroll, Text, View,
};
use oxiflipper_hid::{Name as Called, UsbIdentity};
use oxiflipper_protocol::oxi::{BadusbTrouble, BadusbTroubleKind as Kind};
use oxiflipper_ui::{
    Both, Language, Shown, Sight,
    words::{card, common},
};

use crate::{
    Badusb, Going, Lost, Options, Screen, Script,
    chosen::Choosing,
    keyboards::{LayoutName, called},
    options::{Mine, Way},
    words::*,
    work::{Begins, Checked, Doing, Keys, Letters, Order, State, TROUBLES, What, Without, is_fault},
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

const fn message<'a>(picture: Picture<'a>, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture, heading, body, progress: None }
}

impl Badusb {
    pub(crate) fn show_screen(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title = self.script.title(language);
        let view = |message| View::new(Name(title), Content::Message(message));
        let close = Some(Action::press(sight.say(CLOSE)));
        let run = |words| Some(Action::press(sight.say(words)).sends().commits());
        let warning = Picture::Icon(Icon::Warning);
        match &self.screen {
            Screen::Start { selected } => self.show_start(*selected, to, sight),
            Screen::Another => {
                let message = message(warning, sight.say(ANOTHER_WAITS), sight.say(IT_ENDS_FIRST));
                let action = Some(Action::press(sight.say(END_IT)).commits());
                to.view("paused.other", &View { action, ..view(message) });
            }
            Screen::Opening => {
                to.view("opening", &View::new(Name(title), Content::Loading(sight.say(common::OPENING))));
            }
            Screen::LayoutGone { name, without } => {
                let file = Line::from_format(format_args!("{}.kl", name.as_str()));
                let heading = match without {
                    Without::NotThere => NOT_THERE,
                    Without::Damaged => DAMAGED,
                };
                let message = message(warning, sight.say(heading), sight.say(US_NOW));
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
                let action = match by {
                    Some(_) => close,
                    None => run(RUN_ANYWAY).filter(|_| self.script.checked.lines > 0),
                };
                let more = (self.script.checked.count > 0).then_some(sight.say(common::DETAILS));
                to.view("trouble", &View { action, more, ..view(message) });
            }
            Screen::Troubles { scroll, .. } => self.show_troubles(scroll, to, sight),
            Screen::Taken { by, selected } => {
                let answers = [Action::press(sight.say(common::KEEP)), Action::press(sight.say(USE_HERE)).sends()];
                let question = Question {
                    icon: icon(self.script.way),
                    thing: Name(by.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("taken", &View::new(sight.say(IN_USE), Content::Question(question)));
            }
            Screen::Running => {
                if let Some(going) = &self.going {
                    self.show_running(going, to, sight);
                }
            }
            Screen::Paused => {
                let Some(Going { state, percent, is_changed, .. }) = &self.going else { return };
                let body = match state.doing {
                    _ if *is_changed => Line::of(sight.say(CHANGED)),
                    Doing::Waits(seconds) => seconds_more(seconds, language),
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
                to.view("stopped", &view(message));
            }
            Screen::Done => {
                let message = message(Picture::Dolphin, sight.say(FINISHED), sight.say(TO_THE_END));
                let action = Some(Action::press(sight.say(CLOSE)).commits());
                to.view("done", &View { action, ..view(message) });
            }
            Screen::Lost(lost) => {
                let line = stopped_at(self.line(), language);
                let (heading, body) = match lost {
                    Lost::Computer => (CONNECTION_LOST, line.as_str()),
                    Lost::Card => (card::GONE, line.as_str()),
                    Lost::File => (DOES_NOT_OPEN, sight.say(CHECK_CARD)),
                    Lost::TooMany => (DOES_NOT_OPEN, sight.say(common::TOO_MANY)),
                    Lost::Radio => (NO_BLUETOOTH, sight.say(TRY_AGAIN)),
                    Lost::Layout => (KEYBOARD, sight.say(NOT_THERE)),
                    Lost::InUse => (IN_USE, self.script.way.words_of(language)),
                };
                let message = message(warning, sight.say(heading), body);
                to.view("lost", &View { action: close, ..view(message) });
            }
            Screen::Choosing(choosing) => choosing.show(to, sight),
        }
    }

    fn line(&self) -> u32 {
        self.going.as_ref().map_or(0, |going| going.state.line)
    }

    fn show_start(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let open = Action::press(sight.say(common::OPEN));
        let paused = self.paused().map(|going| Text::<8>::from_format(format_args!("{}%", going.percent)));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match (&paused, at) {
            (Some(percent), 0) => {
                let title = self.script.title(sight.language());
                let detail = Detail::Text(percent.as_str().into());
                show(Row::new(Name(title), open).detail(detail));
            }
            (Some(_), 1) | (None, 0) => show(Row::new(sight.say(SCRIPTS), open)),
            _ => show(Row::new(sight.say(OPTIONS), open)),
        };
        let list = List { count: self.rows(), selected, row: &row, empty: None };
        to.view("", &View::new(sight.say(TYPING), Content::List(list)));
    }

    fn show_troubles(&self, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let troubles = self.script.troubles();
        let lines: [Text<16>; TROUBLES] =
            array::from_fn(|at| troubles.get(at).map_or(Text::default(), |trouble| line(trouble.line, language)));
        let values: [Text<48>; TROUBLES] = array::from_fn(|at| {
            troubles.get(at).map_or(Text::default(), |found| trouble(found.kind, letter(found), language))
        });
        let left = self.script.checked.count.saturating_sub(TROUBLES as u32);
        let more = more(left, language);
        let facts: [Fact<'_>; TROUBLES + 1] = array::from_fn(|at| match (lines.get(at), values.get(at)) {
            (Some(line), Some(value)) => Fact::new(line.as_str(), value.as_str()),
            _ => Fact::new(more.as_str(), ""),
        });
        let facts = &facts[..troubles.len() + usize::from(left > 0)];
        let another = Action::press(sight.say(KEYBOARD));
        let action = (self.script.checked.missing.lines > 0).then_some(another);
        let title = Name(self.script.title(language));
        to.view("trouble.list", &View { action, ..View::new(title, Content::Details(Details { facts, scroll })) });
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
                    Way::Bluetooth => message(nears, sight.say(CHOOSE_NAME), called.as_str()),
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
                    Doing::Waits(seconds) => (Line::of(sight.say(IT_WAITS)), seconds_more(seconds, language)),
                    Doing::AwaitsKey => (Line::of(sight.say(YOUR_TURN)), Line::of(sight.say(PRESS_OK))),
                    _ => (typing(state.seconds, language), line_of(state.line, self.script.checked.lines, language)),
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
            None if missing.lines > 0 => words(NOT_ON_KEYBOARD, letters_in(missing, language)),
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
        script.checked = Checked { size, lines: 30, can_finish: true, ..Checked::default() };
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
    give("", with(Screen::Opening, &nothing));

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
        (script.checked.can_finish, script.checked.count, script.troubles[0]) = (false, 1, unknown);
    };
    give("", with(Screen::Trouble { by: None }, &stops));
    let lacks = |script: &mut Script| {
        script.checked.missing = Letters { all: Text::of("~^"), lines: 4 };
        script.checked.count = 28;
        for ((place, line), letter) in script.troubles.iter_mut().zip(3..).zip("~^".chars().cycle()) {
            *place = trouble(line, Kind::NotTyped, letter);
        }
    };
    give("letters", with(Screen::Trouble { by: None }, &lacks));
    let leaves_out = |script: &mut Script| {
        script.checked.never = Letters { all: Text::of("çãé"), lines: 4 };
        script.checked.count = 4;
        for ((place, line), letter) in script.troubles.iter_mut().zip(3..).zip("çãéç".chars()) {
            *place = trouble(line, Kind::NotTyped, letter);
        }
    };
    give("left-out", with(Screen::Trouble { by: None }, &leaves_out));
    give("empty", with(Screen::Trouble { by: None }, &|script| script.checked = Checked::default()));
    let stopped = Badusb {
        screen: Screen::Trouble { by: Some(unknown) },
        ..going(Screen::Running, Begins::Start, Doing::Types, 40, &|_, script| stops(script))
    };
    give("while-typing", stopped);
    let list = |scroll| Screen::Troubles { scroll, by: None };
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
        for ((place, kind), line) in script.troubles.iter_mut().zip(all).zip(1..) {
            *place = trouble(line, kind, 'ç');
        }
        script.checked.count = TROUBLES as u32;
    };
    give("", with(list(Scroll::down(0)), &each));
    give("end", with(list(Scroll::down(200)), &each));
    give("letters", with(list(Scroll::down(200)), &lacks));
    for (words, without) in [("", Without::NotThere), ("damaged", Without::Damaged)] {
        give(words, with(Screen::LayoutGone { name: LayoutName::of("meu teclado"), without }, &nothing));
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
    };
    give("long", going(Screen::Running, Begins::Start, Doing::Types, 40, &long));
    give("wait", running(Doing::Waits(12)));
    give("key", running(Doing::AwaitsKey));
    give("", over(Screen::Paused, Doing::Types));
    give("wait", over(Screen::Paused, Doing::Waits(12)));
    let mut changed = over(Screen::Paused, Doing::Types);
    changed.going.iter_mut().for_each(|going| going.is_changed = true);
    give("changed", changed);
    give("", over(Screen::Stopped, Doing::Types));
    give("", over(Screen::Done, Doing::Types));
    for (words, lost) in [
        ("", Lost::Computer),
        ("card", Lost::Card),
        ("file", Lost::File),
        ("too-many", Lost::TooMany),
        ("radio", Lost::Radio),
        ("layout", Lost::Layout),
        ("in-use", Lost::InUse),
    ] {
        give(words, over(Screen::Lost(lost), Doing::Types));
    }

    Choosing::scenes(&mut |words, choosing| {
        give(words, Badusb { screen: Screen::Choosing(choosing), ..Badusb::default() });
    });
}
