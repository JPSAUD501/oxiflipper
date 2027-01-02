// SPDX-License-Identifier: GPL-3.0-only

//! What takes memory beside an open area, in the order that it is asked for: `firmware/examples/whole/works.rs`, with the
//! sets of drivers in `firmware/src/platform/sets`. A change there changes its line here. What is forgotten here shows by
//! itself, because nobody asked [`Facts`] for it.

use oxiflipper_archive::WINDOW;
use oxiflipper_script::LEAST_SCRATCH;
use std::alloc::Layout;
use std::error::Error;

use super::facts::{Facts, Found, Maker, ask};
use super::place::{Ask, End};

/// An area with the code of one part, and one of its works. What is under it is no case of its own: that makes room, as
/// soon as this or its works would have none.
#[derive(Clone)]
pub struct Open {
    /// The file of the part, or what is done over it.
    pub name: String,
    pub room: Vec<Ask>,
    /// None for what takes all that there is, and for what a program asks for over the first screen.
    pub code: Option<Ask>,
    /// The first is the order for it.
    pub work: Vec<Ask>,
    /// What has to be left in one piece in the end.
    pub needs: usize,
    /// The work has the cable itself, so no program is there at the same time.
    pub has_cable: bool,
}

/// A part whose work is done by its own code, with ports that are always there.
const PLAIN: [&str; 6] = ["mine", "find", "settings", "connection", "parts", "computer"];

/// The name of the area that a part is of, which its file begins with.
fn area_of(file: &str) -> &str {
    let stem = file.strip_suffix(".mod").unwrap_or(file);
    stem.split_once('-').map_or(stem, |(area, _)| area)
}

/// Whether a module is a part of an area. The others are the commands of programs, and the script engine.
pub fn is_screen(file: &str) -> bool {
    let stem = file.strip_suffix(".mod").unwrap_or(file);
    !stem.ends_with("-commands") && !stem.ends_with("-work") && !stem.starts_with("script_") && !stem.ends_with(".js")
}

/// The first screen of the device and the block of the sessions, which are there from the start and never go.
pub fn always(facts: &Facts) -> Found<Vec<Ask>> {
    let mut always = vec![facts.room("home")?];
    always.extend(facts.held("home")?);
    always.push(facts.raw("whole::platform::link::Memory", End::Low)?);
    Ok(always)
}

/// The future of what goes on while areas come and go.
fn lasting(facts: &Facts, name: &str) -> Found<Ask> {
    Ok(Ask { end: End::Apart, ..facts.made(Maker::Placed, name)? })
}

/// A program that is connected with the cable.
pub fn console(facts: &Facts) -> Found<Ask> {
    lasting(facts, "whole::platform::console::")
}

/// Everything that can be apart at the same time. One role has the cable, and the largest counts. What goes on while a disk
/// is lent is larger than all of it, so that is beside the open area.
pub fn apart(facts: &Facts) -> Found<Vec<Ask>> {
    let role = facts.made(Maker::Placed, "whole::platform::at_cable::")?;
    let role = [console(facts)?, role].into_iter().max_by_key(|ask| ask.layout.size());
    let work = |name: &str| lasting(facts, &format!("whole::works::{name}"));
    let works = [work("lasting_work::{closure#0}")?, work("beacon::")?];
    Ok(role.into_iter().chain(works).collect())
}

/// The first screen does its work behind the lock.
pub fn lock(facts: &Facts) -> Found<Vec<Ask>> {
    // The last one that `in_flash` has is the work of the first screen, and the other two never go on behind a lock.
    Ok(vec![facts.slip("home")?, facts.made(Maker::Placed, "whole::works::in_flash::{closure#2}")?])
}

/// The cable for something else than a program.
fn role(facts: &Facts, piece: &str) -> Found<[Ask; 2]> {
    Ok([lasting(facts, "whole::platform::at_cable::")?, facts.piece(piece)?])
}

