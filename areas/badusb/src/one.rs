// SPDX-License-Identifier: GPL-3.0-only

//! The part that has one script: it is opened, read, checked, typed, paused and ended here. The list of them, the
//! options and the keyboards are in the first part. A script that is paused stays in the area and in what its work keeps,
//! so the person can go to the list and back while the code changes.

use oxiflipper_design::{Key, Line, Scroll, Signal, Text, Touch, leap, step};
use oxiflipper_protocol::oxi::{BadusbTypeBy, JobFound, ProblemCode, Request};
use oxiflipper_ui::{
    Area as _, Around, CardTrouble, Change, Deed, Door, Ending, Nature, Shown, Sight, Spot, Step, To, Told,
    Wrong as BadAsk,
};

use crate::{
    Badusb, Going, Lost, Screen, Script, Wrong,
    chosen::Choosing,
    is_script,
    keyboards::LayoutName,
    options::{Mine, Options, Way},
    text::Part,
    usual,
    work::{Begins, Checked, Doing, End, Found, Gone, Keys, Order, State, What, Work, is_fault},
};

pub(crate) struct OneScript;

impl Badusb {
    /// What a program said: a file or a text, and with which keyboard.
    fn is_about(&mut self, path: &str, text: &str, layout: &str, options: &Options) -> Result<(), BadAsk> {
        self.script.what = match path {
            "" => Line::whole(text).map(What::Text).ok_or(BadAsk::too_long("text"))?,
            path if is_script(path) => Line::whole(path).map(What::File).ok_or(ProblemCode::NotFound)?,
            _ => return Err(ProblemCode::NotFound.into()),
        };
        let by_hand = LayoutName::whole(layout).ok_or(BadAsk::value("layout"))?;
        self.script.keys = Keys { by_hand, ..usual(options) };
        Ok(())
    }

    /// The file was read whole.
    fn opened(&mut self, options: &mut Options) -> Step {
        if self.script.is_for_keyboard {
            return self.choose(self.script.keyboards());
        }
        let Checked { gone, identity, .. } = &self.script.checked;
        self.script.way = Mine::of(options).way(identity.as_ref());
        self.screen = match gone {
            Some(gone) => {
                // It is said once.
                if !gone.is_own {
                    options.layout = LayoutName::default();
                }
                Screen::LayoutGone(gone.clone())
            }
            None => self.page(),
        };
        Change::Opened.into()
    }

