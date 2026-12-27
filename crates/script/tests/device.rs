// SPDX-License-Identifier: GPL-3.0-only

//! What `Date` and `Math` ask the device for: its clock, the time of the place, and code of its own.

extern crate alloc;

#[allow(dead_code, reason = "the other tests need the rest")]
mod shell;

use oxiflipper_script::{Classes, Code, Device, Event, Fault, Loaded, Missing, PAGE, Part, Script, Text};
use shell::turns::{self, Names, Source, Steps};

/// The clocks of New York in 2026: an hour later from March 8 at 7:00 in UTC, and back on November 1 at 6:00.
const SPRING: i64 = 1_772_953_200_000;
const AUTUMN: i64 = 1_793_512_800_000;

fn new_york(moment: i64) -> i32 {
    if (SPRING..AUTUMN).contains(&moment) { -240 } else { -300 }
}

static NEW_YORK: Device = Device { random: || 0, now: || Some(SPRING - 1_800_000), ahead: new_york };
static WITHOUT_A_CLOCK: Device = Device { random: || 0, now: || None, ahead: |_| 0 };

fn classes(device: Option<&'static Device>) -> Classes {
    let classes = Classes::new(shell::CLASSES);
    if let Some(device) = device {
        classes.use_device(device);
    }
    classes
}

/// What the last value of a script is as a text, or how the script ends on a device without the code for the curves.
fn last(source: &str, classes: &Classes) -> Result<String, Fault> {
    let mut memory = vec![0; 64 * 1024];
    let mut script = Script::new(&mut memory, classes)?;
    for part in Part::ALL {
        script.offer(part, true);
    }
    let source = Source { name: "s.js", bytes: source.as_bytes(), names: Names::Global, page: PAGE, scratch: 8192 };
    let (mut script, file) = turns::load(script, classes, &source, &mut Steps(50));
    loop {
        match script.run(50) {
            Event::Paused { .. } => {}
            Event::Needs(part) => turns::load_part(&mut script, part, &mut Steps(50))?,
            Event::NeedsCode(Code::Expressions) => {
                classes.bring(Loaded { expressions: Loaded::ALL.expressions, curves: None })
            }
            Event::NeedsCode(Code::Curves) => script.end(Fault::Module(1)),
            Event::Returned(call, value) if call == file => {
                let values = script.values().ok_or(Fault::Busy)?;
                let text = values.read_as::<Text>(value).expect("it is a text");
                return Ok(String::from_utf8_lossy(values.text(text)).into_owned());
            }
            Event::Failed(fault) => return Err(fault),
            event => panic!("{event:?}"),
        }
    }
}

#[test]
fn the_time_of_the_place_is_that_of_the_device() {
    let classes = classes(Some(&NEW_YORK));
    for (source, wanted) in [
        ("new Date().toString()", "Sun Mar 08 2026 01:30:00 GMT-0500"),
        ("new Date(Date.now() + 3600000).toString()", "Sun Mar 08 2026 03:30:00 GMT-0400"),
        ("'' + new Date(2026, 6, 1).getTimezoneOffset()", "240"),
        // An hour that is not there, and one that is there twice.
        ("new Date(2026, 2, 8, 2, 30).toString()", "Sun Mar 08 2026 03:30:00 GMT-0400"),
        ("new Date(2026, 10, 1, 1, 30).toString()", "Sun Nov 01 2026 01:30:00 GMT-0400"),
        ("new Date(2026, 10, 1, 2, 0).toString()", "Sun Nov 01 2026 02:00:00 GMT-0500"),
        ("let d = new Date(2026, 2, 7, 12); d.setDate(8); d.toISOString()", "2026-03-08T16:00:00.000Z"),
        ("new Date('2026-07-01').toISOString()", "2026-07-01T00:00:00.000Z"),
        ("new Date('2026-07-01T00:00').toISOString()", "2026-07-01T04:00:00.000Z"),
        ("new Date('Jul 1 2026 10:00').toISOString()", "2026-07-01T14:00:00.000Z"),
    ] {
        assert_eq!(last(source, &classes).as_deref(), Ok(wanted), "{source}");
    }
}

#[test]
fn a_device_can_lack_what_a_script_asks_for() {
    assert_eq!(
        last("Date.now() + ` ${new Date()}`", &classes(Some(&WITHOUT_A_CLOCK))).as_deref(),
        Ok("NaN Invalid Date")
    );
    let bare = classes(None);
    assert_eq!(last("'' + Date.now()", &bare), Err(Fault::Unsupported(Missing::NotYet)));
    // What needs no curve goes on without them. Else it is over, and no script catches that.
    assert_eq!(last("'' + Math.max(2 ** 10, Math.hypot(3, 4))", &bare).as_deref(), Ok("1024"));
    assert_eq!(last("try { Math.sin(1); } catch { }", &bare), Err(Fault::Module(1)));
}
