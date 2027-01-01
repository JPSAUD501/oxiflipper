// SPDX-License-Identifier: GPL-3.0-only

//! The device as the second step of a login on a computer, by the cable. It says which site asks, and one press answers
//! one question of one site.
//!
//! The messages with the computer and the files are in `protocols/u2f`. The [work](job) goes on for as long as the area
//! is open, so whatever its screen is, a site can ask there.

#![no_std]
#![forbid(unsafe_code)]

pub mod job;
mod words;
mod work;

use oxiflipper_design::{
    Action, Content, Details, Fact, Icon, Key, Message, Name, Picture, Question as Choices, Scroll, Signal, Text,
    Touch, View, step,
    system::{Prompt, Who},
};
use oxiflipper_ports::User;
use oxiflipper_protocol::oxi::{
    LoginResult, LoginResultCertificate, LoginResultState as State, LoginResultTrouble, LoginResultWants, Operation,
    ProblemCode, Reply, Request,
};
use oxiflipper_u2f::{Known, Purpose, Question, Site, Start};
use oxiflipper_ui::{
    Area, Around, At, Both, Card, CardProblem, CardTrouble, Change, Deed, End, Ending, Nature, NoOptions, Says, Shared,
    Shown, Sight, Spot, Stays, Step, Take, Title, To, Told, words::common,
};

use words::*;
pub use work::{Broken, Certificate, Found, Work};

/// The file of the key, for who opens it from the files of the card.
const KEY_FILE: &str = "/ext/u2f/key.u2f";
/// How long "Allowed" stays. The person looks at the computer by then.
const ALLOWED_FOR: u32 = 1000;

#[derive(Stays)]
pub struct Login {
    screen: Screen,
    /// The person took the cable from whoever used it.
    insists: bool,
    is_here: bool,
    /// When the last question came.
    asked_at: u32,
    logins: u32,
    certificate: Certificate,
    /// What the card was in the way with, until the work begins again.
    card: Option<ProblemCode>,
}

#[derive(Stays)]
enum Screen {
    /// Nobody knows yet whether there is a key, a card and a free cable.
    Opening,
    /// Nobody asks for anything.
    Waits(Note),
    About(Scroll),
    Asks(Question),
    /// The person said yes, and the computer does not have the answer yet.
    Answering,
    Done(Purpose),
    Expired {
        /// The cable came out.
        is_lost: bool,
    },
    /// There is no key yet.
    First,
    Making(Start),
    Broken(Broken),
    /// Why it does not open.
    Why(Broken, Scroll),
    /// Whether to make another key in the place of this one.
    Replace {
        why: Broken,
        selected: usize,
    },
    Taken {
        by: User,
        selected: usize,
    },
}

/// Something that happened while nobody asked, until the person saw it.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Note {
    Nothing,
    Called,
    SignedAlone(Site),
}

impl Default for Login {
    fn default() -> Self {
        Self::new(Screen::Opening)
    }
}

impl Login {
    const fn new(screen: Screen) -> Self {
        Self {
            screen,
            insists: false,
            is_here: false,
            asked_at: 0,
            logins: 0,
            certificate: Certificate::Own,
            card: None,
        }
    }

    fn waits(&mut self) {
        self.screen = Screen::Waits(Note::Nothing);
    }

    /// Whether the key is on the cable here, or gets there with no key pressed.
    fn serves(&self) -> bool {
        match &self.screen {
            Screen::Opening
            | Screen::Waits(_)
            | Screen::About(_)
            | Screen::Asks(_)
            | Screen::Answering
            | Screen::Done(_)
            | Screen::Expired { .. } => true,
            Screen::First
            | Screen::Making(_)
            | Screen::Broken(_)
            | Screen::Why(..)
            | Screen::Replace { .. }
            | Screen::Taken { .. } => false,
        }
    }