/// Everything that is there while the largest work of a part goes on. There is more than one when the part has works with
/// different drivers.
pub fn open(facts: &Facts, file: &str) -> Found<Vec<Open>> {
    let area = area_of(file);
    let future = |name: &str| facts.made(Maker::Placed, &format!("whole::works::{name}::"));
    // Those of 512 places, and for who hears 125 kHz the ones that are longer.
    let rings = || facts.typed_block("whole::platform::sets::Space<512>");
    let long_rings = || facts.typed_block("whole::platform::sets::Space<1024>");
    let buffers = || facts.raw("whole::header::serial::Buffers", End::High);
    let (mut ways, mut is_role) = (Vec::new(), false);
    match area {
        plain if PLAIN.contains(&plain) => ways.push(vec![]),
        "nfc" => ways.push(vec![
            future("nfc")?,
            facts.piece("nfc")?,
            rings()?,
            facts.largest_wait("whole::ports::antenna::begin")?,
        ]),
        "rfid" => ways.push(vec![future("rfid")?, facts.piece("coil")?, long_rings()?]),
        "infrared" => ways.push(vec![future("infrared")?, facts.piece("infrared")?, rings()?]),
        "ibutton" => ways.push(vec![
            future("ibutton")?,
            facts.made(Maker::Kept, "oxiflipper_area_ibutton::doing::Shelf")?,
            facts.piece("contact")?,
            rings()?,
            facts.wait_room("whole::ports::key_pins::KeyPins", "room")?,
        ]),
        // With the speaker, which the person can have with every work that hears.
        "subghz" => ways.push(vec![future("subghz")?, rings()?, facts.typed_block("whole::platform::sets::Samples")?]),
        "files" => {
            let window = Layout::new::<[u8; WINDOW]>();
            let window = ask("window of an archive", window, End::Low);
            let disk = future("disk_of")?;
            // The window is for a packed archive, and the disk for what is in an image.
            if file == "files-unpack.mod" {
                ways.push(vec![future("files")?, window.clone()]);
                ways.push(vec![future("files")?, window, disk]);
            } else {
                ways.push(vec![future("files")?, disk]);
            }
        }
        "login" => {
            is_role = true;
            let mut way = vec![
                future("login")?,
                facts.made(Maker::Kept, "oxiflipper_u2f::hid::Hid")?,
                facts.piece("curve")?,
                facts.wait_room("whole::ports::curve::Curve", "__0")?,
            ];
            way.extend(role(facts, "login-key")?);
            ways.push(way);
        }
        "pins" => match file {
            "pins-wired.mod" => {
                let edges = facts.made(Maker::Shared, "heapless::deque::DequeInner<whole::header::heard::Edge")?;
                ways.push(vec![future("pins")?, facts.piece("chips")?]);
                ways.push(vec![future("pins")?, facts.piece("door")?, edges]);
            }
            "pins-serial.mod" => {
                is_role = true;
                let mut bridge = vec![future("pins")?, facts.piece("bridge")?, buffers()?];
                bridge.extend(role(facts, "adapter")?);
                ways.push(vec![future("pins")?, facts.piece("serial")?, buffers()?]);
                ways.push(bridge);
            }
            _ => ways.push(vec![future("pins")?, facts.made(Maker::Shared, "whole::ports::pins::Ears")?]),
        },
        "badusb" => {
            is_role = true;
            let mut way = vec![future("badusb")?];
            way.extend(role(facts, "keyboard")?);
            ways.push(way);
        }
        "look" => ways.push(vec![future("look")?]),
        "mods" => ways.push(vec![future("mods")?]),
        "update" => {
            let space = facts.made(Maker::Kept, "oxiflipper_update::work::Workspace")?;
            // What only looks goes without it.
            let space = (file != "update.mod").then_some(space);
            ways.push([future("update")?].into_iter().chain(space).collect());
        }
        // What it does before a script runs. What runs one is in `script`.
        "scripts" => ways.push(script(facts)?),
        "diagnostics" => {
            let begun = || facts.made(Maker::Placed, "whole::diagnostics::work::");
            if file == "diagnostics-reach.mod" {
                is_role = true;
                let mut plug = vec![begun()?, facts.piece("bench-reach")?];
                plug.extend(role(facts, "plug")?);
                ways.push(plug);
                ways.push(vec![begun()?, facts.piece("bench-reach")?, rings()?]);
                ways.push(vec![begun()?, facts.piece("bench-air")?, rings()?]);
            } else {
                ways.push(vec![begun()?, facts.piece("bench-own")?]);
            }
        }
        area => {
            return Err(format!("nobody said what the works of {area} take: tools/budget/src/arena/recipes.rs").into());
        }
    }
    let open = ways.into_iter().map(|drivers| {
        let mut room = vec![facts.room(area)?];
        room.extend(facts.held(area)?);
        let has_cable = is_role && drivers.iter().any(|ask| ask.what.starts_with("platform::at_cable"));
        let mut work = vec![facts.slip(area)?];
        work.extend(drivers);
        work.push(facts.work(file)?);
        // Both are seldom there, so this does not stand for the part.
        let is_archive_in_image = area == "files" && work.len() == 5;
        let name = if is_archive_in_image { "a packed archive in a disk image" } else { file };
        Ok(Open { name: name.to_owned(), room, code: Some(facts.code(file)?), work, needs: 0, has_cable })
    });
    open.collect()
}

