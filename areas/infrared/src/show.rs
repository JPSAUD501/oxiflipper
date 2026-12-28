// SPDX-License-Identifier: GPL-3.0-only

//! What each screen shows.

use oxiflipper_design::{
    Action, Axis, Commands, Content, Detail, Details, Fact, Found, Icon, Key, Keyboard, Line, List, Message, Name, Pad,
    Page, Picture, Progress, Question, Row, Side, Text, Value, View, Weight,
};
use oxiflipper_ui::{Both, Choice, Language, Shown, Sight, Target, Words, words::common};

use crate::{
    Held, Infrared, Looks, Options, Reason, SendFrom, Trouble,
    act::Offer,
    button::{Button, Kind, Reader},
    keys::{Keys, Learned, Purpose, Slot, State},
    screen::{
        Again, Asked, CARRIERS, Does, EditRow, Goal, HORIZONTAL, Heading, KeyRow, KeysRow, LIBRARIES, Layer, Naming,
        OPTIONS, Pressed, ROOT, Screen, Sent, Source, TriedRow, VERTICAL, Wanted, Write,
    },
    words,
    work::{Given, HearAs},
};

type See<'a> = Sight<'a, Options>;
type Give<'g> = &'g mut dyn FnMut(Row<'_>);

const fn reader(sight: &See<'_>) -> Reader {
    Reader { language: sight.language(), units: sight.settings.advanced.units }
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Content<'a> {
    Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None })
}

