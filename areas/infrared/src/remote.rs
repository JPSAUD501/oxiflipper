// SPDX-License-Identifier: GPL-3.0-only

//! The part that uses a remote: the first screen, the settings, and a remote under the keys of the device. It is the
//! smallest one, because it is there between a favorite and the light.

use oxiflipper_design::{
    Action, Axis, Content, Detail, Fact, Icon, Key, Line, Message, Name, Pad, Picture, Row, Scroll, Side, Text, Touch,
    Value, View, leap, step, within,
};
use oxiflipper_protocol::oxi::{InfraredSend, ProblemCode, Request};
use oxiflipper_ui::{Around, At, Both, Change, Choice, Language, Route, Shown, Step, Wrong, words::common};

use crate::{
    Found, HearAs, Infrared, Options, SendFrom,
    act::beside,
    ask::{FIELDS, Result, Said, button},
    button::Button,
    keys::{Keys, Learned, Names},
    part::Scenes,
    screen::{Does, Goal, HORIZONTAL, KeysRow, Layer, OPTIONS, Pressed, ROOT, Screen, Sent, Used, VERTICAL, Wanted},
    show::{Give, See, choice, kilohertz, list, message, reader},
    words,
    work::{Given, How, What, Work},
};

/// So long can a program hold a button, in milliseconds.
const LONGEST_HOLD: u32 = 10_000;

pub(crate) struct Remote;

impl Scenes for Remote {
    const PART: u8 = 0;

    fn open(area: &mut Infrared, at: At<'_>, _: &Options) -> Option<()> {
        area.screen = match at {
            At { entry: "", about: "", row } => {
                area.is_rooted = true;
                Screen::Root { selected: row.unwrap_or(0).min(ROOT - 1), waits: None }
            }
            At { entry: "options", .. } => Screen::Options { selected: 0, is_looking: false },
            At { entry: "", about: path, .. } => {
                (area.path, area.keys) = (Line::whole(path)?, Keys::Saved(Names::default()));
                Screen::Opening { then: Goal::Remote }
            }
            At { .. } => return None,
        };
        Some(())
    }

    fn ask(area: &mut Infrared, request: &Request<'_>) -> Result<()> {
        match request {
            Request::SignalSend(asked) => {
                let what = Wanted::Named(button(asked.button)?);
                let how = if asked.is_held { How::Held } else { How::Times(asked.times.max(1)) };
                area.is_asked(asked.path, Screen::Sending { what, how })
            }
            Request::InfraredSend(asked) => area.is_asked("", sending(asked)?),
            _ => Err(ProblemCode::Unsupported.into()),
        }
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        match &area.screen {
            Screen::Root { selected, waits } => see_root(*selected, *waits, to, sight),
            Screen::Pad { layer, pressed } => area.see_pad(*layer, *pressed, to, sight),
            Screen::Keys { selected, sent } => area.see_keys(*selected, *sent, to, sight),
            Screen::Climate { at, pressed } => area.see_climate(*at, *pressed, to, sight),
            Screen::Options { selected, .. } => see_options(*selected, area.has_module, to, sight),
            Screen::Sending { what, .. } => {
                let title = area.title(sight.language());
                let title = match what {
                    Wanted::Named(name) if !name.as_str().is_empty() => {
                        Line::from_format(format_args!("{}, {}", title.as_str(), name.as_str()))
                    }
                    Wanted::Given(Given::Message(message)) => {
                        let (address, command) = (message.address(), message.command());
                        Line::from_format(format_args!("{} {address:02X} {command:02X}", message.protocol().name()))
                    }
                    Wanted::Given(Given::Raw(carrier, _) | Given::File(carrier, _)) => kilohertz(carrier.frequency),
                    Wanted::Named(_) => title,
                };
                let message = Message {
                    picture: Picture::Emitting(Icon::Remote),
                    heading: sight.say(words::SENDING),
                    body: "",
                    progress: None,
                };
                let back = Some(sight.say(common::STOP));
                to.view("sending", &View { back, ..View::new(Name(title.as_str()), Content::Message(message)) });
            }
            Screen::Sent { is_stopped } => {
                let title = area.title(sight.language());
                let times = words::times_sent(area.gave.number, sight.language());
                let content = match (is_stopped, area.gave.number) {
                    (false, _) => message(Icon::Check, sight.say(words::SENT), ""),
                    (true, 0) => message(Icon::Remote, sight.say(words::STOPPED), sight.say(words::NOTHING_SENT)),
                    (true, _) => message(Icon::Remote, sight.say(words::STOPPED), times.as_str()),
                };
                to.view("sent", &View::new(Name(title.as_str()), content));
            }
            _ => area.see_any(to, sight),
        }
    }