    /// The person said yes to what is on the screen.
    fn run(&mut self, options: &mut Options) -> Step {
        let Script { what, checked, way, .. } = &self.script;
        if let What::File(path) = what {
            options.last = Text::whole(path.as_str()).unwrap_or_default();
        }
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

    /// Goes on with what is paused, or with what waits for the person.
    fn go_on(&mut self, begins: Begins) -> Step {
        let Some(going) = &mut self.going else { return Change::Stay.into() };
        going.order = Order { begins, turn: going.order.turn.wrapping_add(1), ..going.order.clone() };
        // The key of the person comes to the same work, which types on.
        going.state.doing = if begins == Begins::Key { Doing::Types } else { Doing::Starts };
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

    /// How it ended is on the way to the screen since before.
    fn ended(&mut self, code: Option<ProblemCode>, around: &mut Around<'_, '_, Options>) -> Step {
        let line = self.going.as_ref().map_or(0, |going| going.state.line);
        let end = self.going.as_mut().and_then(|going| going.end.take());
        match (end, code) {
            (Some(End::Done), _) | (None, None) => {
                around.did(Deed::RanScript);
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

    fn leave_place(&mut self) -> Step {
        if let Screen::Place { selected, by, .. } = self.screen {
            let selected = self.script.wrongs().position(|wrong| wrong == Wrong::Place(selected)).unwrap_or(0);
            self.screen = Screen::Troubles { selected, by };
        }
        Change::Returned.into()
    }

    fn found_out_of_script(&mut self, found: Found) -> Step {
        match found {
            Found::Piece { at, bytes, length } => {
                let bytes = bytes.get(..length).unwrap_or_default();
                self.script.part.put(usize::try_from(at).unwrap_or(usize::MAX), bytes);
            }
            Found::Trouble(trouble) => self.script.add(trouble),
            Found::Checked(checked) => {
                if let Some(Going { order: Order { way, mine, .. }, .. }) = &self.going {
                    self.script.way = way.unwrap_or_else(|| mine.way(checked.identity.as_ref()));
                }
                self.script.checked = checked;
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
            _ => {}
        }
        Change::Stay.into()
    }
}

impl Door<Badusb> for OneScript {
    fn open(&self, area: &mut Badusb, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let To::File(path) = to else { return None };
        area.open_file(path, around.options)
    }

    fn ask(
        &self,
        area: &mut Badusb,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        match request {
            Request::BadusbCheck(request) => {
                let is_said = area.is_about(request.path, request.text, request.layout, around.options);
                is_said.map_err(|wrong| around.refuses(wrong))?;
                area.screen = Screen::Opening;
                Ok(())
            }
            // There is nothing to type, or two things.
            Request::BadusbType(request) if request.text.is_empty() == request.path.is_empty() => {
                Err(around.refuses(BadAsk::value("text")))
            }
            Request::BadusbType(request) => {
                let is_said = area.is_about(request.path, request.text, request.layout, around.options);
                is_said.map_err(|wrong| around.refuses(wrong))?;
                area.script.is_asked = true;
                area.start(Order {
                    what: area.script.what.clone(),
                    keys: area.script.keys.clone(),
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
                Ok(())
            }
            _ => Err(ProblemCode::Unsupported),
        }
    }

    fn nature(&self, area: &Badusb) -> Nature {
        area.nature()
    }

    fn show(&self, area: &Badusb, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        area.show_script(to, sight);
    }

    fn touch(&self, area: &mut Badusb, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let is_right = touch == Touch::Press(Key::Right);
        let is_down = touch == Touch::Press(Key::Down);
        // What came up with a key goes with it.
        if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        match &mut area.screen {
            Screen::Opening | Screen::Script | Screen::Trouble { by: None } if is_back => area.leave(),
            Screen::Trouble { by: None } if is_ok && area.script.checked.lines == 0 => area.leave(),
            Screen::Script | Screen::Trouble { by: None } if is_ok => area.run(around.options),
            Screen::Script => {
                area.script.scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::Trouble { by } if is_down && area.script.checked.count > 0 => {
                area.screen = Screen::Troubles { selected: 0, by: *by };
                Change::Opened.into()
            }
            Screen::Trouble { by: None } if is_right && area.script.lacks_letters() && !area.script.is_asked => {
                area.choose(area.script.keyboards())
            }
            Screen::Trouble { .. } if is_ok || is_back => area.close(),
            Screen::Troubles { selected, by } if is_ok => match area.script.wrongs().nth(*selected) {
                Some(Wrong::Keyboard) => area.choose(area.script.keyboards()),
                Some(Wrong::Place(at)) => {
                    area.screen = Screen::Place { selected: at, by: *by, scroll: Scroll::down(0) };
                    Change::Opened.into()
                }
                Some(Wrong::More) | None => Change::Stay.into(),
            },
            Screen::Troubles { by, .. } if is_back => {
                area.screen = Screen::Trouble { by: *by };
                Change::Returned.into()
            }
            Screen::Troubles { selected, .. } => {
                // How many more there are is only to be read.
                *selected = leap(*selected, area.script.wrongs().filter(|wrong| *wrong != Wrong::More).count(), touch);
                Change::Moved.into()
            }
            Screen::Place { .. } if is_back => area.leave_place(),
            Screen::Place { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::LayoutGone(_) if is_ok => {
                area.screen = area.page();
                Change::Opened.into()
            }
            Screen::LayoutGone(_) if is_back => area.leave(),
            // The next keyboard takes the place of the one that is gone: that of all scripts, or that of this one.
            Screen::LayoutGone(Gone { is_own: false, .. }) if is_right => area.choose(Choosing::usual_for_script()),
            Screen::LayoutGone(_) if is_right => area.choose(area.script.keyboards()),
            Screen::Taken { selected: 1, .. } if is_ok => {
                let Some(going) = &mut area.going else { return area.close() };
                (going.order.takes_over, going.order.turn) = (true, going.order.turn.wrapping_add(1));
                going.state.doing = Doing::Starts;
                area.screen = Screen::Running;
                Change::Opened.into()
            }
            Screen::Taken { .. } if is_ok || is_back => {
                // One that was paused still is.
                match area.going.as_ref().is_some_and(|going| going.order.begins != Begins::Start) {
                    true => {
                        area.screen = Screen::Paused;
                        Change::Returned.into()
                    }
                    false => area.close(),
                }
            }
            Screen::Taken { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Screen::Running => area.touch_running(is_ok, is_right, around),
            Screen::Paused if is_ok => area.end_it(),
            Screen::Paused if is_right => match &area.going {
                Some(Going { is_changed: false, .. }) => area.go_on(Begins::Pause),
                _ => Change::Stay.into(),
            },
            Screen::Paused if is_back => {
                // It waits in the list, also when the person came from somewhere else.
                area.has_list = true;
                area.leave()
            }
            // Here is where a person sees that the letters on the computer are other ones.
            Screen::Stopped | Screen::Done if is_right && !area.script.is_asked => {
                area.going = None;
                area.choose(area.script.keyboards())
            }
            Screen::Lost(Lost::Layout) if is_ok && !area.script.is_asked => area.choose(area.script.keyboards()),
            Screen::Lost(_) if is_ok || is_back => area.leave_lost(),
            Screen::Stopped | Screen::Done if is_ok || is_back => area.close(),
            _ => Change::Stay.into(),
        }
    }

    fn end(&self, area: &mut Badusb, _: &mut Around<'_, '_, Options>) -> Step {
        if matches!(area.screen, Screen::Stopped | Screen::Done) { area.close() } else { Change::Stay.into() }
    }

    fn stop(&self, area: &mut Badusb, _: &mut Around<'_, '_, Options>) -> Step {
        match &area.screen {
            Screen::Opening => area.leave(),
            Screen::Place { .. } => area.leave_place(),
            // There is no more of it.
            Screen::Script => {
                area.script.checked.size = u32::try_from(area.script.part.end()).unwrap_or(u32::MAX);
                Change::Stay.into()
            }
            Screen::Running if area.script.is_asked => area.end_it(),
            Screen::Running => {
                match &area.going {
                    Some(Going {
                        order, state: State { doing: Doing::AwaitsComputer | Doing::Starts, .. }, ..
                    }) if order.begins == Begins::Start => area.close(),
                    _ => area.pause(),
                }
            }
            _ => Change::Stay.into(),
        }
    }

    fn work(&self, area: &Badusb) -> Option<Work> {
        let Script { what, keys, part, .. } = &area.script;
        match &area.screen {
            Screen::Opening => Some(Work::Open { what: what.clone(), keys: keys.clone() }),
            Screen::Script | Screen::Place { .. } => {
                let from = u32::try_from(part.wants(area.place(), area.script.size())?).ok()?;
                Some(Work::Read { what: what.clone(), from })
            }
            Screen::Running => Some(Work::Type(area.going.as_ref()?.order.clone())),
            _ => None,
        }
    }

    fn begins(&self, area: &mut Badusb, work: &Work) {
        match work {
            Work::Open { .. } => {
                (area.script.part, area.script.checked) = (Part::default(), Checked::default());
                area.script.listed = 0;
            }
            Work::Read { from, .. } => area.script.part.go_to(usize::try_from(*from).unwrap_or(0)),
            Work::Type(Order { begins: Begins::Start, .. }) => area.script.listed = 0,
            _ => {}
        }
    }

    fn heard(&self, area: &mut Badusb, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match told {
            Told::Found(found) => area.found_out_of_script(found),
            Told::Progress { done, .. } => {
                let Some(going) = &mut area.going else { return Change::Stay.into() };
                going.percent = u8::try_from(done / 10).unwrap_or(0).min(100);
                Change::Progress.into()
            }
            Told::Over(ending) => {
                let code = match ending {
                    Ending::Done => None,
                    Ending::Failed(code) => Some(code),
                    Ending::Stopped => return Change::Stay.into(),
                };
                if let (Work::Open { .. } | Work::Read { .. }, Some(code)) = (work, code)
                    && let Some(trouble) = CardTrouble::of(code)
                {
                    return Step::Card(trouble);
                }
                match (work, code) {
                    (Work::Open { .. }, Some(ProblemCode::Invalid)) => area.lose(Lost::Layout),
                    (Work::Open { .. }, None) => area.opened(around.options),
                    (Work::Open { what, .. }, Some(code)) => {
                        if let (What::File(path), ProblemCode::NotFound) = (what, code)
                            && path.as_str() == around.options.last.as_str()
                        {
                            around.options.last = Text::default();
                        }
                        area.lose(Lost::File)
                    }
                    (Work::Read { .. }, Some(_)) => area.lose(Lost::File),
                    (Work::Read { .. }, None) => {
                        let part = &area.script.part;
                        if part.wants(area.place(), area.script.size()).is_some() {
                            // The file is shorter by now.
                            area.script.checked.size = u32::try_from(part.end()).unwrap_or(u32::MAX);
                        }
                        Change::Progress.into()
                    }
                    (Work::Type(_), code) => area.ended(code, around),
                    _ => Change::Stay.into(),
                }
            }
        }
    }

    fn again(&self, _: &mut Badusb, _: &mut Around<'_, '_, Options>) -> Step {
        Change::Opened.into()
    }

    fn fold(&self, area: &Badusb) -> Option<Spot> {
        area.fold()
    }

    fn is_unsaved(&self, area: &Badusb) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a Badusb) -> JobFound<'a> {
        area.found()
    }
}