fn list<'a>(count: usize, selected: usize, row: &'a dyn Fn(usize, Give<'_>)) -> List<'a> {
    List { count, selected, row, empty: None }
}

impl Infrared {
    pub fn see(&self, to: &mut Shown<'_>, sight: &See<'_>) {
        match &self.screen {
            Screen::Root { selected, waits } => see_root(*selected, *waits, to, sight),
            Screen::Kinds { selected } => see_kinds(*selected, to, sight),
            Screen::SetIt => {
                // The one that most rooms are at, which is what the first signals that it asks for are called.
                let heading = words::with(words::SET_IT, reader(sight).degrees(23), sight.language());
                let invite = Message {
                    picture: Picture::Receiving(Icon::Air),
                    heading: heading.as_str(),
                    body: sight.say(words::ON_OTHER_REMOTE),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(words::START)));
                let title = sight.say(Kind::Air.words());
                to.view("learn.air", &View { action, ..View::new(title, Content::Invite(invite)) });
            }
            Screen::Learn { selected, wrong, .. } => {
                if let Keys::Learned(learned) = &self.keys {
                    see_learn(learned, *selected, wrong.as_ref(), to, sight);
                }
            }
            Screen::Naming { what, selected, .. } => self.see_naming(*what, *selected, to, sight),
            Screen::Typing { what, keyboard } => see_typing(*what, keyboard, to, sight),
            Screen::TooLong { at } => {
                let name = self.keys.name(*at);
                let content =
                    message(Icon::Pencil, sight.say(words::NAME_TOO_LONG), sight.say(words::TYPE_A_SHORTER_ONE));
                let action = Some(Action::press(sight.say(words::TYPE_IT)));
                to.view("key.name.long", &View { action, ..View::new(Name(name.as_str()), content) });
            }
            Screen::Learned { selected } => self.see_learned(*selected, to, sight),
            Screen::Names { source, selected, taken, is_ready } => {
                self.see_names(*source, *selected, *taken, *is_ready, to, sight);
            }
            Screen::Writing(write, _) => {
                let title = if let Write::Delete { .. } = write { words::DELETE } else { words::SAVE };
                to.view("saving", &View::new(sight.say(title), Content::Loading(sight.say(words::SAVING))));
            }
            Screen::Done { heading, body, then } => {
                let title = match then {
                    Goal::Options(_) => Line::of(sight.say(words::REMOTES)),
                    _ => self.title(sight.language()),
                };
                let content = message(Icon::Check, heading.of(sight.language()), body.of(sight.language()));
                to.view("done", &View::new(Name(title.as_str()), content));
            }
            Screen::Opening { .. } => {
                let title = self.title(sight.language());
                let content = Content::Loading(sight.say(common::OPENING));
                // What waits to be saved is known by the screen that it opens.
                let name = if let Keys::Learned(_) = self.keys { "learned" } else { "opening" };
                to.view(name, &View::new(Name(title.as_str()), content));
            }
            Screen::Pad { layer, pressed } => self.see_pad(*layer, *pressed, to, sight),
            Screen::Keys { selected, sent } => self.see_keys(*selected, *sent, to, sight),
            Screen::Climate { at, pressed } => self.see_climate(*at, *pressed, to, sight),
            Screen::Details { scroll } => {
                let names = self.keys.names();
                let count = |state| names.map_or(0, |names| names.count_of(state));
                let number = |count: usize| Text::<12>::from_format(format_args!("{count}"));
                let all = [self.keys.count(), count(State::Raw), count(State::Broken)].map(number);
                let folder = self.path.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
                let folder = folder.strip_prefix("/ext/").unwrap_or(folder);
                let facts = [
                    Fact::new(sight.say(words::BUTTONS), all[0].as_str()),
                    Fact::new(sight.say(words::FOLDER), folder),
                    Fact::new(sight.say(words::NO_PROTOCOL), all[1].as_str()),
                    Fact::new(sight.say(words::CANNOT_BE_SENT), all[2].as_str()),
                ];
                // The last two are only there when they say something.
                let mut shown = facts;
                let mut length = 2;
                for (fact, state) in facts.iter().skip(2).zip([State::Raw, State::Broken]) {
                    if count(state) > 0 {
                        shown[length] = *fact;
                        length += 1;
                    }
                }
                let title = self.title(sight.language());
                let action = Some(Action::press(sight.say(words::EDIT)));
                let content = Content::Details(Details { facts: &shown[..length], scroll });
                to.view("details", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            Screen::Edit { selected } => self.see_edit(*selected, to, sight),
            Screen::EditKeys { selected } => {
                let row = |at: usize, show: Give<'_>| {
                    let name = self.keys.say(at, reader(sight));
                    let row = Row::new(Name(name.as_str()), Action::press(sight.say(common::OPEN)));
                    let is_broken = self.keys.names().and_then(|names| names.state(at)) == Some(State::Broken);
                    show(if is_broken { row.icon(Icon::Warning) } else { row });
                };
                let empty = Message {
                    picture: Picture::Icon(Icon::Remote),
                    heading: sight.say(words::NONE_YET),
                    body: "",
                    progress: None,
                };
                let count = self.keys.count();
                let action = (count == 0).then(|| Action::press(sight.say(words::LEARN)));
                let content = Content::List(List { empty: Some(empty), ..list(count, *selected, &row) });
                to.view("edit.keys", &View { action, ..View::new(sight.say(words::EDIT_BUTTON), content) });
            }
            Screen::Order { selected, carried } => {
                let row = |at: usize, show: Give<'_>| {
                    let name = self.keys.say(Self::carried_row(at, *selected, *carried), reader(sight));
                    show(match carried {
                        None => Row::new(Name(name.as_str()), Action::press(sight.say(words::MOVE))),
                        Some(_) if at == *selected => {
                            let drop = Action::press(sight.say(words::DROP)).commits();
                            Row::new(Name(name.as_str()), drop).detail(Detail::Carried)
                        }
                        Some(_) => Row::fact(Name(name.as_str()), ""),
                    });
                };
                let list = list(self.keys.count(), *selected, &row);
                to.view("edit.order", &View::new(sight.say(words::ORDER), Content::List(list)));
            }
            Screen::Key { at, selected, looks, .. } => self.see_key(*at, *selected, *looks, to, sight),
            Screen::Carrier { selected, now, .. } => {
                let row = |at: usize, show: Give<'_>| {
                    let carrier = CARRIERS.get(at).copied().unwrap_or_default();
                    let words = kilohertz(carrier);
                    let row = Row::new(words.as_str(), Action::press(sight.say(words::SAVE)).commits());
                    show(row.detail(Detail::Chosen(carrier == *now)));
                };
                let list = list(CARRIERS.len(), *selected, &row);
                to.view("key.carrier", &View::new(sight.say(words::CARRIER), Content::List(list)));
            }
            Screen::KeyDetails { at, looks, scroll } => {
                let title = self.keys.say(*at, reader(sight));
                let texts = looks.map(|looks| Facts::new(looks, sight));
                let facts = texts.as_ref().map(|texts| texts.all(sight));
                let content = match &facts {
                    Some((facts, count)) => Content::Details(Details { facts: &facts[..*count], scroll }),
                    None => Content::Loading(sight.say(common::OPENING)),
                };
                to.view("key.details", &View::new(Name(title.as_str()), content));
            }
            Screen::DeleteKey { at, selected } => {
                let name = self.keys.say(*at, reader(sight));
                let answers = [common::KEEP, words::DELETE].map(|words| Action::press(sight.say(words)));
                let question = Question {
                    icon: Icon::Trash,
                    thing: Name(name.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("delete", &View::new(sight.say(words::FOR_GOOD), Content::Question(question)));
            }
            Screen::Universal { selected } => {
                let row = |at: usize, show: Give<'_>| {
                    let open = Action::press(sight.say(common::OPEN));
                    show(match LIBRARIES.get(at) {
                        Some(library) => Row::new(sight.say(library.words), open).icon(library.icon),
                        None => Row::new(sight.say(words::OTHER_FILE), open).icon(Icon::Folder),
                    });
                };
                let list = list(LIBRARIES.len() + 1, *selected, &row);
                to.view("universal", &View::new(sight.say(words::UNIVERSAL), Content::List(list)));
            }
            Screen::Library { selected } => {
                let row = |at: usize, show: Give<'_>| {
                    if at == self.keys.count() {
                        return show(self.favorite(sight));
                    }
                    let name = self.keys.say(at, reader(sight));
                    show(Row::new(Name(name.as_str()), Action::press(sight.say(words::TEST)).sends()));
                };
                let title = self.title(sight.language());
                let list = list(self.keys.count() + 1, *selected, &row);
                to.view("universal.keys", &View::new(Name(title.as_str()), Content::Menu(list)));
            }
            Screen::Trying { at, sent, models, .. } => {
                let (total, sent) = (self.signals(*at), *sent);
                let progress = match total {
                    0 => Progress::Unknown,
                    _ => Progress::Known((sent.min(total) * 100 / total) as u8),
                };
                // The person has the Flipper in the hand, and looks at the device.
                let is_tv = self.library().is_some_and(|library| library.kind == Kind::Tv);
                let heading = if is_tv { words::POINT_AT_TV } else { words::POINT_AT_IT };
                let name = self.keys.say(*at, reader(sight));
                let body =
                    Line::from_format(format_args!("{}, {}", name.as_str(), of_all(sent, total, sight).as_str()));
                let body = match models.now() {
                    "" => body,
                    model => Line::from_format(format_args!("{}\n{}", body.as_str(), brief(model).as_str())),
                };
                let message = Message {
                    picture: Picture::Emitting(self.library().map_or(Icon::Remote, |library| library.icon)),
                    heading: sight.say(heading),
                    body: body.as_str(),
                    progress: Some(progress),
                };
                let title = self.title(sight.language());
                let action = Some(Action::press(sight.say(words::WORKED)));
                let back = Some(sight.say(common::STOP));
                let view = View { action, back, ..View::new(Name(title.as_str()), Content::Message(message)) };
                to.view("trying", &view);
            }
            Screen::NoneWorked { .. } => {
                let title = self.title(sight.language());
                let content = message(Icon::Remote, sight.say(words::NONE_WORKED), sight.say(words::LEARN_INSTEAD));
                let action = Some(Action::press(sight.say(words::LEARN)));
                to.view("trying.none", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            Screen::Tried { at, number, selected, models, .. } => {
                let of_all = of_all(*number, self.signals(*at), sight);
                let model = models.of(*number);
                let row = |at: usize, show: Give<'_>| {
                    show(match TriedRow::ALL.get(at) {
                        Some(TriedRow::Test) => Row::of(Action::at_once(sight.say(words::TEST)).sends()),
                        Some(TriedRow::Save) => Row::of(Action::press(sight.say(words::SAVE))),
                        Some(TriedRow::GoOn) => Row::of(Action::press(sight.say(words::NO_GO_ON)).sends()),
                        Some(TriedRow::Signal) => {
                            Row::new(sight.say(words::SIGNAL), Action::press(sight.say(common::CHANGE)))
                                .detail(Detail::Choice(of_all.as_str().into()))
                        }
                        None => Row::fact(Name(model), ""),
                    });
                };
                // What is sent from here is this one, and the key that went down for it sends no other.
                let title = words::with(words::WAS_IT, number, sight.language());
                let list = list(self.tried_rows(), *selected, &row);
                to.view("tried", &View::new(Name(title.as_str()), Content::Menu(list)));
            }
            Screen::SavedSome => {
                let title = self.title(sight.language());
                let content = message(Icon::Check, sight.say(words::SAVED), sight.say(words::THE_REST));
                let action = Some(Action::press(sight.say(words::LEARN)));
                to.view("done", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            Screen::Options { selected, .. } => see_options(*selected, self.has_module, to, sight),
            Screen::Sending { what, .. } => {
                let title = self.title(sight.language());
                let title = match what {
                    Wanted::Named(name) if !name.as_str().is_empty() => {
                        Line::from_format(format_args!("{}, {}", title.as_str(), name.as_str()))
                    }
                    Wanted::Given(Given::Message(message)) => {
                        let (address, command) = (message.address(), message.command());
                        Line::from_format(format_args!("{} {address:02X} {command:02X}", message.protocol().name()))
                    }
                    Wanted::Given(Given::Raw(carrier, _)) => kilohertz(carrier.frequency),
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
            Screen::Asked(asked) => {
                let title = self.title(sight.language());
                let (name, words) = match asked {
                    Asked::List { .. } | Asked::Libraries { .. } => ("reading", words::READING),
                    Asked::Edit(_) => ("saving", words::SAVING),
                };
                to.view(name, &View::new(Name(title.as_str()), Content::Loading(sight.say(words))));
            }
            Screen::Sent { is_stopped } => {
                let title = self.title(sight.language());
                let times = words::times_sent(self.gave.number, sight.language());
                let content = match (is_stopped, self.gave.number) {
                    (false, _) => message(Icon::Check, sight.say(words::SENT), ""),
                    (true, 0) => message(Icon::Remote, sight.say(words::STOPPED), sight.say(words::NOTHING_SENT)),
                    (true, _) => message(Icon::Remote, sight.say(words::STOPPED), times.as_str()),
                };
                to.view("sent", &View::new(Name(title.as_str()), content));
            }
            Screen::Problem { heading, trouble, again, .. } => {
                self.see_problem(heading, *trouble, again.as_ref(), to, sight);
            }
            Screen::Why { trouble, scroll, .. } => {
                let title = self.title(sight.language());
                let why = sight.say(trouble.reason.words());
                let text = match trouble.line {
                    Some(line) => Line::from_format(format_args!("{} {line}\n{why}", sight.say(words::LINE))),
                    None => Line::of(why),
                };
                let page = Page::new(text.as_str(), scroll);
                to.view("problem.details", &View::new(Name(title.as_str()), Content::Page(page)));
            }
        }
    }

    /// The name of the remote or of the library, or what we call a remote that has none yet.
    fn title(&self, language: Language) -> Line {
        match self.library() {
            Some(library) => Line::of(library.words.of(language)),
            None if self.path.as_str().is_empty() => Line::of(words::REMOTE.of(language)),
            None => Line::of(self.stem()),
        }
    }

    fn favorite<'a>(&self, sight: &See<'a>) -> Row<'a> {
        let is_favorite = sight.favorites.row(&Target::Thing(self.path.clone())).is_some();
        Row::new(sight.say(words::FAVORITE), Action::press(sight.say(common::CHANGE)))
            .detail(Detail::Switch(is_favorite))
    }

    pub fn see_naming(&self, what: Naming, selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
        // The name of a button in a file is given with this.
        let is_saved = matches!(what, Naming::Key(_));
        let save = Action::press(sight.say(words::SAVE));
        let save = if is_saved { save.commits() } else { save };
        let row = |at: usize, show: Give<'_>| {
            let name = match (self.offer(what, at), what, &self.keys) {
                (Some(Offer::Own), Naming::New(own), Keys::Learned(learned)) => {
                    learned.say(Slot::More(own), reader(sight))
                }
                (Some(Offer::Button(button)), ..) => button.say(reader(sight)),
                (Some(Offer::Climate(climate)), ..) => climate.say(reader(sight)),
                (Some(Offer::NoName), ..) => return show(Row::new(sight.say(words::NO_NAME), save)),
                _ => {
                    let open = Action::press(sight.say(common::OPEN));
                    return show(Row::new(sight.say(words::TYPE_IT), open).icon(Icon::Keyboard));
                }
            };
            show(Row::new(Name(name.as_str()), save));
        };
        let title = if is_saved { words::RENAME } else { words::WHICH_BUTTON };
        let list = list(self.offer_count(what), selected, &row);
        to.view("key.name", &View::new(sight.say(title), Content::List(list)));
    }

    fn see_learned(&self, selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
        let Keys::Learned(learned) = &self.keys else { return };
        let count = self.keys.count();
        let (title, thing) = match learned.purpose() {
            Purpose::New => {
                let buttons = if count == 1 { Both("button", "botão") } else { Both("buttons", "botões") };
                let kind = if learned.kind() == Kind::Any { words::REMOTE } else { learned.kind().words() };
                let thing = format_args!("{}, {count} {}", sight.say(kind), sight.say(buttons));
                (words::LEARNED, Line::from_format(thing))
            }
            Purpose::Add => {
                let new = if count == 1 { Both("new", "novo") } else { Both("new", "novos") };
                (words::BUTTONS_ADDED, Line::from_format(format_args!("{}, {count} {}", self.stem(), sight.say(new))))
            }
            Purpose::Replace(_) => (words::NEW_SIGNAL, self.keys.say(0, reader(sight))),
        };
        let save = Action::press(sight.say(words::SAVE));
        // A new remote gets its name first.
        let save = if learned.purpose() == Purpose::New { save } else { save.commits() };
        let actions = [save, Action::press(sight.say(words::TEST)), Action::press(sight.say(words::GO_ON))];
        let found = Found { icon: learned.kind().icon(), thing: Name(thing.as_str()), actions: &actions, selected };
        to.view("learned", &View::new(sight.say(title), Content::Found(found)));
    }

    fn see_names(
        &self,
        source: Source,
        selected: usize,
        taken: u8,
        is_ready: bool,
        to: &mut Shown<'_>,
        sight: &See<'_>,
    ) {
        let offers = self.offers(source, sight.language());
        let row = |at: usize, show: Give<'_>| {
            show(match Self::free_offer(taken, at).and_then(|at| offers.get(at)) {
                Some(name) => Row::new(Name(name.as_str()), Action::press(sight.say(words::SAVE)).commits()),
                None => {
                    Row::new(sight.say(words::TYPE_IT), Action::press(sight.say(common::OPEN))).icon(Icon::Keyboard)
                }
            });
        };
        let free = offers.len() - taken.count_ones() as usize;
        let content = match is_ready {
            true => Content::List(list(free + 1, selected, &row)),
            false => Content::Loading(sight.say(common::OPENING)),
        };
        to.view("name", &View::new(sight.say(words::SAVE_AS), content));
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

    fn see_edit(&self, selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
        let row = |at: usize, show: Give<'_>| {
            let open = Action::press(sight.say(common::OPEN));
            show(match EditRow::ALL.get(at) {
                Some(EditRow::Add) => Row::new(sight.say(words::LEARN_MORE), open),
                Some(EditRow::Button) => Row::new(sight.say(words::EDIT_BUTTON), open),
                Some(EditRow::Order) => Row::new(sight.say(words::ORDER), open),
                Some(EditRow::Rename) => Row::new(sight.say(words::RENAME), open),
                Some(EditRow::Favorite) => self.favorite(sight),
                Some(EditRow::Place) => Row::new(sight.say(words::MOVE_TO), open),
                Some(EditRow::Delete) | None => Row::new(sight.say(words::DELETE), open),
            });
        };
        let title = self.title(sight.language());
        let content = Content::Menu(list(EditRow::ALL.len(), selected, &row));
        to.view("edit", &View::new(Name(title.as_str()), content));
    }

    fn see_key(&self, at: usize, selected: usize, looks: Option<Looks>, to: &mut Shown<'_>, sight: &See<'_>) {
        let carrier = match looks {
            Some(Looks::Raw { frequency, .. }) => kilohertz(frequency),
            _ => Line::default(),
        };
        let row = |row: usize, show: Give<'_>| {
            let open = Action::press(sight.say(common::OPEN));
            show(match self.key_row(at, row) {
                Some(KeyRow::Send) => Row::of(Action::at_once(sight.say(common::SEND)).sends()),
                Some(KeyRow::Learn) => Row::new(sight.say(words::LEARN), open),
                Some(KeyRow::Carrier) => {
                    Row::new(sight.say(words::CARRIER), open).detail(Detail::Text(carrier.as_str().into()))
                }
                Some(KeyRow::Rename) => Row::new(sight.say(words::RENAME), open),
                Some(KeyRow::Details) => Row::new(sight.say(common::DETAILS), open),
                Some(KeyRow::Delete) | None => Row::new(sight.say(words::DELETE), open),
            });
        };
        let title = self.keys.say(at, reader(sight));
        let content = Content::Menu(list(self.key_rows(at), selected, &row));
        to.view("key", &View::new(Name(title.as_str()), content));
    }

    fn see_problem(
        &self,
        heading: &Heading,
        trouble: Trouble,
        again: Option<&Again>,
        to: &mut Shown<'_>,
        sight: &See<'_>,
    ) {
        let is_missing = self.is_library_missing();
        let is_damaged = matches!(heading, Heading::Damaged(_));
        let (title, heading) = match heading {
            Heading::Words(words) => (self.title(sight.language()), Line::of(words.of(sight.language()))),
            Heading::Damaged(at) => {
                let at = *at;
                let number = at + 1;
                let heading = match sight.language() {
                    Language::English => Line::from_format(format_args!("Button {number} is damaged")),
                    Language::Portuguese => Line::from_format(format_args!("Botão {number} com defeito")),
                };
                (self.keys.say(at, reader(sight)), heading)
            }
        };
        let body = match (trouble.reason, again) {
            _ if is_missing => words::UPDATE_BRINGS_IT,
            _ if is_damaged => words::LEARN_AGAIN,
            (_, Some(Again::Save(Write::New(_) | Write::Learned, _))) => words::STILL_HERE,
            (_, Some(Again::Name(..))) => words::CHOOSE_ANOTHER,
            // The heading says it, or OK does.
            (Reason::Damaged, _) | (_, Some(Again::Send { .. })) => words::NOTHING,
            (reason, _) => reason.words(),
        };
        let action = match again {
            Some(Again::Save(..)) => Some(Action::press(sight.say(common::TRY_AGAIN)).commits()),
            Some(Again::Send { .. }) => Some(Action::press(sight.say(common::TRY_AGAIN)).sends()),
            Some(Again::Name(..)) => Some(Action::press(sight.say(words::TYPE_IT))),
            None if is_damaged => Some(Action::press(sight.say(words::LEARN))),
            None if is_missing => Some(Action::press(sight.say(common::CLOSE))),
            None if trouble.reason == Reason::PinInUse => Some(Action::press(sight.say(words::USE_HERE))),
            None if trouble.line.is_some() => Some(Action::press(sight.say(common::DETAILS))),
            None => None,
        };
        let more = is_damaged.then(|| sight.say(common::DETAILS));
        let holder = self.held_by.as_str();
        let body = match trouble.reason {
            Reason::PinInUse if !holder.is_empty() => Line::from_format(format_args!("{}: {holder}", sight.say(body))),
            _ => Line::of(sight.say(body)),
        };
        let content = message(Icon::Warning, heading.as_str(), body.as_str());
        to.view("problem", &View { action, more, ..View::new(Name(title.as_str()), content) });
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

fn see_kinds(selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
    let row = |at: usize, show: Give<'_>| {
        let kind = Kind::ALL.get(at).copied().unwrap_or(Kind::Any);
        show(Row::new(sight.say(kind.words()), Action::press(sight.say(common::OPEN))).icon(kind.icon()));
    };
    let list = list(Kind::ALL.len(), selected, &row);
    to.view("learn.kind", &View::new(sight.say(words::LEARN_REMOTE), Content::List(list)));
}