/// What is there beside the code of its screens before a script gets the widest gap: `firmware/examples/whole/scripts.rs`.
fn script(facts: &Facts) -> Found<Vec<Ask>> {
    let stack = Ask { end: End::High, ..facts.made(Maker::Kept, "whole::stand::Stack<")? };
    Ok(vec![
        facts.made(Maker::Placed, "whole::scripts::work::")?,
        facts.made(Maker::Movable, "whole::scripts::Host")?,
        stack,
    ])
}

/// What a script does besides showing something, as its page says it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Uses {
    Files,
    Pins,
    Radio,
    Typing,
    Image,
}

impl Uses {
    /// What its code comes from, one file after the other.
    const fn pieces(self) -> &'static [&'static str] {
        match self {
            Self::Files | Self::Image => &["script_storage.mod", "script_folders.mod"],
            Self::Pins => &["script_gpio.mod", "script_serial.mod"],
            Self::Radio => &["script_subghz.mod"],
            Self::Typing => &["script_badusb.mod"],
        }
    }
}

const SCREENS: [&str; 4] = ["script_asks.mod", "script_event_loop.mod", "script_screens.mod", "script_views.mod"];

/// What a script has to have for itself, or not even a small one runs.
const LEAST_SCRIPT: usize = 2 * 1024;

