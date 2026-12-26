// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_services::log::{LONGEST, Level, Line, Log, Read};
use proptest::{collection::vec, prelude::*};

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// Lines of any length and a reader that comes when it likes: every line is either read whole and in order, or
    /// counted as lost.
    #[test]
    fn each_line_is_read_or_counted(lines in vec((".{0,12}", ".{0,200}", 0u8..4), 1..200)) {
        let mut log = Log::<512>::new();
        let mut reader = log.reader();
        let mut next = 0;
        for (number, (tag, text, pause)) in lines.iter().enumerate() {
            log.push(Line { level: Level::Info, time: number as u32, tag, text });
            let is_last = number + 1 == lines.len();
            if *pause != 0 && !is_last {
                continue;
            }
            let mut room = [0; LONGEST];
            while let Some(read) = log.read(&mut reader, &mut room) {
                match read {
                    Read::Lost(count) => next += count as usize,
                    Read::Line(line) => {
                        let (tag, text, _) = &lines[next];
                        prop_assert_eq!(line.time as usize, next);
                        // A quarter of the line is for the tag at most, and it is cut between two letters.
                        prop_assert!(tag.starts_with(line.tag));
                        prop_assert!(line.tag.len() == tag.len() || line.tag.len() > LONGEST / 4 - 4);
                        prop_assert!(text.starts_with(line.text));
                        let is_whole = line.text.len() == text.len();
                        prop_assert!(is_whole || line.tag.len() + line.text.len() > LONGEST - 4);
                        next += 1;
                    }
                }
            }
            prop_assert_eq!(next, number + 1);
        }
    }
}

/// What the firmware said is there however much an app says, and both are in one row.
#[test]
fn an_app_pushes_out_only_what_apps_said() {
    let mut log = Log::<512>::new();
    let line = |time, tag| Line { level: Level::Info, time, tag, text: "a line of twenty" };
    log.push(line(0, "start"));
    (1..500).for_each(|time| log.push_of_app(line(time, "app")));
    log.push(line(500, "radio"));
    let (mut reader, mut room, mut last) = (log.reader(), [0; LONGEST], None);
    let mut own = 0;
    while let Some(Read::Line(line)) = log.read(&mut reader, &mut room) {
        assert!(last < Some(line.time));
        (last, own) = (Some(line.time), own + u32::from(line.tag != "app"));
    }
    assert_eq!((last, own), (Some(500), 2));
}

/// Upstream writes `"%lu %s[%s][%s] " _FURI_LOG_CLR_RESET` and then the text, in `furi_log_print_format`.
#[test]
fn a_line_looks_as_upstreams() {
    let line = Line { level: Level::Warning, time: 1234, tag: "power", text: "the gauge is late" };
    assert_eq!(line.to_string(), "1234 \x1b[0;33m[W][power] \x1b[0mthe gauge is late\r\n");
}