fn see_learn(learned: &Learned, selected: usize, wrong: Option<&Words>, to: &mut Shown<'_>, sight: &See<'_>) {
    let send = Action::at_once(sight.say(common::SEND)).sends();
    let row = |at: usize, show: Give<'_>| {
        if at == learned.rows() {
            return show(choice(words::HEAR_AS, sight.options.hear_as, sight));
        }
        let slot = learned.slot(at);
        let is_again = matches!(learned.purpose(), Purpose::Replace(_));
        let name = learned.say(slot, reader(sight));
        show(match learned.heard(slot) {
            Some(_) => Row::new(Name(name.as_str()), send).detail(Detail::Chosen(true)),
            // The one that is there now, which may have any name.
            None if is_again => Row::fact(Name(name.as_str()), ""),
            None if learned.asks(slot).is_some() => Row::fact(name.as_str(), ""),
            None => Row::fact(sight.say(words::ONE_MORE), ""),
        });
    };
    let asks = learned.asks(learned.slot(selected));
    let title = match (wrong, learned.kind()) {
        (Some(wrong), _) => wrong.of(sight.language()),
        _ if learned.has_all() => sight.say(words::ALL_THERE),
        (None, Kind::Air) if asks == Some(Button::Off) => sight.say(words::TURN_IT_OFF),
        (None, Kind::Air) => sight.say(words::SET_AND_TURN_ON),
        (None, _) => sight.say(words::POINT),
    };
    let list = list(learned.rows() + 1, selected, &row);
    let back = Some(sight.say(common::STOP));
    to.view("learn", &View { back, ..View::new(title, Content::List(list)) });
}