/// A script that runs from its own screen, and how much of the widest gap the engine needs: for its halves, and for the
/// largest of what comes for the script one after the other. The screen that shows it is always in the flash, so the code of
/// the others is gone by then.
pub fn runs(facts: &Facts, name: &str, uses: &[Uses]) -> Found<(Open, usize)> {
    let mut open = open(facts, "scripts.mod")?.swap_remove(0);
    // That was for the part.
    open.work.pop();
    let kept = |name: &str| Ok::<_, Box<dyn Error>>(Ask { end: End::High, ..facts.made(Maker::Kept, name)? });
    // As `runs` in `firmware/examples/whole/scripts.rs`.
    let lent = |name: &str| facts.made(Maker::Movable, &format!("oxiflipper_area_scripts::engine::devices::{name}"));
    if uses.contains(&Uses::Files) || uses.contains(&Uses::Image) {
        open.work.push(lent("Stored")?);
    }
    if uses.contains(&Uses::Pins) {
        let drivers = [kept("whole::ports::pins::Kept")?, kept("whole::ports::serial_ear::Ear")?];
        open.work.push(lent("Wired")?);
        open.work.extend(drivers);
    }
    if uses.contains(&Uses::Typing) {
        open.work.push(lent("Typing")?);
    }
    if uses.contains(&Uses::Radio) {
        open.work.push(kept("oxiflipper_subghz::")?);
    }
    if uses.contains(&Uses::Image) {
        open.work.extend([
            kept("oxiflipper_ports::card::desk::Sheet")?,
            facts.made(Maker::Placed, "whole::works::disk_of::")?,
        ]);
    }
    let room = |file: &str| facts.part(file).map(|(code, _)| code);
    // As `Memory::take` in `firmware/src/engine.rs`.
    let mut half = room("script_runner.mod")?;
    for reader in ["script_reader_js.mod", "script_reader_ts.mod"] {
        half = half.max(room(reader)? + LEAST_SCRATCH);
    }
    let mut piece = 0;
    for file in SCREENS.iter().chain(uses.iter().flat_map(|one| one.pieces())) {
        piece = piece.max(room(file)?);
    }
    let engine = half.next_multiple_of(oxiflipper_modules::ALIGN) + piece.next_multiple_of(oxiflipper_modules::ALIGN);
    (open.name, open.code, open.needs) = (name.to_owned(), None, engine + LEAST_SCRIPT);
    Ok((open, engine))
}

/// An app, in the order of `firmware/src/platform/app.rs`. The screen that opened it has lent it the memory of its code.
pub fn app(facts: &Facts, id: &str, memory: usize) -> Found<Open> {
    let mut open = open(facts, "mods.mod")?.swap_remove(0);
    // That was for the part.
    open.work.pop();
    let beside = |name: &str| Ok::<_, Box<dyn Error>>(Ask { end: End::High, ..facts.made(Maker::Kept, name)? });
    open.work.extend([
        beside("oxiflipper_sandbox::shelf::{impl#0}::serve::")?,
        beside("whole::platform::app::{impl#0}::open::")?,
        ask("the app", Layout::from_size_align(memory, oxiflipper_modules::ALIGN)?, End::Low),
        beside("oxiflipper_sandbox::visit::Visit")?,
        beside("whole::voice::Voice")?,
        beside("oxiflipper_sandbox::guest::Guest<")?,
    ]);
    (open.name, open.code) = (id.to_owned(), None);
    Ok(open)
}

/// What a program asks for by name, with its code in a piece of its own: `firmware/src/platform/commands.rs`.
pub fn commands(facts: &Facts) -> Found<Vec<Open>> {
    let bring = || facts.made(Maker::Kept, "whole::pieces::bring::");
    let space = Ask { end: End::High, ..facts.made(Maker::Kept, "oxiflipper_update::work::Workspace")? };
    let asked =
        |name: &str, work| Open { name: name.to_owned(), room: vec![], code: None, work, needs: 0, has_cable: false };
    Ok(vec![
        asked("a command for files", vec![bring()?, facts.piece("storage-command")?]),
        asked("a command for the device", vec![bring()?, facts.piece("device-commands")?]),
        asked("an install by command", vec![bring()?, facts.piece("updating")?, space]),
    ])
}

/// A role of Bluetooth, which is there from when the person turns it on, and how an app looks to who reads it.
fn bluetooth(facts: &Facts) -> Found<Vec<Ask>> {
    let movable = |name: &str| facts.made(Maker::Movable, name);
    Ok(vec![
        movable("oxiflipper_second_core::host::Host")?,
        movable("whole::bluetooth::Pipes")?,
        movable("oxiflipper_second_core::layout::Layout")?,
    ])
}

