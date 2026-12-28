// SPDX-License-Identifier: GPL-3.0-only

//! The parts that the code of the area is in, one of which is loaded at a time. Where the person is and what the page there
//! knows is in [`Diagnostics`], which stays.

use core::marker::PhantomData;

use oxiflipper_design::{Icon, Key, Signal, Text, Touch, View};
use oxiflipper_ports::bench::{self, Refused};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request};
use oxiflipper_ui::{
    Around, At, Both, CardTrouble, Change, Door, Ending, Language, Nature, Returned, Says, Shown, Sight, Spot, Step,
    To, Told, Wrong, words::common,
};

use crate::{
    Diagnostics, Options, Place, Problem, Screen, Work,
    page::{Page, STAY, at_work, fill, icon},
    work::Found,
};

/// The device itself: its log, its memory, its keys, its display and all else that is in the case.
pub(crate) struct Own;

/// What reaches out of it: the radios, the fields, infrared and the cable.
pub(crate) struct Reach;

impl Own {
    pub const PART: u8 = 0;
}

impl Reach {
    pub const PART: u8 = 1;
}

/// What only one part has the code of. All else is in both.
pub(crate) trait Scenes {
    /// Nothing for a screen of the other part.
    fn page(screen: &Screen) -> Option<&dyn Page>;
    fn page_mut(screen: &mut Screen) -> Option<&mut dyn Page>;
    fn ask(
        request: &Request<'_>,
        around: &Around<'_, '_, Options>,
        screen: &mut Screen,
    ) -> Result<(Place, Option<u32>), Wrong>;
}

/// The door of a part.
struct Part<S>(PhantomData<S>);

pub(crate) const COUNT: u8 = 2;

pub(crate) const fn door(part: u8) -> &'static dyn Door<Diagnostics> {
    if part == Reach::PART { &Part::<Reach>(PhantomData) } else { &Part::<Own>(PhantomData) }
}

const FAILED: Both = Both("It did not work", "Não funcionou");
const NO_FIVE_VOLTS: Both = Both("The pins have no 5 V", "Os pinos estão sem 5 V");
const STUCK: Both = Both("It answers, but does not obey", "Responde, mas não obedece");
const WRONG: Both = Both("{} is {}, not {}", "{} é {}, e não {}");
const USED_BY: Both = Both("{} is using it", "{} está usando");

/// What happened, and what the part itself said, or what to do about it.
fn why(problem: &Problem, language: Language) -> (Both, Text<64>) {
    let said = match &problem.refused {
        Some(Refused::Busy(who)) if !who.as_str().is_empty() => fill(USED_BY.of(language), &[&who.as_str()]),
        Some(Refused::Wrong(bench::Wrong { what, measured, expected })) => {
            let number = |number: &u32| Text::<12>::from_format(format_args!("{number:02X}"));
            let (measured, expected) = (number(measured), number(expected));
            fill(WRONG.of(language), &[&what.as_str(), &measured.as_str(), &expected.as_str()])
        }
        Some(Refused::NoFiveVolts) => Text::of(NO_FIVE_VOLTS.of(language)),
        Some(Refused::Stuck) => Text::of(STUCK.of(language)),
        _ => {
            let (heading, body) = advice(problem.code);
            return (heading, Text::of(body.of(language)));
        }
    };
    (FAILED, said)
}

/// What happened, and what to do about it.
const fn advice(code: ProblemCode) -> (Both, Both) {
    match code {
        ProblemCode::NotFound => {
            (Both("Not in this version", "Não nesta versão"), Both("It comes in a later one", "Vem em uma próxima"))
        }
        ProblemCode::Busy => (
            Both("Something else uses it", "Outra coisa está usando"),
            Both("Close it and try again", "Feche e tente de novo"),
        ),
        ProblemCode::TooManyOpen => (Both("It does not open", "Não abre"), common::TOO_MANY),
        ProblemCode::Unsupported => (Both("This device cannot do it", "Este aparelho não faz isso"), Both("", "")),
        _ => (
            Both("It does not answer", "Não responde"),
            Both("Turn the Flipper off and on", "Desligue e ligue o Flipper"),
        ),
    }
}

impl<S: Scenes> Door<Diagnostics> for Part<S> {
    fn open(&self, area: &mut Diagnostics, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        area.place = Place::named(entry)?;
        area.root = area.place;
        area.place.opens(&mut area.screen, row.unwrap_or(0), about, around);
        Some(())
    }

    fn nature(&self, area: &Diagnostics) -> Nature {
        if area.problem.is_some() {
            return at_work(Signal::Failed);
        }
        let nature = S::page(&area.screen).map_or(Nature::STILL, |page| page.nature());
        // A page may say nothing while a person uses it. What a program began always says so, or Back would not stop it.
        let is_for_program = area.limit.is_some_and(|limit| limit > 0) && area.what::<S>().is_some();
        let is_quiet = nature.says == Says::Nothing;
        if is_for_program && is_quiet { Nature { says: Says::Signal(Signal::Waiting), ..nature } } else { nature }
    }

