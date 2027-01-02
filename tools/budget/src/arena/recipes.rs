// SPDX-License-Identifier: GPL-3.0-only

//! What takes memory beside an open area, in the order that it is asked for: `firmware/examples/whole/works.rs`, with the
//! sets of drivers in `firmware/src/platform/sets`. A change there changes its line here. What is forgotten here shows by
//! itself, because nobody asked [`Facts`] for it.

use oxiflipper_archive::WINDOW;
use oxiflipper_script::Language;
use std::alloc::Layout;

use super::facts::{Facts, Found, Maker, ask};
use super::place::{Ask, End};

/// An area with the code of one part, and one of its works.
pub struct Open {
    /// The file of the part.
    pub file: String,
    /// What is on top of another area has the room of that under it, because that waits for what this finds.
    pub under: Vec<Ask>,
    pub room: Vec<Ask>,
    /// An app that is open has the memory of the screen that opened it.
    pub code: Option<Ask>,
    pub work: Vec<Ask>,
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
    always.push(facts.raw("whole::platform::link::Memory", End::Low, false)?);
    Ok(always)
}

/// A program that is connected with the cable.
pub fn console(facts: &Facts) -> Found<Ask> {
    facts.made(Maker::Placed, "whole::platform::console::")
}

/// The first screen does its work behind the lock.
pub fn lock(facts: &Facts) -> Found<Vec<Ask>> {
    // The last one that `in_flash` has is the work of the first screen, and the other two never go on behind a lock.
    Ok(vec![facts.slip("home")?, facts.made(Maker::Placed, "whole::works::in_flash::{closure#2}")?])
}

/// The cable for something else than a program.
fn role(facts: &Facts, piece: &str) -> Found<[Ask; 2]> {
    Ok([facts.made(Maker::Placed, "whole::platform::at_cable::")?, facts.piece(piece)?])
}