fn see_typing(what: Naming, keyboard: &Keyboard, to: &mut Shown<'_>, sight: &See<'_>) {
    let commands = Commands {
        save: sight.say(words::SAVE),
        space: sight.say(words::SPACE),
        erase: sight.say(words::DELETE),
        all: sight.say(words::ALL_OF_IT),
        taken: sight.say(words::IN_USE),
    };
    let (name, title) = match what {
        Naming::New(_) => ("key.name.typing", words::WHICH_BUTTON),
        Naming::Key(_) => ("key.name.typing", words::RENAME),
        Naming::Remote(_) => ("name.typing", words::SAVE_AS),
    };
    to.view(name, &View::new(sight.say(title), Content::Keyboard { keyboard, words: commands }));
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

fn choice<'a, C: Choice>(words: Both, now: C, sight: &See<'a>) -> Row<'a> {
    let change = Action::press(sight.say(common::CHANGE));
    Row::new(sight.say(words), change).detail(Detail::Choice(sight.say(now.words()).into()))
}

/// "86 of 324", or only the number when nobody counted them.
fn of_all(number: u32, total: u32, sight: &See<'_>) -> Line {
    match total {
        0 => Line::from_format(format_args!("{number}")),
        _ => Line::from_format(format_args!("{number} {} {total}", sight.say(Both("of", "de")))),
    }
}