    fn show(&self, area: &Diagnostics, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let Some(problem) = &area.problem else {
            if let Some(page) = S::page(&area.screen) {
                page.show(to, sight);
            }
            return;
        };
        let (heading, body) = why(problem, sight.language());
        let said = icon(Icon::Warning, sight.say(heading), body.as_str());
        let action = area.can_try_again().then(|| oxiflipper_design::Action::press(sight.say(common::TRY_AGAIN)));
        let content = oxiflipper_design::Content::Message(said);
        to.view("problem", &View { action, ..View::new(sight.say(area.place.title()), content) });
    }

    fn touch(&self, area: &mut Diagnostics, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        if area.problem.is_some() {
            if !is_ok && !is_back {
                return Change::Stay.into();
            }
            area.problem = None;
            if is_ok {
                (area.is_over, area.limit) = (false, None);
                return Change::Returned.into();
            }
            // There is nothing to see on a screen that only shows what could not be read.
            return if area.is_over { area.back(around) } else { Change::Returned.into() };
        }
        if is_back && !S::page(&area.screen).is_some_and(|page| page.takes_back()) {
            return area.back(around);
        }
        let then = area.act::<S, _>(STAY, |page| page.touch(touch, is_ok, around));
        area.follow(then, around)
    }

    fn end(&self, area: &mut Diagnostics, around: &mut Around<'_, '_, Options>) -> Step {
        let then = area.act::<S, _>(STAY, |page| page.end(around));
        area.follow(then, around)
    }

    fn stop(&self, area: &mut Diagnostics, _: &mut Around<'_, '_, Options>) -> Step {
        area.rest::<S>().into()
    }

    fn work(&self, area: &Diagnostics) -> Option<Work> {
        let longest = area.limit.or(S::page(&area.screen).and_then(|page| page.longest()));
        area.what::<S>().map(|what| Work { what, longest })
    }

    fn heard(&self, area: &mut Diagnostics, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        if let Told::Over(Ending::Failed(code)) = told
            && let Some(trouble) = CardTrouble::of(code)
        {
            area.rest::<S>();
            // What only looks does it again once the card is back.
            area.is_over = false;
            return Step::Card(trouble);
        }
        let change = match told {
            Told::Progress { done, total } => area.act::<S, _>(Change::Stay, |page| page.progress(done, total)),
            Told::Found(found) => {
                match &found {
                    Found::Refused(why) => area.refused = Some(why.clone()),
                    Found::Cable(look) => {
                        if let Some(who) = &look.user {
                            around.is_held_by(who.as_str());
                        }
                    }
                    _ => {}
                }
                area.act::<S, _>(Change::Stay, |page| page.found(found, around))
            }
            Told::Over(ending) => {
                let refused = area.refused.take();
                let change = area.act::<S, _>(Change::Stay, |page| page.over(ending));
                area.rest::<S>();
                match ending {
                    Ending::Failed(code) if change == Change::Stay => {
                        area.problem = Some(Problem { code, refused });
                        Change::Opened
                    }
                    _ => change,
                }
            }
        };
        change.into()
    }

    fn stopped(&self, area: &mut Diagnostics, _: &Work, done: u32, _: &mut Around<'_, '_, Options>) -> Step {
        area.act::<S, _>(Change::Stay, |page| page.stopped(done)).into()
    }

    fn returned(&self, area: &mut Diagnostics, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        if let Returned::NotOpened(code) = with {
            area.problem = Some(Problem { code, refused: None });
            // The screen under it is as it was.
            return Change::Opened.into();
        }
        area.act::<S, _>(Change::Stay, |page| page.returned(with)).into()
    }

    fn fold(&self, area: &Diagnostics) -> Option<Spot> {
        let is_plain = area.place == area.root && area.what::<S>().is_none() && area.problem.is_none();
        let spot = Spot::new(area.place.whole_name());
        let spot = match S::page(&area.screen).and_then(|page| page.row()) {
            Some(row) => spot.on_row(row),
            None => spot,
        };
        is_plain.then_some(spot)
    }

    fn is_unsaved(&self, _: &Diagnostics) -> bool {
        false
    }

    fn ask(
        &self,
        area: &mut Diagnostics,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        (area.place, area.limit) = S::ask(request, around, &mut area.screen).map_err(|wrong| around.refuses(wrong))?;
        area.root = area.place;
        Ok(())
    }

    fn found<'a>(&self, area: &'a Diagnostics) -> JobFound<'a> {
        S::page(&area.screen).map_or(JobFound::Unknown, |page| page.told())
    }
}