    fn arrow(area: &mut Infrared, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        let sideways = match touch {
            Touch::Press(key @ (Key::Left | Key::Right)) => Some(key),
            _ => None,
        };
        let (count, rows) = (area.keys.count(), area.keys_rows());
        match &mut area.screen {
            Screen::Root { selected, waits } => {
                *selected = step(*selected, Infrared::root_rows(*selected, *waits), touch);
            }
            Screen::Keys { selected, sent } if count == 0 && touch == Touch::Press(Key::Down) => {
                (*selected, *sent) = (0, Sent::Nothing);
                return area.opened(Screen::Details { scroll: Scroll::default() });
            }
            Screen::Keys { selected, sent } => (*selected, *sent) = (leap(*selected, rows, touch), Sent::Nothing),
            Screen::Options { selected, .. } => match (selected, sideways) {
                (0, Some(key)) => {
                    around.options.send_from = beside(around.options.send_from, key);
                    area.has_module = None;
                }
                (2, Some(key)) => around.options.hear_as = beside(around.options.hear_as, key),
                (selected, _) => *selected = step(*selected, OPTIONS, touch),
            },
            Screen::Pad { layer, .. } => {
                let layer = *layer;
                return area.touch_pad(layer, touch, around);
            }
            Screen::Climate { at, .. } => {
                let (at, Touch::Press(key) | Touch::Repeat(key)) = (*at, touch) else { return Change::Stay.into() };
                let Some(at) = area.climate_after(at, key) else { return Change::Stay.into() };
                area.screen = Screen::Climate { at, pressed: Some(Pressed { key, at, is_held: false }) };
                area.used = Used { button: Some(at), climate: Some(at) };
                return Change::Sent.into();
            }
            _ => return area.arrow_any(touch),
        }
        Change::Moved.into()
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut area.screen {
            Screen::Root { selected, .. } => match *selected {
                0 => Infrared::pick(words::WHICH, None),
                1 => area.opened(Infrared::kinds(around.options.kind)),
                2 => area.opened(Screen::Universal { selected: 0 }),
                3 => area.opened(Screen::Options { selected: 0, is_looking: false }),
                _ => area.open_draft(),
            },
            Screen::Keys { selected, .. } if area.keys.count() == 0 => {
                *selected = 0;
                area.teach(Learned::more_for)
            }
            Screen::Keys { selected, .. } => {
                let row = *selected;
                match area.keys_row(row) {
                    Some(KeysRow::Button(at)) => {
                        area.used.button = Some(at);
                        area.screen = Screen::Keys { selected: row, sent: Sent::Now };
                        Change::Moved.into()
                    }
                    Some(KeysRow::Add) => area.teach(Learned::more_for),
                    Some(KeysRow::Details) => area.opened(Screen::Details { scroll: Scroll::default() }),
                    Some(KeysRow::NotAll) | None => Change::Stay.into(),
                }
            }
            Screen::Climate { .. } => {
                // The first thing that is looked for there is how to turn it off.
                let selected = area.keys.find(Button::Off).unwrap_or(0);
                area.opened(Screen::Keys { selected, sent: Sent::Nothing })
            }
            Screen::Options { selected: 3, .. } => Step::Go(Route::to("diagnostics.infrared")),
            Screen::Options { selected, is_looking } => {
                match *selected {
                    0 => {
                        around.options.send_from = beside(around.options.send_from, Key::Right);
                        area.has_module = None;
                    }
                    1 if around.options.send_from == SendFrom::Automatic => *is_looking = true,
                    1 => around.options.power_module = !around.options.power_module,
                    _ => around.options.hear_as = beside(around.options.hear_as, Key::Right),
                }
                Change::Moved.into()
            }
            Screen::Pad { layer, .. } => {
                let layer = *layer;
                area.touch_pad(layer, Touch::Press(Key::Ok), around)
            }
            _ => area.ok_any(),
        }
    }

