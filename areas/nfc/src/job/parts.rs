// SPDX-License-Identifier: GPL-3.0-only

//! The works of each part of the area. A part that is loaded has the function of its own name and no other one, so
//! nothing of a work that it does not do gets into it. A condition in one function for all would not do: the compiler
//! keeps the code of every `await` that is written in it.

use oxiflipper_app::Tell;
use oxiflipper_ports::{Near, Stop};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_ui::{Ending, Permit, Work as _};

use super::{Doing, Ports, Trouble, ending};
use crate::{
    Found, Held, Work,
    part::{self, Cut, Every},
};

macro_rules! parts {
    ($on:ident: $($(#[$doc:meta])* $name:ident as $Part:ident { $($work:pat => $does:expr,)+ })+) => {
        $($(#[$doc])*
        ///
        /// It goes on to its end, or until it is told to stop. What there is to say about a failure was told before this
        /// gives its code.
        pub async fn $name<N: Near>(
            work: &Work,
            permit: Option<&Permit>,
            ports: Ports<'_, N>,
            held: &mut Held,
            stop: &Stop,
            tell: &Tell<'_, Found>,
        ) -> Result<(), ProblemCode> {
            let permit = allowed(work, permit)?;
            if held.give_back() && !matches!(work, Work::Open { .. }) {
                tell.fact(Found::Gone).await;
                return Ok(());
            }
            let mut $on = Doing::<_, part::$Part>::new(ports, permit, held, stop, tell);
            let done = match work {
                $($work => $does.await,)+
                _ => return Err(ProblemCode::Unsupported),
            };
            match ending(done, tell).await {
                // Whoever stopped it knows that.
                Ending::Done | Ending::Stopped => Ok(()),
                Ending::Failed(code) => Err(code),
            }
        })+

        /// The work of a part, for whoever has the code of all of them.
        pub async fn work<N: Near>(
            part: u8,
            work: &Work,
            permit: Option<&Permit>,
            ports: Ports<'_, N>,
            held: &mut Held,
            stop: &Stop,
            tell: &Tell<'_, Found>,
        ) -> Result<(), ProblemCode> {
            match part {
                $(part::$Part::NUMBER => $name(work, permit, ports, held, stop, tell).await,)+
                _ => Err(ProblemCode::Unsupported),
            }
        }

        /// Whether a part does this.
        #[allow(unused_variables, reason = "the works are written once, with what they are about")]
        pub(crate) fn does(part: u8, work: &Work) -> bool {
            match part {
                $(part::$Part::NUMBER => match work {
                    $($work => true,)+
                    _ => false,
                },)+
                _ => false,
            }
        }
    };
}

parts! { on:
    /// The first screen, and a tag on the back.
    reads_tags as ReadsTags {
        Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds),
        Work::Sum => on.sum(),
        Work::Throw => on.throw(),
    }
    /// A card with a chip that takes commands, on the back.
    reads_blocks as ReadsBlocks {
        Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds),
        Work::Sum => on.sum(),
    }
    /// A card of another standard on the back.
    reads_others as ReadsOthers {
        Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds),
        Work::Sum => on.sum(),
    }
    /// What a program asks for.
    begins as Begins {
        Work::Begin => on.nothing(),
    }
    /// A file.
    opens as Opens {
        Work::Open { path } => on.open(path),
    }
    /// What tags and cards that only have a number are to people.
    knows_tags as KnowsTags {
        Work::Know { style } => on.know(*style),
    }
    /// What bank cards and cards of transport are to people.
    knows_tickets as KnowsTickets {
        Work::Know { style } => on.know(*style),
    }
    /// What a DESFire is to people.
    knows_desfire as KnowsDesfire {
        Work::Know { style } => on.know(*style),
    }
    /// What a FeliCa is to people.
    knows_felica as KnowsFelica {
        Work::Know { style } => on.know(*style),
    }
    /// More of what tags and cards that only have a number are.
    tells_tags as TellsTags {
        Work::Tell { about, style } => on.tell(*about, *style),
        Work::Uses { level, first, style } => on.uses(*level, *first, *style),
    }
    /// More of what bank cards and cards of transport are.
    tells_tickets as TellsTickets {
        Work::Tell { about, style } => on.tell(*about, *style),
        Work::Uses { level, first, style } => on.uses(*level, *first, *style),
    }
    /// More of what a DESFire is.
    tells_desfire as TellsDesfire {
        Work::Tell { about, style } => on.tell(*about, *style),
        Work::Uses { level, first, style } => on.uses(*level, *first, *style),
    }
    /// More of what a FeliCa is.
    tells_felica as TellsFelica {
        Work::Tell { about, style } => on.tell(*about, *style),
        Work::Uses { level, first, style } => on.uses(*level, *first, *style),
    }
    /// The same of tags and cards that only have a number, for a program.
    facts_of_tags as FactsOfTags {
        Work::Facts { from } => on.facts(*from),
    }
    /// The same of bank cards and cards of transport, for a program.
    facts_of_tickets as FactsOfTickets {
        Work::Facts { from } => on.facts(*from),
    }
    /// The same of a DESFire, for a program.
    facts_of_desfire as FactsOfDesfire {
        Work::Facts { from } => on.facts(*from),
    }
    /// The same of a FeliCa, for a program.
    facts_of_felica as FactsOfFelica {
        Work::Facts { from } => on.facts(*from),
    }
    /// What is in the memory of a tag.
    shows_tags as ShowsTags {
        Work::Show { part, style } => on.show_part(*part, *style),
        Work::List { level, first, style } => on.list(*level, *first, *style),
        Work::Bytes { data, from } => on.bytes(*data, *from),
        Work::Contents { part, from } => on.contents(part.as_str(), *from),
    }
    /// What is in the memory of another card.
    shows_others as ShowsOthers {
        Work::Show { part, style } => on.show_part(*part, *style),
        Work::List { level, first, style } => on.list(*level, *first, *style),
        Work::Bytes { data, from } => on.bytes(*data, *from),
        Work::Contents { part, from } => on.contents(part.as_str(), *from),
    }
    /// A tag in hand waits for a name.
    drafts_tags as DraftsTags {
        Work::Draft => on.draft(),
    }
    /// Another card in hand waits for a name.
    drafts_others as DraftsOthers {
        Work::Draft => on.draft(),
    }
    /// A tag in hand gets a file.
    saves_tags as SavesTags {
        Work::Names { wanted } => on.names(wanted),
        Work::Save { name } => on.save(name.as_str()),
        Work::Keep { path } => on.keep(path),
        Work::Store { path, new, is_numbered } => on.store(path, *new, *is_numbered),
    }
    /// Another card in hand gets a file.
    saves_others as SavesOthers {
        Work::Names { wanted } => on.names(wanted),
        Work::Save { name } => on.save(name.as_str()),
        Work::Keep { path } => on.keep(path),
        Work::Store { path, new, is_numbered } => on.store(path, *new, *is_numbered),
    }
    /// A tag that was made here, or gets other numbers.
    changes_tags as ChangesTags {
        Work::Make { new } => on.make(*new),
        Work::Change { numbers, path } => on.change(numbers, path.as_ref()),
        Work::TakeAny { takes, path } => on.take_any(*takes, path.as_ref()),
        Work::Edit { path, edit } => on.edit(path, edit),
        Work::Undo { path } => on.undo(path),
    }
    /// Another card gets other numbers.
    changes_others as ChangesOthers {
        Work::Make { new } => on.make(*new),
        Work::Change { numbers, path } => on.change(numbers, path.as_ref()),
        Work::TakeAny { takes, path } => on.take_any(*takes, path.as_ref()),
        Work::Edit { path, edit } => on.edit(path, edit),
        Work::Undo { path } => on.undo(path),
    }
    /// The device in the place of a card of type A without commands.
    acts_as_tag as ActsAsTag {
        Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
        Work::Listen { of, seconds } => on.listen(of, *seconds),
    }
    /// The device in the place of a card of type V.
    acts_as_v as ActsAsV {
        Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
    }
    /// The device in the place of a card of which it only has the number.
    acts_as_number as ActsAsNumber {
        Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
    }
    /// Another tag gets what is on the card.
    copies as Copies {
        Work::Look => on.look(),
        Work::Copy { to, password, prepares } => on.copy(*to, *password, *prepares),
        Work::CopyTo { of, over, password } => on.copy_to(of, *over, *password),
    }
    /// What is behind the password of an NTAG, or the key of an Ultralight C.
    unlocks_tags as UnlocksTags {
        Work::Prepare { method, of } => on.prepare(*method, *of),
        Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()),
        Work::OpenIt { of, method, may_lock } => on.open_it(of, *method, *may_lock),
    }
    /// What is behind the password of a SLIX.
    unlocks_slix as UnlocksSlix {
        Work::Prepare { method, of } => on.prepare(*method, *of),
        Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()),
        Work::OpenIt { of, method, may_lock } => on.open_it(of, *method, *may_lock),
    }
    /// What is behind the key of a FeliCa.
    unlocks_felica as UnlocksFelica {
        Work::Prepare { method, of } => on.prepare(*method, *of),
        Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()),
        Work::OpenIt { of, method, may_lock } => on.open_it(of, *method, *may_lock),
    }
    /// Every way in which a card answers, for a program.
    scans as Scans {
        Work::Scan { seconds, scanned } => on.scan(*seconds, scanned.as_ref()),
    }
    /// What only a program asks of a card.
    talks as Talks {
        Work::Talk(exchange) => on.talk(exchange),
        Work::Page { page, write, seconds } => on.page(*page, *write, *seconds),
    }
    /// The device in the place of a FeliCa.
    acts_as_felica as ActsAsFelica {
        Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
    }
    /// The device in the place of a card with a message behind commands.
    acts_as_type_4 as ActsAsType4 {
        Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
    }
    /// What readers and the device said to each other.
    logs as Logs {
        Work::Log { from, language } => on.log(*from, *language),
        Work::SaveLog { name } => on.save_log(name.as_str()),
    }
    /// The rest of the ways in which a card answers that takes commands.
    scans_blocks as ScansBlocks {
        Work::Scan { seconds, scanned } => on.scan(*seconds, scanned.as_ref()),
    }
}

