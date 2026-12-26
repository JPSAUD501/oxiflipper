// SPDX-License-Identifier: GPL-3.0-only

//! How a host gives the engine its turns: reading a file, and making room.

use alloc::vec;
use core::sync::atomic::{AtomicU32, Ordering};

use oxiflipper_script::{
    CallId, Class, ClassId, Classes, Device, Event, Fault, File, FileDoor, Grammar, JavaScript, Language, Object, PAGE,
    Part, Reading, Script, TypeScript,
};

/// Who gives the turns. A test only does it, and `tools/script-count` counts what each one takes.
pub trait Pace {
    fn read(&mut self, file: &mut dyn FileDoor) -> Reading;
    fn run(&mut self, script: &mut Script) -> Event;
}

/// So many steps each time.
pub struct Steps(pub u32);

impl Pace for Steps {
    fn read(&mut self, file: &mut dyn FileDoor) -> Reading {
        file.read(self.0)
    }

    fn run(&mut self, script: &mut Script) -> Event {
        script.run(self.0)
    }
}

/// Where the names at the top of a file go.
#[derive(Clone, Copy)]
pub enum Names {
    Global,
    /// Into the object that is this argument of the call that the script waits for.
    Argument(u8),
}

/// A file, and how it is given to its reader.
pub struct Source<'s> {
    pub name: &'s str,
    pub bytes: &'s [u8],
    pub names: Names,
    /// The most bytes of the file at a time.
    pub page: usize,
    /// The bytes that the reader has to work in.
    pub scratch: usize,
}

/// Reads a file, which runs next. No code of the script may be running.
pub fn load<'m>(
    script: Script<'m>,
    classes: &'m Classes,
    source: &Source,
    pace: &mut dyn Pace,
) -> (Script<'m>, CallId) {
    let mut script = read_in(script, classes, source, pace);
    let call = script.start();
    (script, call)
}

/// A device whose clock stands still, in a place that is as UTC. Its chance is none.
pub static DEVICE: Device = Device { random, now: || Some(1_798_292_730_007), ahead: |_| 0 };

fn random() -> u32 {
    static STATE: AtomicU32 = AtomicU32::new(1);
    STATE.fetch_add(0x9e37_79b9, Ordering::Relaxed).wrapping_mul(0x85eb_ca6b)
}

/// The classes of a script that has this device, and what else it asks its host for.
pub fn classes(first: &'static [Class]) -> Classes {
    let classes = Classes::new(first);
    classes.use_device(&DEVICE);
    classes
}

/// Reads a part of the library that the script needs.
pub fn load_part<'m>(
    script: Script<'m>,
    classes: &'m Classes,
    part: Part,
    scratch: usize,
    pace: &mut dyn Pace,
) -> Script<'m> {
    let bytes: &[u8] = match part {
        Part::Lists => include_bytes!("../../library/lists.js"),
        Part::Texts => include_bytes!("../../library/texts.js"),
        Part::Objects => include_bytes!("../../library/objects.js"),
        Part::Math => include_bytes!("../../library/math.js"),
        Part::Dates => include_bytes!("../../library/dates.js"),
        Part::Written => include_bytes!("../../library/written.js"),
    };
    let source = Source { name: part.file(), bytes, names: Names::Global, page: PAGE, scratch };
    let mut script = read_in(script, classes, &source, pace);
    script.start_part(part);
    script
}

fn read_in<'m>(mut script: Script<'m>, classes: &'m Classes, source: &Source, pace: &mut dyn Pace) -> Script<'m> {
    while !script.ready_to_read() {
        let event = pace.run(&mut script);
        assert!(
            matches!(event, Event::Paused { .. } | Event::Needs(_) | Event::NeedsCode(_)),
            "{event:?} instead of a file"
        );
    }
    let names = match source.names {
        Names::Global => None,
        Names::Argument(index) => script.values().and_then(|values| values.argument(index).ok()),
    };
    let block = match Language::of(source.name.as_bytes()) {
        Language::JavaScript => read_as::<JavaScript>(script.pause(), source, names, pace),
        Language::TypeScript => read_as::<TypeScript>(script.pause(), source, names, pace),
    };
    Script::resume(block, classes).expect("the script was put down")
}

fn read_as<'m, G: Grammar>(
    block: &'m mut [u8],
    source: &Source,
    names: Option<Object>,
    pace: &mut dyn Pace,
) -> &'m mut [u8] {
    let mut scratch = vec![0; source.scratch];
    let file = File::<G>::open(block, source.name.as_bytes(), &mut scratch, names);
    let mut file = file.expect("the script was put down");
    while read(&mut file, source, pace) != Reading::Done {}
    file.close()
}

/// One turn of a reader, which gets some bytes of the file if it wants them.
pub fn read(file: &mut dyn FileDoor, source: &Source, pace: &mut dyn Pace) -> Reading {
    let reading = pace.read(file);
    if let Reading::Page(at) = reading {
        let rest = &source.bytes[at as usize..];
        file.give(&rest[..rest.len().min(source.page)]);
    }
    reading
}

/// Sees to it that the host can make so many bytes in so many values. The script has to be at rest.
pub fn make_room(script: &mut Script, pace: &mut dyn Pace, bytes: usize, values: usize) -> Result<(), Fault> {
    while !script.room_for(bytes, values)? {
        match pace.run(script) {
            Event::Paused { .. } => {}
            Event::Failed(fault) => return Err(fault),
            event => panic!("{event:?} instead of room"),
        }
    }
    Ok(())
}

/// The name of a class of the first table, and that of one of its functions.
pub type Name = (&'static str, &'static str);

pub fn name_of(classes: &'static [Class], class: ClassId, item: u8) -> Name {
    let place = Classes::FIRST.places_to(class).expect("the first class is the first one");
    let class = &classes[place as usize];
    (class.name, class.members[item as usize].0)
}