/// As much of a model as one line beside a picture takes. What tells most is who made it, and that comes first.
fn brief(model: &str) -> Line {
    const ROOM: i32 = 80;
    let model = Line::of(model);
    if Weight::Regular.width(model.as_str()) <= ROOM {
        return model;
    }
    let cut = |(end, _)| Line::from_format(format_args!("{}…", model.as_str()[..end].trim_end()));
    let fits = |line: &Line| Weight::Regular.width(line.as_str()) <= ROOM;
    model.as_str().char_indices().rev().map(cut).find(fits).unwrap_or_default()
}

/// "38 kHz", or "38.5 kHz".
fn kilohertz(frequency: u32) -> Line {
    match (frequency / 1000, frequency % 1000 / 100) {
        (whole, 0) => Line::from_format(format_args!("{whole} kHz")),
        (whole, tenths) => Line::from_format(format_args!("{whole}.{tenths} kHz")),
    }
}

/// Of a recording. The receiver hides the carrier, so what this device and Momentum write for it is a guess, and a file
/// cannot say whether somebody chose it.
fn carrier_of(frequency: u32) -> Line {
    let words = kilohertz(frequency);
    if frequency == Held::CARRIER.frequency { Line::from_format(format_args!("{}?", words.as_str())) } else { words }
}