/// What this work may do. What does more than to listen goes on only with its own permit.
fn allowed<'p>(work: &Work, permit: Option<&'p Permit>) -> Result<Option<&'p Permit>, ProblemCode> {
    let permit = permit.filter(|permit| permit.effect() == work.effect());
    if work.effect() > Effect::Listens && permit.is_none() { Err(ProblemCode::Refused) } else { Ok(permit) }
}

/// Any work of the screens, for a program that has the code of all parts as one.
pub(super) async fn whole<N: Near>(
    work: &Work,
    permit: Option<&Permit>,
    ports: Ports<'_, N>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let permit = match allowed(work, permit) {
        Ok(permit) => permit,
        Err(code) => return Ending::Failed(code),
    };
    if held.give_back() && !matches!(work, Work::Open { .. }) {
        tell.fact(Found::Gone).await;
        return Ending::Done;
    }
    ending(all(work, Doing::new(ports, permit, held, stop, tell)).await, tell).await
}

/// What a command of the cable asks of an Ultralight, without any file of it.
pub(super) async fn typed_pages<N: Near>(work: &Work, mut on: Doing<'_, N, part::Pages>) -> Result<(), Trouble> {
    match work {
        Work::Page { page, write, seconds } => on.page(*page, *write, *seconds).await,
        Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds).await,
        Work::Chip => on.chip().await,
        Work::Maker { code } => on.maker(*code).await,
        _ => Err(Trouble::Code(ProblemCode::Unsupported)),
    }
}