/// Everything that is there while the largest work of a part goes on. There is more than one when the part has works with
/// different drivers.
pub fn open(facts: &Facts, file: &str) -> Found<Vec<Open>> {
    let area = area_of(file);
    let future = |name: &str| facts.made(Maker::Placed, &format!("whole::works::{name}::"));
    // Those of 512 places, and for who hears 125 kHz the ones that are longer.
    let rings = || facts.typed_block("whole::platform::sets::Space<512>");
    let long_rings = || facts.typed_block("whole::platform::sets::Space<1024>");
    let buffers = || facts.raw("whole::header::serial::Buffers", End::High, false);
    let (mut ways, mut is_role) = (Vec::new(), false);
    match area {
        plain if PLAIN.contains(&plain) => ways.push(vec![]),
        // As `Work::role` in areas/nfc/src/work.rs. The other parts only look at a card in hand or in a file.
        "nfc" => match file {
            "nfc.mod"
            | "nfc-read-blocks.mod"
            | "nfc-read-other.mod"
            | "nfc-scan.mod"
            | "nfc-scan-blocks.mod"
            | "nfc-talk.mod"
            | "nfc-copy.mod"
            | "nfc-unlock.mod"
            | "nfc-unlock-slix.mod"
            | "nfc-unlock-felica.mod" => ways.push(vec![
                future("near")?,
                facts.piece("nfc")?,
                facts.wait_room("whole::ports::antenna::Reader", "room")?,
            ]),
            "nfc-act.mod" | "nfc-act-felica.mod" | "nfc-act-type4.mod" | "nfc-act-v.mod" | "nfc-act-number.mod" => ways
                .push(vec![
                    future("near")?,
                    facts.piece("nfc-card")?,
                    rings()?,
                    facts.wait_room("whole::ports::antenna::Disguise", "room")?,
                ]),
            _ => ways.push(vec![]),
        },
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
            let window = ask("window of an archive", window, End::Low, false);
            let disk = future("disk_of")?;
            // The window is for an archive and the disk for what is in an image. Every work asks for the first, and goes on
            // without it when there is no room.
            if file == "files-unpack.mod" {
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
        // The future is there for as long as an app, and its slip too.
        "mods" => ways.push(vec![future("mods")?]),
        "update" => {
            ways.push(vec![future("update")?, facts.made(Maker::Kept, "oxiflipper_update::work::Workspace")?]);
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
    let errand = matches!(crate::parts::kind_of(file.trim_end_matches(".mod")), crate::parts::Kind::Errand);
    let open = ways.into_iter().map(|drivers| {
        let mut room = vec![facts.room(area)?];
        room.extend(facts.held(area)?);
        let has_cable = is_role && drivers.iter().any(|ask| ask.what.starts_with("platform::at_cable"));
        let mut work = vec![facts.slip(area)?];
        work.extend(drivers);
        work.push(facts.work(file)?);
        let under = if errand { largest_room(facts)? } else { vec![] };
        Ok(Open { file: file.to_owned(), under, room, code: Some(facts.code(file)?), work, has_cable })
    });
    open.collect()
}

/// Of all areas, what the one with the most has without its code.
fn largest_room(facts: &Facts) -> Found<Vec<Ask>> {
    let mut largest = Vec::new();
    for file in facts.parts.keys().filter(|file| is_screen(file)) {
        let mut room = vec![facts.room(area_of(file))?];
        room.extend(facts.held(area_of(file))?);
        let size = |asks: &[Ask]| asks.iter().map(|ask| ask.layout.size()).sum::<usize>();
        if size(&room) > size(&largest) {
            largest = room;
        }
    }
    Ok(largest)
}

/// What is there beside the code of its screens before a script gets the widest gap: `firmware/examples/whole/scripts.rs`.
fn script(facts: &Facts) -> Found<Vec<Ask>> {
    let mut all = vec![facts.made(Maker::Placed, "whole::scripts::work::")?];
    all.extend(facts.all_made(Maker::Lasting, "")?);
    Ok(all)
}

/// A script that runs from its own screen, and how much of the widest gap the engine needs for its halves.
pub fn runs(facts: &Facts, language: Language) -> Found<(Open, usize)> {
    let mut open = open(facts, "scripts.mod")?.swap_remove(0);
    // The part has done its work by now, and its screen is still on.
    open.work.pop();
    open.work.push(facts.made(Maker::Placed, "whole::works::disk_of::")?);
    let room = |file: &str| facts.part(file).map(|(code, _)| code);
    // As `Memory::take` in `firmware/src/engine.rs`.
    let mut half = room("script_runner.mod")?;
    for (other, file) in
        [(Language::JavaScript, "script_reader_js.mod"), (Language::TypeScript, "script_reader_ts.mod")]
    {
        half = half.max(room(file)? + other.scratch(language));
    }
    Ok((open, half.next_multiple_of(oxiflipper_modules::ALIGN)))
}

/// An app, in the order of `firmware/src/platform/app.rs`. The screen that opened it waits for its end, and neither its code
/// nor its work is there meanwhile, nor any other code that nobody uses.
pub fn app(facts: &Facts, memory: usize) -> Found<Open> {
    let mut open = open(facts, "mods.mod")?.swap_remove(0);
    open.code = None;
    open.work.pop();
    // `Kept::beside`, all of them: the app has the start.
    let kept = |name: &str| facts.made(Maker::Kept, name).map(|ask| Ask { end: End::High, ..ask });
    open.work.extend([
        kept("oxiflipper_sandbox::shelf::counter::Asked")?,
        kept("oxiflipper_sandbox::shelf::{impl#0}::serve::")?,
        kept("whole::platform::app::{impl#0}::open::")?,
        ask("the app", Layout::from_size_align(memory, oxiflipper_modules::ALIGN)?, End::Low, false),
        kept("oxiflipper_sandbox::visit::Visit")?,
        kept("whole::voice::Voice")?,
        kept("oxiflipper_sandbox::guest::Guest<")?,
    ]);
    Ok(open)
}

/// What a program asks for by name, with its code in a piece of its own: `firmware/src/platform/commands.rs`.
pub fn commands(facts: &Facts) -> Found<Vec<(&'static str, Vec<Ask>)>> {
    let bring = || facts.made(Maker::Kept, "whole::pieces::bring::");
    let space = Ask { end: End::High, frees: true, ..facts.made(Maker::Kept, "oxiflipper_update::work::Workspace")? };
    Ok(vec![
        ("a command for files", vec![bring()?, facts.piece("storage-command")?]),
        ("a command for the device", vec![bring()?, facts.piece("device-commands")?]),
        ("an install by command", vec![bring()?, facts.piece("updating")?, space]),
    ])
}

/// What goes on beside any screen for as long as the person wants it, or comes for a moment.
pub fn beside(facts: &Facts) -> Found<Vec<(&'static str, Vec<Ask>)>> {
    let lasting = |name: &str| facts.made(Maker::Placed, &format!("whole::works::{name}"));
    let mut disk = vec![facts.slip("files")?, lasting("lasting_work::{closure#1}")?];
    disk.extend(role(facts, "disk-at-cable")?);
    let mut beside = vec![
        ("5 V on the header", vec![facts.slip("pins")?, lasting("lasting_work::{closure#0}")?]),
        ("the beacon", vec![facts.slip("find")?, lasting("beacon::")?]),
        ("the dolphin moves", vec![facts.piece("dolphin")?]),
        ("a disk lent to a computer", disk),
    ];
    beside.extend(commands(facts)?);
    Ok(beside)
}

/// What no moment here has, and why. Whoever adds one says what it is.
const ELSEWHERE: &[(Maker, &str, &str)] = &[
    (
        Maker::Placed,
        "whole::works::in_flash::{closure#",
        "a restart, or a part that is brought back, over the first screen",
    ),
    (Maker::Kept, "oxiflipper_app_air::state::Air", "beside the pieces of an app that uses the radio or the light"),
    (Maker::Kept, "oxiflipper_app_air::desk::Long", "the same, while it sends pulses that it wrote itself"),
    (Maker::Kept, "oxiflipper_app_nfc::desk::Desk", "beside the pieces of an app that uses NFC"),
    (Maker::Kept, "oxiflipper_sandbox::ask::folder::Folder", "while an app shows a folder"),
    (Maker::Kept, "oxiflipper_sandbox::shelf::make::Sorter", "while the list of the mods is made, with no app open"),
    (Maker::Kept, "oxiflipper_sandbox::guest::Screen", "an app that only says what went wrong"),
    (Maker::Kept, "oxiflipper_sandbox::window::Window", "an app that only says what went wrong"),
    (Maker::Kept, "oxiflipper_operations::nfc::files::CardDesk", "a command of a program for cards"),
    (Maker::Kept, "whole::voice::Samples", "while an app plays a sound of its own"),
    (Maker::Kept, "oxiflipper_ui::arrows::Arrows", "a moment after another card, or after the person changed one"),
    (Maker::Kept, "oxiflipper_ui::favorites::", "a moment after another card, or after the person changed a list"),
    (Maker::Kept, "[", "beside app-computer.piece"),
    (Maker::Shared, "whole::header::", "while an app watches the header"),
    (Maker::Boxed, "whole::header::modules::", "while a module is on the header"),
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