    /// It goes out once, however long OK is down: a second one would turn it on again.
    fn held(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        let Some((_, at)) = area.turns_off() else { return Self::ok(area, around) };
        if let Screen::Pad { pressed, .. } | Screen::Climate { pressed, .. } = &mut area.screen {
            *pressed = Some(Pressed { key: Key::Ok, at, is_held: false });
        }
        area.used.button = Some(at);
        Change::Sent.into()
    }

    fn wants(area: &Infrared) -> Option<Work> {
        let what = |at| area.keys.what(at, &area.path);
        match &area.screen {
            Screen::Root { waits: None, .. } => Some(Work::Waits),
            Screen::Options { is_looking: true, .. } => Some(Work::Module),
            Screen::Opening { .. } => Some(Work::Open { path: area.path.clone() }),
            Screen::Pad { pressed: Some(Pressed { at, is_held, .. }), .. }
            | Screen::Climate { pressed: Some(Pressed { at, is_held, .. }), .. } => {
                Some(area.sends(what(*at)?, if *is_held { How::Held } else { How::Times(1) }))
            }
            Screen::Keys { selected, sent: Sent::Now } => {
                Some(area.sends(what(within(*selected, area.keys.count()))?, How::Held))
            }
            Screen::Sending { what, how } => {
                let what = match what {
                    Wanted::Named(name) => What::Named { path: area.path.clone(), name: name.clone() },
                    Wanted::Given(signal) => What::Given(signal.clone()),
                };
                Some(area.sends(what, *how))
            }
            _ => None,
        }
    }

    fn finds(area: &mut Infrared, found: Found, _: Language) -> Step {
        match (found, &mut area.screen) {
            (Found::Waits(count), Screen::Root { waits, .. }) => {
                *waits = Some(count);
                Change::Moved.into()
            }
            (found, _) => area.finds_any(found),
        }
    }
}

/// What to send that is not saved, and for how long.
fn sending(asked: &InfraredSend<'_>) -> Result<Screen> {
    let InfraredSend { protocol, address, command, times, hold, timings, timings_file: file, carrier, duty } = *asked;
    let said = Said { protocol, address, command, timings, file, carrier, duty, fields: FIELDS };
    let what = Wanted::Given(said.signal()?);
    let how = match (times, hold) {
        (times, 0) => How::Times(times.max(1)),
        (0, hold @ 1..=LONGEST_HOLD) => How::For(hold),
        _ => return Err(Wrong::value("hold")),
    };
    Ok(Screen::Sending { what, how })
}