    fn found(&mut self, found: Found, now: u32) -> Step {
        match found {
            Found::Taken(by) => self.screen = Screen::Taken { by, selected: 0 },
            Found::NoKey => self.screen = Screen::First,
            Found::Broken(why) => self.screen = Screen::Broken(why),
            Found::Card(code) => return self.no_card(code),
            Found::Open { logins, certificate, is_here } => {
                let is_same = self.is_here == is_here;
                (self.logins, self.certificate, self.is_here) = (logins, certificate, is_here);
                match self.screen {
                    // It began again, so whoever asked before does not hear the answer.
                    Screen::Asks(_) | Screen::Answering => self.screen = Screen::Expired { is_lost: false },
                    Screen::Opening => self.waits(),
                    Screen::Waits(_) if !is_same => {}
                    _ => return Change::Stay.into(),
                }
            }
            Found::Here(is_here) => {
                self.is_here = is_here;
                match self.screen {
                    Screen::Waits(_) => {}
                    Screen::Asks(_) | Screen::Answering if !is_here => self.screen = Screen::Expired { is_lost: true },
                    Screen::Expired { is_lost: true } if is_here => self.waits(),
                    _ => return Change::Stay.into(),
                }
            }
            Found::Called => match self.screen {
                // Neither a question nor what was signed without one goes away for this.
                Screen::Asks(_) | Screen::Answering | Screen::Waits(Note::SignedAlone(_)) => {
                    return Change::Stay.into();
                }
                _ => self.screen = Screen::Waits(Note::Called),
            },
            Found::Asks(question) => (self.asked_at, self.screen) = (now, Screen::Asks(question)),
            Found::Expired => match self.screen {
                Screen::Asks(_) | Screen::Answering => self.screen = Screen::Expired { is_lost: false },
                _ => return Change::Stay.into(),
            },
            Found::Done { question, logins } => {
                (self.logins, self.screen) = (logins, Screen::Done(question.purpose));
            }
            Found::SignedAlone { site, logins } => {
                self.logins = logins;
                self.screen = Screen::Waits(Note::SignedAlone(site));
            }
        }
        Change::Opened.into()
    }

    /// Whoever asked before does not hear the answer.
    fn no_card(&mut self, code: ProblemCode) -> Step {
        if !matches!(self.screen, Screen::Making(_)) {
            self.screen = Screen::Opening;
        }
        self.card = Some(code);
        let trouble = CardTrouble::of(code).unwrap_or(CardProblem::Unusable.into());
        Step::Card(trouble.titled(Title::Ours(LOGIN_KEY.into())).saying(KEY_IS_ON_IT))
    }

    /// OK, where the picture has something for it.
    fn ok(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &self.screen {
            Screen::Asks(_) => {
                around.lets(true);
                self.screen = Screen::Answering;
            }
            Screen::Done(_) | Screen::Expired { .. } | Screen::Waits(Note::Called | Note::SignedAlone(_)) => {
                self.waits();
                return Change::Returned.into();
            }
            Screen::First => self.screen = Screen::Making(Start::AsItIs),
            Screen::Broken(Broken::Chip) => self.screen = Screen::Opening,
            Screen::Broken(Broken::Count) => self.screen = Screen::Making(Start::NewCounter),
            Screen::Broken(why) => self.screen = Screen::Replace { why: *why, selected: 0 },
            Screen::Replace { selected: 0, .. } => return self.back(),
            Screen::Replace { .. } => self.screen = Screen::Making(Start::NewKey),
            Screen::Taken { selected: 0, .. } => return Step::Leave,
            Screen::Taken { .. } => (self.insists, self.screen) = (true, Screen::Opening),
            Screen::Opening
            | Screen::Waits(_)
            | Screen::About(_)
            | Screen::Answering
            | Screen::Making(_)
            | Screen::Why(..) => return Change::Stay.into(),
        }
        Change::Opened.into()
    }

    fn back(&mut self) -> Step {
        match self.screen {
            Screen::Waits(Note::Called | Note::SignedAlone(_))
            | Screen::About(_)
            | Screen::Answering
            | Screen::Done(_)
            | Screen::Expired { .. } => self.waits(),
            Screen::Why(why, _) | Screen::Replace { why, .. } => self.screen = Screen::Broken(why),
            _ => return Step::Leave,
        }
        Change::Returned.into()
    }
}

