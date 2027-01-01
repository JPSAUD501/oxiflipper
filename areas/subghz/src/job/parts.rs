// SPDX-License-Identifier: GPL-3.0-only

//! The works of each part of the area. A part that is loaded has the function of its own name and no other one, so
//! nothing of a work that it does not do gets into it. A condition in one function for all would not do: the compiler
//! keeps the code of every `await` that is written in it.

use oxiflipper_app::Tell;
use oxiflipper_ports::{Permit, Stop, apart};
use oxiflipper_protocol::oxi::ProblemCode;

use super::{Doing, Tools};
use crate::part::{self, Cut};
use crate::{DRAFT, Found, Held, Origin, Sending, Stream, What, Work};

macro_rules! works {
    ($on:ident: $(#[$doc:meta])* $name:ident { $($work:pat => $does:expr,)+ }) => {
        $(#[$doc])*
        ///
        /// It goes on to its end, or until it is told to stop. What there is to say about a failure was told before this
        /// gives its code.
        pub async fn $name<P: Permit>(
            work: &Work,
            tools: Tools<'_, P>,
            held: &mut Held,
            stop: &Stop,
            tell: &Tell<'_, Found>,
        ) -> Result<(), ProblemCode> {
            let mut $on = Doing { tools, held, stop, tell };
            let done = match work {
                $($work => apart(|| $does).await,)+
                _ => return Err(ProblemCode::Unsupported),
            };
            match done {
                Ok(Err(trouble)) => Err(trouble.tell(tell).await),
                // Stopped, or done.
                _ => Ok(()),
            }
        }
    };
}

macro_rules! parts {
    ($on:ident: $($(#[$doc:meta])* $name:ident as $Part:ident { $($work:pat => $does:expr,)+ })+) => {
        $(works! { $on:
            $(#[$doc])*
            $name { $($work => $does,)+ }
        })+

        /// The work of a part, for whoever has the code of all of them.
        pub async fn work<P: Permit>(
            part: u8,
            work: &Work,
            tools: Tools<'_, P>,
            held: &mut Held,
            stop: &Stop,
            tell: &Tell<'_, Found>,
        ) -> Result<(), ProblemCode> {
            match part {
                $(part::$Part::NUMBER => $name(work, tools, held, stop, tell).await,)+
                _ => Err(ProblemCode::Unsupported),
            }
        }

        /// Whether a part does this.
        #[allow(unused_variables, reason = "the works are written once, with what they are about")]
        pub fn does(part: u8, work: &Work) -> bool {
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
    /// The first screen, and the list that the last time left.
    begins as Begins {
        Work::LookBack => on.look_back(),
        Work::Recall => on.recall(),
        Work::StartOver => on.start_over(),
    }
    /// The list of what is heard.
    hears as Hears {
        Work::Listen(how) => on.listen::<true>(how),
        Work::Remove(at) => on.remove(*at),
    }
    /// One of that list.
    finds as Finds {
        Work::Listen(how) => on.listen::<false>(how),
        Work::Open { what: What::Heard(at) } => on.open_heard(*at),
        Work::Send(how @ Sending { what: What::Heard(at), .. }) => on.send_heard(how, *at),
    }
    /// The names that one that was heard may get.
    names as Names {
        Work::Listen(how) => on.listen::<false>(how),
        Work::LookForNames { word, when } => on.look_for_names(word, *when),
        Work::Open { what: What::Heard(at) } => on.open_heard(*at),
    }
    /// The name of a recording.
    names_recording as NamesRecording {
        Work::Listen(how) => on.listen::<false>(how),
        Work::LookForNames { word, when } => on.look_for_names(word, *when),
        Work::Save { what: What::Draft, name } => on.name_draft(name.as_str()),
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_file(what),
    }
    /// All that is known of one that was heard.
    tells as Tells {
        Work::Listen(how) => on.listen::<false>(how),
        Work::Open { what: What::Heard(at) } => on.open_heard(*at),
        Work::Watch(how) => on.watch(how),
    }
    /// What is heard, and where.
    sets as Sets {
        Work::Listen(how) => on.listen::<false>(how),
        Work::ReadOwn => on.read_own(),
        Work::ReadLists => on.read_lists(),
    }
    /// A recording while it goes on.
    records as Records {
        Work::Record(how) => on.record(how, DRAFT, None),
        Work::ReadOwn => on.read_own(),
        Work::ReadLists => on.read_lists(),
    }
    /// What is in a recording.
    looks_inside as LooksInside {
        Work::Listen(how) => on.listen::<false>(how),
        Work::Decode { what, .. } => on.decode(what),
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_file(what),
    }
    /// A saved remote, and the list of them.
    opens as Opens {
        Work::List { folder } => on.list(folder.as_str()),
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_any(what),
        Work::Send(how) => on.send_file(how),
    }
    /// The counter of a saved remote.
    counts as Counts {
        Work::Change { path, to } => on.change(path, to),
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_file(what),
    }
    /// A new remote.
    makes as Makes {
        Work::Roll { model, typed } => on.roll(*model, *typed),
        Work::LookForNames { word, when } => on.look_for_names(word, *when),
        Work::Save { what: What::New { model, numbers }, name } => on.save_new(*model, numbers, name.as_str()),
    }
    /// How a receiver learns a remote.
    teaches as Teaches {
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_file(what),
        Work::Send(how) => on.send_file(how),
    }
    /// What the old remote has to say for that.
    learns as Learns {
        Work::Learn(how) => on.learn(how),
    }
    /// Which of those on the card the old remote is.
    chooses as Chooses {
        Work::Others { maker, path } => on.look_for_others(maker.key(), path.as_str()),
    }
    /// The search for a frequency, and the repeater.
    searches as Searches {
        Work::Find(how) => on.find(how),
        Work::Repeat(how) => on.repeat(how),
        Work::ReadOwn => on.read_own(),
    }
    /// A program sends.
    sends_for_program as SendsForProgram {
        Work::Send(how) => on.send_file(how),
    }
    /// A program listens.
    hears_for_program as HearsForProgram {
        Work::Listen(how) => on.catch(how),
        Work::Keep { path, from: Origin::Air(how) } => on.catch_to(path.as_str(), how),
    }
    /// A program looks into a recording.
    decodes_for_program as DecodesForProgram {
        Work::Decode { what, opens } => on.decode_and_open(what, *opens),
        Work::Keep { path, from: Origin::Recording { path: from, which } } => {
            on.keep_from(path.as_str(), from.as_str(), *which)
        },
    }
    /// A program makes a remote.
    makes_for_program as MakesForProgram {
        Work::Create { path, model, given, is_numbered } => on.create(path, *model, given, *is_numbered),
    }
    /// A program asks how the radio is, or uses what has no file.
    looks_for_program as LooksForProgram {
        Work::Find(how) => on.find(how),
        Work::Repeat(how) => on.repeat(how),
        Work::Watch(how) => on.say_all(how),
        Work::ReadRegion => on.read_region(),
        Work::ReadLists => on.read_lists(),
        Work::ChangeLists(edit) => on.change_lists(*edit),
    }
    /// Brings the card to all of the list.
    settles as Settles {
        Work::Settle { saves_all } => on.settle(*saves_all),
        Work::Remove(at) => on.remove(*at),
        Work::LookBack => on.look_back(),
    }
    /// What went wrong, and what to do about it.
    fails as Fails {
        Work::Listen(how) => on.listen::<false>(how),
    }
    /// The recording that has no name yet.
    drafts as Drafts {
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_file(what),
        Work::Send(how) => on.send_file(how),
    }
    /// Gives one that was heard its name.
    saves as Saves {
        Work::Save { what: What::Heard(at), name } => on.save_heard(*at, name.as_str()),
    }
    /// All that is known of one that is on the card.
    tells_saved as TellsSaved {
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_any(what),
        Work::Watch(how) => on.watch(how),
    }
    /// How the radio is set.
    tunes as Tunes {
        Work::Listen(how) => on.listen::<false>(how),
        Work::ReadLists => on.read_lists(),
        Work::ChangeLists(edit) => on.change_lists(*edit),
        Work::ReadRegion => on.read_region(),
        Work::Watch(how) => on.watch(how),
    }
    /// A program reads a file or changes it.
    reads_for_program as ReadsForProgram {
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_any(what),
        Work::Change { path, to } => on.change(path, to),
    }
    /// A program records.
    records_for_program as RecordsForProgram {
        Work::RecordTo { how, path, seconds } => on.record(how, path.as_str(), Some(*seconds)),
    }
    /// A program makes a file of what it has already.
    writes_for_program as WritesForProgram {
        Work::Make { path, radio, code } => on.make(path.as_str(), radio, code),
        Work::Encrypt { path, from, start, is_numbered } => on.encrypt(path, from.as_str(), *start, *is_numbered),
    }
    /// A program asks which remotes there are, and how a receiver learns one.
    teaches_for_program as TeachesForProgram {
        Work::LookForKeys(brand) => on.look_for_keys(*brand),
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_file(what),
    }
}

works! { on:
    /// What a command of a terminal asks for, which has no screen and is no part.
    work_commands {
        Work::Send(how) => on.send_file(how),
        Work::Watch(how) => on.watch(how),
        Work::Open { what: what @ (What::File(_) | What::Draft) } => on.open_any(what),
        Work::Follow { from: Stream::Air(setting), gives } => on.follow(setting, *gives),
        Work::Follow { from: Stream::File(path), gives } => on.follow_file(path.as_str(), *gives),
        Work::LookForMakers => on.look_for_makers(),
        Work::Encrypt { path, from, start, is_numbered } => on.encrypt(path, from.as_str(), *start, *is_numbered),
    }
}