/// What a command of the cable does with a card and its file. All of it is far larger than the memory that is left beside a
/// command, so each of these gets into a file of its own, and the card stays with the command from one to the next. Such a
/// command can take more than one work, and has a permit for all of them.
pub mod typed {
    use super::*;
    use crate::job::permit_for;

    macro_rules! works {
        ($on:ident: $($name:ident as $Part:ident { $($work:pat => $does:expr,)+ })+) => {
            $(pub async fn $name<N: Near>(
                work: &Work,
                permit: Option<&Permit>,
                ports: Ports<'_, N>,
                held: &mut Held,
                stop: &Stop,
                tell: &Tell<'_, Found>,
            ) -> Ending {
                let permit = match permit_for(work, permit) {
                    Ok(permit) => permit,
                    Err(code) => return Ending::Failed(code),
                };
                let mut $on = Doing::<_, part::$Part>::new(ports, permit, held, stop, tell);
                let done = match work {
                    $($work => $does.await,)+
                    _ => Err(Trouble::Code(ProblemCode::Unsupported)),
                };
                ending(done, tell).await
            })+

            /// Which of them does something with the card in hand.
            #[derive(Clone, Copy, PartialEq, Eq, Debug)]
            pub enum Typed {
                $($Part,)+
            }

            impl Typed {
                pub fn of(work: &Work, held: &Held) -> Option<Self> {
                    $(if part::does_with::<part::$Part>(work, held) {
                        return Some(Self::$Part);
                    })+
                    None
                }

                /// For whoever has the code of all of them.
                pub async fn perform<N: Near>(
                    self,
                    work: &Work,
                    permit: Option<&Permit>,
                    ports: Ports<'_, N>,
                    held: &mut Held,
                    stop: &Stop,
                    tell: &Tell<'_, Found>,
                ) -> Ending {
                    match self {
                        $(Self::$Part => $name(work, permit, ports, held, stop, tell).await,)+
                    }
                }
            }
        };
    }

