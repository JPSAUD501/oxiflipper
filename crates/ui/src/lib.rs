// SPDX-License-Identifier: GPL-3.0-only

//! What every screen runs in, and what an area is written against: keys and time go in, pictures and work to do come
//! out. Nothing here knows the hardware, so the firmware and the simulator run the same code. The screens themselves are
//! in `areas`, each area in a crate of its own.

#![no_std]
#![forbid(unsafe_code)]

mod app;
mod area;
mod arrows;
mod beside;
mod cases;
mod condition;
mod decimal;
mod dolphin;
mod door;
mod facts;
mod favorites;
mod fingers;
mod gate;
mod guards;
mod guests;
pub mod keys;
mod leads;
mod loading;
mod lock;
mod look;
mod memory;
mod naming;
mod note;
mod opening;
pub mod options;
mod own;
#[doc(hidden)]
pub mod pairs;
mod sdcard;
mod seat;
pub mod settings;
mod shell;
mod shown;
mod system;
mod taken;
mod ticket;
mod window;
pub mod words;
mod work;

pub use app::{App, Change, Device, End, MemoryIs, Nature, Says, Wish};
pub use area::{
    Answer, Area, Around, At, Backdrop, Card, Entry, Errand, Kinds, Pick, Planned, Returned, Route, Sight, Spot, Step,
    Thing, Title, To, Wrong,
};
pub use arrows::{Arrow, Arrows, AtHome};
pub use beside::{Beside, Goes, Lasted, Lasting, Marks};
pub use cases::{Block, Cases, Kind, Label, OfAll, Opened, Packs, Row, Shape, Shapes, Sort, mark_of, sort};
pub use condition::{Condition, Date, Half, Programs};
pub use decimal::Decimal;
pub use dolphin::{Deed, Dolphin, Group, Mood};
pub use door::{Door, Whole};
pub use facts::{MenuFacts, say_level};
pub use favorites::{Edit, Favorites, Target};
pub use gate::{Gate, Gated, Like, NoScreens, Of, Part};
pub use guests::{Arrival, Everything, Guest, Posed, Rank, Reply, Yes};
pub use leads::{ErrandKind, Lead};
pub use loading::Loading;
pub use lock::{Answer as PasscodeAnswer, Code, Erase, Erased, LockRecord, Tries, Unreadable};
pub use look::Look;
pub use memory::{Both as BothBlocks, Found, KeptPath, Library, Memory, NotHere, PartId, Typed, Wanted};
pub use naming::{NewNames, first_free};
pub use note::{Note, Now, Remark, Sign};
pub use opening::{Problem, Reason, Said};
pub use options::{Choice, Groups, NoOptions, Options};
pub use oxiflipper_app::Needs;
pub use oxiflipper_packed as packed;
pub use oxiflipper_protocol::{REFUSED_FOR, Written};
pub use oxiflipper_stays::Stays;
pub use sdcard::{BadCard, CardProblem, CardTrouble, SdCard, card_code};
pub use settings::Settings;
pub use shell::{Has, LENT_PICTURE, LentPicture, Lets, Shell, Unchanged, Waited};
pub use shown::{Known, Shown};
pub use system::{Begun, OPEN, System};
pub use taken::{Shared, Take};
pub use ticket::Ticket;
pub use window::Window;
pub use words::{Both, Language, Spoken, Voice, Words};
pub use work::{By, Ending, NoWork, Order, Permit, Place, Program, Told, Work};
/// What [`areas!`] says of the design and of the protocol, so that a registry needs neither.
#[doc(hidden)]
pub use {
    cases::have_own_marks,
    gate::{About, gate_of, resident_gate_of},
    leads::{PackedCard, Unpacked, are_apart, leads_somewhere, write_area},
    oxiflipper_packed::{Rows, packed},
    oxiflipper_protocol::oxi,
    seat::{Front, Seat},
    system::{Make, Registry, Scene, Scenes, With, does_in, gave_in, is_name, lasting_in},
};