/// What goes on beside any screen for as long as the person wants it, or comes for a moment. What lasts has no slip: see
/// `Work::Lasts` in `firmware/src/slips.rs`.
pub fn beside(facts: &Facts) -> Found<Vec<(String, Vec<Ask>)>> {
    let work = |name: &str| lasting(facts, &format!("whole::works::{name}"));
    let mut disk = vec![Ask { end: End::High, ..work("lasting_work::{closure#1}")? }];
    disk.extend(role(facts, "disk-at-cable")?);
    let beside = [
        ("5 V on the header", vec![work("lasting_work::{closure#0}")?]),
        ("the beacon", vec![work("beacon::")?]),
        ("the dolphin moves", vec![facts.piece("dolphin")?]),
        ("a disk lent to a computer", disk),
        ("Bluetooth", bluetooth(facts)?),
        ("a module on the header", vec![facts.made(Maker::Movable, "whole::header::modules::Served")?]),
    ];
    let commands = commands(facts)?.into_iter().map(|open| (open.name, open.work));
    Ok(beside.into_iter().map(|(name, asks)| (name.to_owned(), asks)).chain(commands).collect())
}

/// What goes on while areas come and go, and how many of eight of them it is there for.
pub fn lasts(facts: &Facts) -> Found<Vec<(u32, Vec<Ask>)>> {
    let work = |name: &str| lasting(facts, &format!("whole::works::{name}"));
    Ok(vec![
        (2, vec![work("lasting_work::{closure#0}")?]),
        (2, vec![work("beacon::")?]),
        (1, bluetooth(facts)?),
        (1, vec![facts.made(Maker::Movable, "whole::header::modules::Served")?]),
    ])
}

/// What no moment here has, and why. Whoever adds one says what it is.
const ELSEWHERE: &[(Maker, &str, &str)] = &[
    (
        Maker::Placed,
        "whole::works::in_flash::{closure#",
        "a restart, or a part that is brought back, over the first screen",
    ),
    (Maker::Kept, "oxiflipper_app_air::", "beside app-air.piece"),
    (Maker::Kept, "oxiflipper_codes::settings::Settings", "beside app-air.piece"),
    (Maker::Kept, "oxiflipper_app_nfc::", "beside app-nfc.piece"),
    (
        Maker::Kept,
        "oxiflipper_sandbox::shelf::counter::Asked",
        "while the screens ask the mods something, with no app open",
    ),
    (Maker::Kept, "oxiflipper_sandbox::ask::folder::Folder", "while an app shows a folder"),
    (Maker::Kept, "oxiflipper_sandbox::shelf::make::Sorter", "while the list of the mods is made, with no app open"),
    (Maker::Kept, "oxiflipper_sandbox::guest::Screen", "an app that only says what went wrong"),
    (Maker::Kept, "oxiflipper_sandbox::window::Window", "an app that only says what went wrong"),
    (Maker::Kept, "oxiflipper_operations::nfc::files::CardDesk", "a command of a program for cards"),
    (Maker::Kept, "whole::voice::Samples", "while an app plays a sound of its own"),
    (Maker::Kept, "[", "beside app-computer.piece"),
    (Maker::Shared, "whole::header::", "while an app watches the header"),
    (Maker::Movable, "whole::header::modules::Says", "while lines of the log go out on the header"),
];

/// The same for pieces.
const PIECES_ELSEWHERE: &[(&str, &str)] = &[
    ("answers", "a moment of a program that asks the person"),
    ("app-", "a driver of an app, or its role at the cable"),
    ("card-reader", "a role at the cable"),
    ("home", "a moment of the first screen"),
    ("mods-", "before an app opens"),
    ("rows", "a moment of the first screen"),
    ("settings", "as the device starts"),
    ("theme", "a moment of the area of looks"),
    ("-commands", "a command of a program, with a part of its own"),
];

/// A block that no moment has and nobody gave a reason for.
pub fn unknown(facts: &Facts) -> Vec<String> {
    facts.forgotten(
        |maker, name| ELSEWHERE.iter().any(|(by, start, _)| *by == maker && name.starts_with(start)),
        |piece| PIECES_ELSEWHERE.iter().any(|(name, _)| piece.starts_with(name) || piece.ends_with(name)),
    )
}