/// Two digits for each byte.
fn hex(number: u32, bits: u32) -> Text<8> {
    let width = 2 * bits.div_ceil(8) as usize;
    Text::from_format(format_args!("{number:0width$X}"))
}

/// The texts of what is known of a signal.
struct Facts {
    all: [(Both, Line); 3],
}

impl Facts {
    fn new(looks: Looks, sight: &See<'_>) -> Self {
        let all = match looks {
            Looks::Known(code) => {
                let protocol = code.protocol();
                [
                    (words::PROTOCOL, Line::of(protocol.name())),
                    (words::ADDRESS, Line::of(hex(code.address(), protocol.address_bits()).as_str())),
                    (words::COMMAND, Line::of(hex(code.command(), protocol.command_bits()).as_str())),
                ]
            }
            Looks::Raw { frequency, lengths } => [
                (words::PROTOCOL, Line::of(sight.say(words::UNKNOWN))),
                (words::TIMINGS, Line::from_format(format_args!("{lengths}"))),
                (words::CARRIER, carrier_of(frequency)),
            ],
            Looks::Broken(Trouble { reason, line }) => {
                let reason =
                    if reason == Reason::Damaged { Line::default() } else { Line::of(sight.say(reason.words())) };
                let line = Line::from_format(format_args!("{}", line.unwrap_or_default()));
                [(words::DAMAGED, reason), (words::LINE, line), (words::LINE, Line::default())]
            }
        };
        Self { all }
    }

    /// Those that say something.
    fn all<'a>(&'a self, sight: &See<'a>) -> ([Fact<'a>; 3], usize) {
        let facts = self.all.each_ref().map(|(name, value)| Fact::new(sight.say(*name), value.as_str()));
        // Only what is wrong with a signal has fewer.
        let count = if facts[2].value.is_empty() { 2 } else { 3 };
        (facts, count)
    }
}