/// How a site is named, when it is not by its address.
fn number(hash: &[u8; 32]) -> Text<16> {
    let [a, b, c, d, ..] = hash;
    Text::from_format(format_args!("{a:02X}{b:02X} {c:02X}{d:02X}"))
}

fn show_message(
    name: &'static str,
    (picture, heading, body): (Picture<'_>, &str, &str),
    (action, more): (Option<Action<'_>>, Option<Both>),
    to: &mut Shown<'_>,
    sight: &Sight<'_, NoOptions>,
) {
    let message = Message { picture, heading, body, progress: None };
    let more = more.map(|words| sight.say(words));
    to.view(name, &View { action, more, ..View::new(sight.say(LOGIN_KEY), Content::Message(message)) });
}

fn show_waits(note: Note, is_here: bool, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let more = (None, Some(DETAILS));
    // What stays until somebody saw it says how to answer it.
    let seen = (Some(Action::press(sight.say(GOT_IT))), Some(DETAILS));
    let key = Picture::Icon(Icon::Key);
    match note {
        Note::Nothing if is_here => {
            show_message("", (key, sight.say(READY), sight.say(LOG_IN_THERE)), more, to, sight);
        }
        Note::Nothing => {
            let words = (Picture::Receiving(Icon::Usb), sight.say(PLUG_IN), sight.say(TO_THE_COMPUTER));
            show_message("", words, more, to, sight);
        }
        Note::Called => show_message("called", (key, sight.say(IT_IS_THIS_ONE), sight.say(CALLED)), seen, to, sight),
        Note::SignedAlone(site) => {
            let unknown;
            let heading = match &site {
                Site::Web(site) => site.domain(),
                Site::Ssh => sight.say(BY_SSH),
                Site::Unknown(hash) => {
                    // The same word in both languages. In portrait there is no room to say that nobody knows it.
                    unknown = Text::<24>::from_format(format_args!("Site {}", number(hash).as_str()));
                    unknown.as_str()
                }
            };
            show_message("alone", (key, heading, sight.say(SIGNED_ALONE)), seen, to, sight);
        }
    }
}

fn show_question(question: &Question, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let known;
    let who = match &question.site {
        // It has no site to name.
        _ if question.purpose == Purpose::OnlyTouch => Who::Cable(sight.say(COMPUTER)),
        Site::Web(site) => Who::Site(site.domain()),
        Site::Ssh => Who::Cable(sight.say(BY_SSH)),
        Site::Unknown(hash) => {
            known = number(hash);
            Who::Unknown { words: sight.say(UNKNOWN_SITE), number: known.as_str() }
        }
    };
    let (name, what, yes) = match question.purpose {
        Purpose::Register => ("add", WANTS_TO_ADD, ADD),
        Purpose::SignIn => ("ask", WANTS_LOGIN, LOG_IN),
        Purpose::OnlyTouch => ("touch", WANTS_A_TOUCH, ALLOW),
    };
    let prompt = Prompt { who, what: sight.say(what), no: sight.say(NO), yes: Action::press(sight.say(yes)).commits() };
    to.prompt(name, &prompt);
}

impl Area for Login {
    const CARD: Card = Card {
        name: "login",
        title: IN_MENU,
        icon: Icon::Key,
        is_in_menu: true,
        entries: &[],
        files: &[".u2f"],
        operations: &[Operation::LoginRead, Operation::LoginOpen],
        guests: &[],
    };
    const ANSWERS: &'static [Operation] = &[Operation::LoginRead, Operation::LoginOpen];
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let is_here = match to {
            To::Screen(At { entry, .. }) => entry.is_empty(),
            To::File(path) => path.eq_ignore_ascii_case(KEY_FILE),
            To::Use(_) | To::Errand(_) => false,
        };
        is_here.then_some(())
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            Screen::Asks(_) => Says::Asking,
            Screen::Waits(Note::Called) => Says::Signal(Signal::Attention),
            Screen::Done(_) => Says::Signal(Signal::Done),
            Screen::Making(_) => Says::Signal(Signal::Working),
            Screen::Broken(_) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match self.screen {
            Screen::Done(Purpose::SignIn | Purpose::OnlyTouch) => Some(End::Screen(ALLOWED_FOR)),
            _ => None,
        };
        Nature {
            says,
            end,
            is_awaited: matches!(self.screen, Screen::Making(_)),
            is_only_for_person: match self.screen {
                Screen::First | Screen::Broken(Broken::Count) => true,
                Screen::Replace { selected, .. } => selected == 1,
                // Whoever was cut off may be another program.
                Screen::Taken { selected, .. } => selected == 1,
                _ => false,
            },
            stays_open: self.serves(),
            ..Nature::STILL
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let title = sight.say(LOGIN_KEY);
        let close = (Some(Action::press(sight.say(CLOSE))), None);
        match &self.screen {
            Screen::Opening => to.view("opening", &View::new(title, Content::Loading(sight.say(OPENING)))),
            Screen::Waits(note) => show_waits(*note, self.is_here, to, sight),
            Screen::About(scroll) => {
                let logins: Text<16> = Text::from_format(format_args!("{}", self.logins));
                let named;
                let certificate = match &self.certificate {
                    Certificate::Own => sight.say(OWN),
                    Certificate::Broken => sight.say(NOT_THE_ONE),
                    Certificate::Card { name, until: None } => name.as_str(),
                    Certificate::Card { name, until: Some(until) } => {
                        named = words::until(name.as_str(), *until, sight.language());
                        named.as_str()
                    }
                };
                let facts = &[
                    Fact::new(sight.say(LOST_WITH_IT), sight.say(NO_COPY)),
                    Fact::new(sight.say(LOGINS), logins.as_str()),
                    Fact::new(sight.say(WORKS_WITH), sight.say(U2F)),
                    Fact::new(sight.say(CERTIFICATE), certificate),
                ];
                to.view("about", &View::new(title, Content::Details(Details { facts, scroll })));
            }
            Screen::Asks(question) => show_question(question, to, sight),
            Screen::Answering => to.view("answering", &View::new(title, Content::Loading(sight.say(ANSWERING)))),
            Screen::Done(purpose) => {
                let check = Picture::Icon(Icon::Check);
                match purpose {
                    Purpose::Register => {
                        show_message("added", (check, sight.say(ADDED), sight.say(ANOTHER_WAY)), close, to, sight);
                    }
                    Purpose::SignIn | Purpose::OnlyTouch => {
                        let words = (check, sight.say(common::ALLOWED), sight.say(GO_ON_THERE));
                        show_message("done", words, (None, None), to, sight);
                    }
                }
            }
            Screen::Expired { is_lost } => {
                let (icon, heading, body) = match is_lost {
                    true => (Icon::Usb, LOST, PLUG_AGAIN),
                    false => (Icon::Clock, common::EXPIRED, DID_NOT_WAIT),
                };
                let words = (Picture::Icon(icon), sight.say(heading), sight.say(body));
                show_message(if *is_lost { "lost" } else { "expired" }, words, close, to, sight);
            }
            Screen::First => {
                let words = (Picture::Icon(Icon::Key), sight.say(MAKE_YOUR_KEY), sight.say(ONLY_HERE));
                let make = Action::press(sight.say(MAKE_IT)).commits();
                show_message("make", words, (Some(make), None), to, sight);
            }
            Screen::Making(_) => to.view("making", &View::new(title, Content::Loading(sight.say(MAKING)))),
            Screen::Broken(why) => {
                let (heading, body) = match why {
                    Broken::Damaged => (DOES_NOT_OPEN, LOGINS_IN_IT),
                    Broken::Count => (COUNT_DOES_NOT_OPEN, LOGINS_STAY),
                    Broken::OtherDevice => (OF_ANOTHER, ITS_CARD_OR_NEW),
                    Broken::UsedUp => (USED_UP, LOGINS_IN_IT),
                    Broken::Chip => (NO_ANSWER, TURN_OFF_AND_ON),
                };
                let action = match why {
                    Broken::Chip => Action::press(sight.say(TRY_AGAIN)),
                    Broken::Count => Action::press(sight.say(COUNT_ANEW)).commits(),
                    Broken::Damaged | Broken::OtherDevice | Broken::UsedUp => Action::press(sight.say(NEW_KEY)),
                };
                let more = why.reason().map(|_| DETAILS);
                let words = (Picture::Icon(Icon::Warning), sight.say(heading), sight.say(body));
                show_message("broken", words, (Some(action), more), to, sight);
            }
            Screen::Why(why, scroll) => {
                let facts = &[Fact::new(sight.say(REASON), why.reason().map_or("", |reason| sight.say(reason)))];
                to.view("broken.details", &View::new(title, Content::Details(Details { facts, scroll })));
            }
            Screen::Replace { selected, .. } => {
                // Held, because the logins of the old one are gone with it.
                let answers = &[Action::press(sight.say(KEEP)), Action::hold(sight.say(MAKE)).commits()];
                let (words, selected) = (sight.say(LOGINS_STOP), *selected);
                let question =
                    Choices { icon: Icon::Shield, thing: Name(sight.say(LOGIN_KEY)), words, by: "", answers, selected };
                to.view("replace", &View::new(sight.say(MAKE_ANOTHER), Content::Question(question)));
            }
            Screen::Taken { by, selected } => {
                let take = Take { by: by.as_str(), selected: *selected, sends: false };
                Shared::Cable.ask("taken", take, to, sight.language());
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if touch == Touch::Press(Key::Back) {
            return self.back();
        }
        if is_ok {
            return self.ok(around);
        }
        let is_down = touch == Touch::Press(Key::Down);
        match &mut self.screen {
            Screen::About(scroll) | Screen::Why(_, scroll) => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Screen::Taken { selected, .. } | Screen::Replace { selected, .. } => {
                *selected = step(*selected, 2, touch);
                return Change::Moved.into();
            }
            Screen::Waits(_) if is_down => self.screen = Screen::About(Scroll::default()),
            Screen::Broken(why) if is_down && why.reason().is_some() => {
                self.screen = Screen::Why(*why, Scroll::default());
            }
            Screen::Waits(Note::Called | Note::SignedAlone(_)) | Screen::Done(Purpose::SignIn | Purpose::OnlyTouch)
                if matches!(touch, Touch::Press(_)) =>
            {
                self.waits();
                return Change::Returned.into();
            }
            _ => return Change::Stay.into(),
        }
        Change::Opened.into()
    }

    fn end(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.waits();
        Change::Returned.into()
    }

    fn stop(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.screen {
            Screen::Asks(_) => {
                around.lets(false);
                self.waits();
            }
            Screen::Making(Start::AsItIs) => self.screen = Screen::First,
            Screen::Making(Start::NewCounter | Start::NewKey) => self.screen = Screen::Opening,
            _ => return Step::Leave,
        }
        Change::Returned.into()
    }

    fn work(&self) -> Option<Work> {
        match self.screen {
            Screen::Making(start) => Some(Work::Make { start }),
            _ => self.serves().then_some(Work::Serve { insists: self.insists }),
        }
    }

    fn begins(&mut self, _: &Work) {
        self.card = None;
    }

    fn heard(&mut self, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Progress { .. } => return Change::Stay.into(),
            Told::Found(found) => {
                // A program that only looks for a person did not log in anywhere.
                if matches!(&found, Found::Done { question, .. } if question.purpose != Purpose::OnlyTouch) {
                    around.did(Deed::LoggedIn);
                }
                return self.found(found, around.now);
            }
            // The key is there now, or is about to say what is wrong with it.
            Told::Over(Ending::Done) if matches!(self.screen, Screen::Making(_)) => self.screen = Screen::Opening,
            Told::Over(Ending::Failed(code)) if CardTrouble::of(code).is_some() => return self.no_card(code),
            Told::Over(Ending::Failed(_)) => self.screen = Screen::Broken(Broken::Chip),
            // Somebody ended it from outside, and without it there is nothing here.
            Told::Over(Ending::Done | Ending::Stopped) => return Step::Leave,
        }
        Change::Opened.into()
    }

    fn fold(&self) -> Option<Spot> {
        Some(Spot::new("login"))
    }

    /// The key is on the card, and a question comes again.
    fn is_unsaved(&self) -> bool {
        false
    }

    /// It opens as for the person. Whatever is wrong is on its screen, and in what `login.read` says.
    fn ask(&mut self, request: &Request<'_>, _: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        match request {
            Request::LoginOpen => Ok(()),
            _ => Err(ProblemCode::Unsupported),
        }
    }

    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        // Whoever opened it hears the same.
        if !matches!(request, Request::LoginRead | Request::LoginOpen) {
            return false;
        }
        let mut result = LoginResult { logins: self.logins, ..LoginResult::default() };
        let (known, until): (Text<16>, Text<16>);
        match &self.certificate {
            Certificate::Own => {}
            Certificate::Broken => result.certificate = LoginResultCertificate::FromCardBroken,
            Certificate::Card { until: date, .. } => {
                result.certificate = LoginResultCertificate::FromCard;
                if let Some((year, month, day)) = date {
                    until = Text::from_format(format_args!("{year:04}-{month:02}-{day:02}"));
                    result.certificate_until = until.as_str();
                }
            }
        }
        result.state = match &self.screen {
            _ if let Some(code) = self.card => {
                result.trouble = of_card(code);
                State::Broken
            }
            Screen::Opening | Screen::Making(_) => State::Opening,
            Screen::First => State::NoKey,
            Screen::Taken { .. } => State::InUse,
            Screen::Broken(why) | Screen::Why(why, _) | Screen::Replace { why, .. } => {
                result.trouble = why.for_program();
                State::Broken
            }
            Screen::Asks(Question { purpose, site }) => {
                result.asked_ago_ms = now.wrapping_sub(self.asked_at);
                (result.wants, result.site) = match (purpose, site) {
                    (Purpose::OnlyTouch, _) => (LoginResultWants::ATouch, ""),
                    (purpose, site) => {
                        known = match site {
                            Site::Unknown(hash) => number(hash),
                            _ => Text::default(),
                        };
                        let wants = match purpose {
                            Purpose::Register => LoginResultWants::ToAddThisKey,
                            _ => LoginResultWants::ToLogIn,
                        };
                        let site = match site {
                            Site::Web(site) => site.domain(),
                            Site::Ssh => "ssh",
                            Site::Unknown(_) => known.as_str(),
                        };
                        (wants, site)
                    }
                };
                State::Asks
            }
            _ if self.is_here => State::Ready,
            _ => State::NoComputer,
        };
        give(match request {
            Request::LoginOpen => Reply::LoginOpen(result),
            _ => Reply::LoginRead(result),
        });
        true
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const OTHER: Site = Site::Unknown([
            0x4F, 0x2A, 0x91, 0xC0, 0x4F, 0x2A, 0x91, 0xC0, 0x4F, 0x2A, 0x91, 0xC0, 0x4F, 0x2A, 0x91, 0xC0, 0x4F, 0x2A,
            0x91, 0xC0, 0x4F, 0x2A, 0x91, 0xC0, 0x4F, 0x2A, 0x91, 0xC0, 0x4F, 0x2A, 0x91, 0xC0,
        ]);
        let site = Known::new("github.com").map_or(Site::Ssh, Site::Web);
        let ready = |screen| Self { is_here: true, logins: 128, ..Self::new(screen) };
        let asks = |purpose, site| ready(Screen::Asks(Question { purpose, site }));
        let about = |certificate, at| Self { certificate, ..ready(Screen::About(Scroll::down(at))) };

        give("", Self::new(Screen::Waits(Note::Nothing)));
        give("ready", ready(Screen::Waits(Note::Nothing)));
        give("", asks(Purpose::SignIn, site));
        give("unknown", asks(Purpose::SignIn, OTHER));
        give("ssh", asks(Purpose::SignIn, Site::Ssh));
        give("", asks(Purpose::Register, site));
        give("unknown", asks(Purpose::Register, OTHER));
        give("ssh", asks(Purpose::Register, Site::Ssh));
        give("", asks(Purpose::OnlyTouch, OTHER));
        give("", ready(Screen::Answering));
        give("", ready(Screen::Done(Purpose::SignIn)));
        give("", ready(Screen::Done(Purpose::Register)));
        give("", ready(Screen::Expired { is_lost: false }));
        give("", Self::new(Screen::Expired { is_lost: true }));
        give("", ready(Screen::Waits(Note::Called)));
        give("", ready(Screen::Waits(Note::SignedAlone(site))));
        give("unknown", ready(Screen::Waits(Note::SignedAlone(OTHER))));
        give("ssh", ready(Screen::Waits(Note::SignedAlone(Site::Ssh))));

        give("", about(Certificate::Own, 0));
        give("end", about(Certificate::Own, i32::MAX));
        let theirs = Certificate::Card { name: Text::of("Flipper Zero U2F"), until: Some((2031, 12, 12)) };
        give("their-certificate", about(theirs, i32::MAX));
        give("broken-certificate", about(Certificate::Broken, i32::MAX));

        give("", Self::new(Screen::Opening));
        give("", Self::new(Screen::First));
        give("", Self::new(Screen::Making(Start::AsItIs)));
        give("", Self::new(Screen::Broken(Broken::Damaged)));
        give("count", Self::new(Screen::Broken(Broken::Count)));
        give("other-flipper", Self::new(Screen::Broken(Broken::OtherDevice)));
        give("used-up", Self::new(Screen::Broken(Broken::UsedUp)));
        give("chip", Self::new(Screen::Broken(Broken::Chip)));
        give("", Self::new(Screen::Replace { why: Broken::Damaged, selected: 0 }));
        give("make", Self::new(Screen::Replace { why: Broken::Damaged, selected: 1 }));
        give("", Self::new(Screen::Why(Broken::Damaged, Scroll::default())));
        give("count", Self::new(Screen::Why(Broken::Count, Scroll::default())));
        give("other-flipper", Self::new(Screen::Why(Broken::OtherDevice, Scroll::default())));
        give("", Self::new(Screen::Taken { by: User::of("oxi on laptop"), selected: 0 }));
    }
}

impl Broken {
    /// What the details say, where they say more than the screen.
    const fn reason(self) -> Option<Both> {
        match self {
            Self::Damaged => Some(DAMAGED),
            Self::Count => Some(COUNT_FROM_TODAY),
            Self::OtherDevice => Some(OTHER_DEVICE),
            Self::UsedUp | Self::Chip => None,
        }
    }

    const fn for_program(self) -> LoginResultTrouble {
        match self {
            Self::Damaged => LoginResultTrouble::Damaged,
            Self::Count => LoginResultTrouble::Count,
            Self::OtherDevice => LoginResultTrouble::OtherFlipper,
            Self::UsedUp => LoginResultTrouble::UsedUp,
            Self::Chip => LoginResultTrouble::Chip,
        }
    }
}

const fn of_card(code: ProblemCode) -> LoginResultTrouble {
    match code {
        ProblemCode::NoCard => LoginResultTrouble::NoCard,
        ProblemCode::Full | ProblemCode::FolderFull => LoginResultTrouble::CardFull,
        ProblemCode::CardLocked | ProblemCode::InTheWay => LoginResultTrouble::CardLocked,
        _ => LoginResultTrouble::CardNotRead,
    }
}