    works! { on:
        scans as Scans {
            Work::Scan { seconds, scanned } => on.scan(*seconds, scanned.as_ref()),
        }
        scans_blocks as ScansBlocks {
            Work::Scan { seconds, scanned } => on.scan(*seconds, scanned.as_ref()),
        }
        reads_tags as ReadsTags {
            Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds),
        }
        reads_blocks as ReadsBlocks {
            Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds),
        }
        reads_others as ReadsOthers {
            Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds),
        }
        unlocks_tags as UnlocksTags {
            Work::Prepare { method, of } => on.prepare(*method, *of),
            Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()),
        }
        unlocks_slix as UnlocksSlix {
            Work::Prepare { method, of } => on.prepare(*method, *of),
            Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()),
        }
        unlocks_felica as UnlocksFelica {
            Work::Prepare { method, of } => on.prepare(*method, *of),
            Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()),
        }
        saves_tags as SavesTags {
            Work::Store { path, new, is_numbered } => on.store(path, *new, *is_numbered),
        }
        saves_others as SavesOthers {
            Work::Store { path, new, is_numbered } => on.store(path, *new, *is_numbered),
        }
        opens as Opens {
            Work::Open { path } => on.open(path),
        }
        acts_as_tag as ActsAsTag {
            Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
        }
        acts_as_type_4 as ActsAsType4 {
            Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
        }
        acts_as_v as ActsAsV {
            Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
        }
        acts_as_felica as ActsAsFelica {
            Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
        }
        acts_as_number as ActsAsNumber {
            Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds),
        }
    }
}

async fn all<N: Near>(work: &Work, mut on: Doing<'_, N, Every>) -> Result<(), Trouble> {
    match work {
        Work::Begin => Ok(()),
        Work::Open { path } => on.open(path).await,
        Work::Know { style } => on.know(*style).await,
        Work::Read { ways, goes_on, seconds, .. } => on.read(*ways, *goes_on, *seconds).await,
        Work::Sum => on.sum().await,
        Work::Use { of, language, seconds } => on.be_it(of, *language, *seconds).await,
        Work::Names { wanted } => on.names(wanted).await,
        Work::Save { name } => on.save(name.as_str()).await,
        Work::Keep { path } => on.keep(path).await,
        Work::Draft => on.draft().await,
        Work::Throw => on.throw().await,
        Work::Make { new } => on.make(*new).await,
        Work::Change { numbers, path } => on.change(numbers, path.as_ref()).await,
        Work::TakeAny { takes, path } => on.take_any(*takes, path.as_ref()).await,
        Work::Store { path, new, is_numbered } => on.store(path, *new, *is_numbered).await,
        Work::Edit { path, edit } => on.edit(path, edit).await,
        Work::Undo { path } => on.undo(path).await,
        Work::Facts { from } => on.facts(*from).await,
        Work::Contents { part, from } => on.contents(part.as_str(), *from).await,
        Work::Tell { about, style } => on.tell(*about, *style).await,
        Work::Uses { level, first, style } => on.uses(*level, *first, *style).await,
        Work::Show { part, style } => on.show_part(*part, *style).await,
        Work::List { level, first, style } => on.list(*level, *first, *style).await,
        Work::Bytes { data, from } => on.bytes(*data, *from).await,
        Work::Log { from, language } => on.log(*from, *language).await,
        Work::SaveLog { name } => on.save_log(name.as_str()).await,
        Work::Look => on.look().await,
        Work::Copy { to, password, prepares } => on.copy(*to, *password, *prepares).await,
        Work::CopyTo { of, over, password } => on.copy_to(of, *over, *password).await,
        Work::Prepare { method, of } => on.prepare(*method, *of).await,
        Work::Unlock { secret, risk, of, path } => on.unlock((*secret, *risk, *of), path.as_ref()).await,
        Work::OpenIt { of, method, may_lock } => on.open_it(of, *method, *may_lock).await,
        Work::Listen { of, seconds } => on.listen(of, *seconds).await,
        Work::Scan { seconds, scanned } => on.scan(*seconds, scanned.as_ref()).await,
        Work::Talk(exchange) => on.talk(exchange).await,
        Work::Page { page, write, seconds } => on.page(*page, *write, *seconds).await,
        Work::Field => on.field().await,
        Work::Chip => on.chip().await,
        Work::Room { path } => on.room(path.as_str()).await,
        Work::Maker { code } => on.maker(*code).await,
    }
}