impl Infrared {
    fn touch_pad(&mut self, layer: Layer, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay.into() };
        let is_held = key == Key::Ok;
        match self.does(layer, key) {
            None => Change::Stay.into(),
            Some(Does::Sends { repeats: false, .. }) if matches!(touch, Touch::Repeat(_)) => Change::Stay.into(),
            Some(Does::Sends { at, .. }) => {
                self.screen = Screen::Pad { layer, pressed: Some(Pressed { key, at, is_held }) };
                (self.used.button, around.options.layer) = (Some(at), layer);
                if is_held { Change::Moved } else { Change::Sent }.into()
            }
            Some(Does::Shows(layer)) => {
                self.screen = Screen::Pad { layer, pressed: None };
                Change::Keys.into()
            }
            Some(Does::ShowsAll) => {
                let selected = self.used.button.unwrap_or(0);
                self.opened(Screen::Keys { selected, sent: Sent::Nothing })
            }
        }
    }

    fn see_pad(&self, layer: Layer, pressed: Option<Pressed>, to: &mut Shown<'_>, sight: &See<'_>) {
        let words = |key| match self.does(layer, key)? {
            Does::Sends { at, repeats } => {
                // Under the thumb there is less room than in a list.
                let words = match (layer, key) {
                    (Layer::Arrows, Key::Left) => words::LEFT,
                    (Layer::Arrows, Key::Right) => words::RIGHT,
                    _ => match self.button(at)? {
                        Button::Previous => words::PREVIOUS,
                        Button::Next => words::NEXT,
                        button => button.words(),
                    },
                };
                let side = if repeats { Side::repeated(sight.say(words)) } else { Side::once(sight.say(words)) };
                Some(if layer == Layer::Arrows { side.bare() } else { side })
            }
            Does::Shows(_) => Some(Side::shows(sight.say(words::ARROWS))),
            Does::ShowsAll => None,
        };
        let axis = |one, other, both: Option<Both>| match (words(one), words(other), both) {
            (Some(_), Some(_), Some(both)) if layer == Layer::First => Axis::Adjust(sight.say(both)),
            (one, other, _) => Axis::Pair(one, other),
        };
        let vertical = self.keys.first(VERTICAL).map(|pair| match pair[0] {
            Button::VolumeUp => words::VOLUME,
            Button::LightUp => words::LIGHT,
            _ => words::SPEED,
        });
        let horizontal = (self.keys.first(HORIZONTAL) == Some(HORIZONTAL[0])).then_some(words::CHANNEL);
        let center = match self.does(layer, Key::Ok) {
            Some(Does::Sends { .. }) => Action::at_once("OK").sends(),
            Some(Does::Shows(_)) => Action::press(sight.say(words::MORE)),
            _ => Action::press(sight.say(words::ALL)),
        };
        let title = self.title(sight.language());
        let pad = Pad {
            vertical: axis(Key::Up, Key::Down, vertical),
            horizontal: axis(Key::Left, Key::Right, horizontal),
            center,
            // On the first page OK only sends when it is held, and the middle says what a press does.
            pressed: pressed.map(|pressed| pressed.key).filter(|key| layer != Layer::First || *key != Key::Ok),
        };
        to.view("remote", &View { held: self.see_off(sight), ..View::new(Name(title.as_str()), Content::Pad(pad)) });
    }

    fn see_off<'a>(&self, sight: &See<'a>) -> Option<Action<'a>> {
        let (button, _) = self.turns_off()?;
        Some(Action::hold(sight.say(button.words())).harmless().sends())
    }

    /// Of a button that has a place on the pad, which is always one of ours.
    fn button(&self, at: usize) -> Option<Button> {
        Button::ALL.into_iter().find(|button| self.keys.find(*button) == Some(at))
    }

    fn see_keys(&self, selected: usize, sent: Sent, to: &mut Shown<'_>, sight: &See<'_>) {
        let send = Action::at_once(sight.say(common::SEND)).sends();
        let open = Action::press(sight.say(common::OPEN));
        let row = |at: usize, show: Give<'_>| match self.keys_row(at) {
            Some(KeysRow::Button(at)) => {
                let name = self.keys.say(at, reader(sight));
                let is_sent = at == selected && sent != Sent::Nothing;
                show(Row::new(Name(name.as_str()), send).detail(Detail::Chosen(is_sent)));
            }
            // "Learn more" has no room beside the bar of a long list.
            Some(KeysRow::Add) => show(Row::new(sight.say(words::LEARN), open)),
            Some(KeysRow::Details) => show(Row::new(sight.say(common::DETAILS), open)),
            Some(KeysRow::NotAll) | None => show(Row::fact(sight.say(common::NOT_ALL), "")),
        };
        let title = self.title(sight.language());
        let title = Name(title.as_str());
        if self.keys.count() == 0 {
            let content = message(Icon::Remote, sight.say(words::NONE_YET), sight.say(words::LEARN_FIRST));
            let action = Some(Action::press(sight.say(words::LEARN)));
            let more = Some(sight.say(common::DETAILS));
            return to.view("remote.keys", &View { action, more, ..View::new(title, content) });
        }
        to.view("remote.keys", &View::new(title, Content::Menu(list(self.keys_rows(), selected, &row))));
    }

    fn see_climate(&self, at: usize, pressed: Option<Pressed>, to: &mut Shown<'_>, sight: &See<'_>) {
        let Some(climate) = self.keys.names().and_then(|names| names.climate(at)) else { return };
        let number = Text::<8>::from_format(format_args!("{}°", reader(sight).degrees(climate.degrees)));
        let mode = Fact::new(sight.say(words::MODE), sight.say(climate.mode.words()));
        let facts = [Fact { sideways: self.climate_after(at, Key::Right).is_some(), ..mode }];
        let sent = self.used.button;
        let is_off = matches!(sent.and_then(|sent| self.keys.button(sent)), Some(Button::Off | Button::TurnOff));
        let state = sight.say(match sent {
            // The room is not so yet.
            None => words::PRESS_AN_ARROW,
            Some(_) if is_off => words::SENT_OFF,
            Some(_) => words::SENT,
        });
        let pressed = pressed.map(|pressed| pressed.key);
        let value = Value { number: number.as_str(), facts: &facts, state, is_off, sends: true, pressed };
        let title = self.title(sight.language());
        let action = Some(Action::press(sight.say(words::MORE)));
        let held = self.see_off(sight);
        to.view("remote.air", &View { action, held, ..View::new(Name(title.as_str()), Content::Value(value)) });
    }
}

fn see_root(selected: usize, waits: Option<usize>, to: &mut Shown<'_>, sight: &See<'_>) {
    const ROWS: [(Both, Icon); ROOT] = [
        (words::SAVED_ONES, Icon::Folder),
        (words::LEARN, Icon::Read),
        (words::HAVE_NONE, Icon::Remote),
        (words::SETTINGS, Icon::Settings),
    ];
    let count = waits.map_or(Text::default(), |count| Text::<4>::from_format(format_args!("{count}")));
    let row = |at: usize, show: Give<'_>| {
        let open = Action::press(sight.say(common::OPEN));
        show(match ROWS.get(at) {
            Some((words, icon)) => Row::new(sight.say(*words), open).icon(*icon),
            None => {
                let count = Detail::Text(count.as_str().into());
                Row::new(sight.say(words::WAITS), open).icon(Icon::Disk).detail(count)
            }
        });
    };
    let rows = Infrared::root_rows(selected, waits);
    to.view("", &View::new(sight.say(words::REMOTES), Content::List(list(rows, selected, &row))));
}

fn see_options(selected: usize, has_module: Option<bool>, to: &mut Shown<'_>, sight: &See<'_>) {
    let options = sight.options;
    let row = |at: usize, show: Give<'_>| {
        show(match at {
            0 => choice(words::SEND_FROM, options.send_from, sight),
            1 => {
                let change = Action::press(sight.say(common::CHANGE));
                match options.send_from {
                    // One that is found gets it, so there is nothing to choose.
                    SendFrom::Automatic => {
                        let words =
                            if has_module == Some(false) { words::NO_MODULE } else { SendFrom::Automatic.words() };
                        let look = Action::press(sight.say(words::LOOK));
                        Row::new(sight.say(words::POWER_MODULE), look).detail(Detail::Text(sight.say(words).into()))
                    }
                    _ => {
                        let switch = Detail::Switch(options.power_module);
                        Row::new(sight.say(words::POWER_MODULE), change).detail(switch)
                    }
                }
            }
            2 => choice::<HearAs>(words::HEAR_AS, options.hear_as, sight),
            _ => Row::new(sight.say(words::IR_SIGNALS), Action::press(sight.say(common::OPEN))).detail(Detail::More),
        });
    };
    to.view("options", &View::new(sight.say(words::REMOTES), Content::List(list(OPTIONS, selected, &row))));
}
