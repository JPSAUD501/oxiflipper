// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Commands as _, Greeting, Running, Shell, Trust, Work};
use oxiflipper_device::Still;
use oxiflipper_protocol::gui::{InputKey, InputType};
use oxiflipper_storage::System;

use crate::{
    card::{Image, run},
    cards,
    fake::{Fake, Files},
    run_within,
    world::{All, World},
};

/// The other end of the cable.
pub struct Terminal {
    shell: Shell,
    commands: Running<All>,
    pub files: Files,
    pub world: World,
    now: u64,
    /// When the shell wants to work again.
    wakes: Option<u64>,
    /// After so many polls the firmware drops what it does.
    polls: Option<usize>,
}

impl Terminal {
    pub fn new(files: Files, device: Fake) -> Self {
        let mut shell = Shell::new(&const { All::LIST.with_ours() }, Box::leak(Box::new([0; _])));
        shell.open(Greeting { drawing: "", firmware: "Oxiflipper" }, Trust::Yes, 0);
        let world = World::around(&files, &device);
        let commands = Running::new(world.commands(device));
        Self { shell, commands, files, world, now: 100, wakes: None, polls: None }
    }

    /// With the first prompt read.
    pub fn ready(files: Files, device: Fake) -> Self {
        let mut terminal = Self::new(files, device);
        terminal.see();
        terminal
    }

    pub fn see(&mut self) -> Vec<u8> {
        let mut seen = Vec::new();
        loop {
            let work = self.shell.work(&mut self.commands, self.now);
            let Some(work) = run_within(&mut self.polls, work) else { continue };
            let mut packet = [0; 64];
            loop {
                let count = self.shell.take(&mut packet);
                if count == 0 {
                    break;
                }
                seen.extend_from_slice(&packet[..count]);
            }
            match work {
                Work::Again => {}
                Work::Wait(wakes) => {
                    self.wakes = wakes;
                    return seen;
                }
                // The person says yes to every question of the display.
                Work::AskFor(_) => self.shell.decide(Trust::Yes),
                _ => return seen,
            }
        }
    }

    pub fn send(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut seen = Vec::new();
        for mut packet in bytes.chunks(64) {
            while !packet.is_empty() {
                packet = &packet[self.shell.feed(packet)..];
                seen.extend(self.see());
            }
        }
        seen
    }

    pub fn wait(&mut self, time: u64) -> Vec<u8> {
        let (until, mut seen) = (self.now + time, Vec::new());
        while self.now < until {
            self.now = self.wakes.take().unwrap_or(until).clamp(self.now + 1, until);
            self.world.now.set(self.now);
            seen.extend(self.see());
        }
        seen
    }

    /// The cable is out.
    pub fn close(&mut self) {
        loop {
            let mut acts = || {};
            let close = self.shell.close(&mut self.commands, self.now, &mut acts);
            match run_within(&mut self.polls, close) {
                // It is called again, as after Back.
                None => {}
                Some(None) => return,
                Some(Some(at)) => {
                    assert!(at > self.now, "it hangs");
                    self.now = at;
                    self.world.now.set(at);
                }
            }
        }
    }

    fn after(&mut self, time: u64) -> String {
        String::from_utf8(self.wait(time)).expect("text")
    }

    /// The answer to a line, without its echo and the prompt after it.
    pub fn says(&mut self, line: &str) -> String {
        let seen = String::from_utf8(self.send(format!("{line}\r").as_bytes())).expect("text");
        let answer = seen.strip_prefix(&format!("{line}\r\n")).unwrap_or_else(|| panic!("{seen:?}"));
        answer.strip_suffix("\r\n>: ").or(answer.strip_suffix(">: ")).unwrap_or_else(|| panic!("{answer:?}")).into()
    }
}

/// A small card with nothing on it.
pub fn empty_card() -> Files {
    let files = Files::new(cards()[0].clone());
    run(files.get().format("", 1, &mut |_| {})).expect("a new card");
    files
}

#[test]
fn it_says_what_the_device_is() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    let old = terminal.says("device_info");
    let lines: Vec<_> = old.lines().collect();
    assert_eq!(lines[0], "device_info_major             : 2");
    assert_eq!(lines[3], "hardware_uid                  : 000102ABCDEF80FF");
    assert_eq!(lines.last(), Some(&"protobuf_version_minor        : 25"));
    assert_eq!(terminal.says("!"), old);
    let new = terminal.says("info device");
    assert_eq!(new.lines().count(), lines.len());
    assert!(new.starts_with("format.major                  : 3\r\n"));

    let power = terminal.says("info power");
    assert!(power.contains("charge.state                  : discharging\r\n"));
    assert!(power.contains("battery.current               : -23\r\n"));
    let debug = terminal.says("info power_debug");
    let of = |name: &str| debug.lines().find(|line| line.starts_with(name)).map(|line| line[32..].to_owned());
    // The bits of the two registers of the fake one.
    let bits = ["calmd", "sec", "vdq", "initcomp", "smth", "btpint", "cfgupdate", "sleep", "dsg", "battpres", "tca"]
        .map(|name| of(&format!("gauge.{name} ")).expect(name));
    assert_eq!(bits.concat(), "03101111111");
}

#[test]
fn a_part_that_does_not_answer_has_no_facts() {
    let device = Fake { has_radio: false, has_gauge: false, ..Fake::default() };
    let mut terminal = Terminal::ready(empty_card(), device);
    let facts = terminal.says("device_info");
    assert!(facts.contains("radio_alive                   : false\r\nsystem_debug"));
    assert!(terminal.says("info power_debug").ends_with("charger.ntc                   : 46500\r\n"));
}

#[test]
fn the_clock_is_read_and_set() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    assert_eq!(terminal.says("date"), "2026-12-25 18:05:09 5");
    assert_eq!(terminal.says("uptime"), "Uptime: 1h2m5s");
    assert_eq!(terminal.says("date 2027-01-02 03:04:05 6"), "New datetime is: 2027-01-02 03:04:05 6");
    assert!(terminal.says("date 2027-13-02 03:04:05 6").contains("Invalid datetime data"));
    for date in ["2026-02-31", "2027-02-29", "2026-04-31"] {
        assert_eq!(terminal.says(&format!("date {date} 03:04:05 6")), "Invalid datetime data", "{date}");
    }
    assert!(terminal.says("date 2027-01-02").contains("Invalid datetime format"));
    assert_eq!(terminal.says("date"), "2027-01-02 03:04:05 6");
}

#[test]
fn it_acts_on_the_device() {
    let device = Fake::default();
    let did = device.did.clone();
    let mut terminal = Terminal::ready(empty_card(), device);
    for (line, does) in [
        ("led bl 0x80", &["Display 128"][..]),
        ("led r 256", &[]),
        ("vibro 1", &["vibrate true"]),
        ("power 5v 1", &["FiveVolts true"]),
        // Only while the device is set to debug.
        ("power 3v3 1", &[]),
        ("sysctl log_level warn", &["Log Warn"]),
        ("sysctl debug 2", &[]),
        ("input send ok long", &["Ok Press", "Ok Long", "Ok Release"]),
        ("input send left press", &["Left Press"]),
        ("input send left", &[]),
        ("power reboot2dfu", &["Dfu"]),
    ] {
        let answer = terminal.says(line);
        assert_eq!(*did.borrow(), does, "{line}");
        assert_eq!(answer.to_lowercase().contains("usage"), does.is_empty(), "{line}: {answer}");
        did.borrow_mut().clear();
    }

    let device = Fake { still: Some(Still::Silent), ..Fake::default() };
    let mut terminal = Terminal::ready(empty_card(), device);
    assert!(terminal.says("vibro 1").contains("stealth mode"));
}

#[test]
fn it_goes_off_when_the_person_had_time_to_read() {
    let device = Fake::default();
    let did = device.did.clone();
    let mut terminal = Terminal::ready(empty_card(), device);
    terminal.send(b"power off\r");
    assert!(did.borrow().is_empty());
    terminal.after(666);
    assert_eq!(*did.borrow(), ["Off"]);

    // The program that asked for it is gone before that.
    terminal.send(b"power off\r");
    terminal.close();
    assert_eq!(*did.borrow(), ["Off", "Off"]);
}

#[test]
fn nothing_is_lost_without_a_yes() {
    let device = Fake::default();
    let did = device.did.clone();
    let mut terminal = Terminal::ready(empty_card(), device);
    terminal.files.save("a", b"1");
    for (line, does) in [("factory_reset", "FactoryReset"), ("storage format /ext", "")] {
        assert!(terminal.send(format!("{line}\r").as_bytes()).ends_with(b"Are you sure (y/n)?\r\n"));
        terminal.send(b"n");
        assert!(did.borrow().is_empty() && terminal.files.has("a"));
        terminal.send(format!("{line}\r").as_bytes());
        terminal.send(b"\x03");
        assert!(did.borrow().is_empty() && terminal.files.has("a"));
        terminal.send(format!("{line}\r").as_bytes());
        terminal.send(b"y");
        assert_eq!(did.borrow().concat(), does);
        did.borrow_mut().clear();
    }
    assert!(!terminal.files.has("a"));
    assert_eq!(terminal.files.get().system(), Some(System::Fat16));
}

#[test]
fn what_it_follows_ends_with_the_command() {
    let device = Fake::default();
    let (did, log, keys) = (device.did.clone(), device.log.clone(), device.keys.clone());
    let mut terminal = Terminal::ready(empty_card(), device);
    let first = terminal.send(b"log debug\r");
    assert!(first.ends_with(
        b"Current log level: debug\r\nUse <log ?> to list available log levels\r\nPress CTRL+C to stop...\r\n"
    ));
    log.borrow_mut().extend(vec![b'x'; 3_000]);
    assert_eq!(terminal.after(20).len(), 3_000);
    assert!(terminal.send(b"\x03").ends_with(b">: "));
    assert_eq!(*did.borrow(), ["follow log Some(Debug)", "follow log None"]);
    assert!(terminal.says("log ?").contains("<log trace>"));

    did.borrow_mut().clear();
    terminal.send(b"input dump\r");
    keys.borrow_mut().extend([(InputKey::Ok, InputType::Press), (InputKey::Back, InputType::Repeat)]);
    assert_eq!(terminal.after(20), "key: OK type: Press\r\nkey: Back type: Repeat\r\n");
    terminal.close();
    assert_eq!(*did.borrow(), ["follow keys true", "follow keys false"]);
}

#[test]
fn ctrl_c_gets_through_whatever_was_typed_before() {
    for line in ["log", "input dump", "top", "sleep 1000h"] {
        let mut terminal = Terminal::ready(empty_card(), Fake::default());
        terminal.send(format!("{line}\r").as_bytes());
        for _ in 0..10 {
            assert_eq!(terminal.shell.feed(&[b'x'; 64]), 64, "{line}");
            terminal.see();
        }
        assert!(terminal.send(b"\x03").ends_with(b"\r\n>: "), "{line}");
    }
}

#[test]
fn a_command_that_is_dropped_leaves_nothing_half_done() {
    let files = empty_card();
    files.save("file", &[b'x'; 1_000]);
    let image = files.ram.image();
    for polls in 0.. {
        let mut terminal = Terminal::ready(Files::new(image.clone()), Fake::default());
        terminal.polls = Some(polls);
        assert!(terminal.send(b"storage copy /ext/file /ext/other\r").ends_with(b">: "), "{polls}");
        let is_whole = terminal.polls.take().is_some();
        let list = terminal.says("storage list /ext");
        let has_other = list == "\t[F] file 1000b\r\n\t[F] other 1000b\r\n";
        assert!(has_other || !is_whole && list == "\t[F] file 1000b\r\n", "{polls}: {list}");
        if is_whole {
            break;
        }
    }

    let text: Vec<u8> = (b'a'..=b'z').cycle().take(600).collect();
    for polls in 0.. {
        let mut terminal = Terminal::ready(Files::new(image.clone()), Fake::default());
        terminal.send(b"storage write /ext/text\r");
        terminal.polls = Some(polls);
        let mut seen = terminal.send(&[&text[..], b"\x03"].concat());
        let is_whole = terminal.polls.take().is_some();
        seen.extend(terminal.wait(1_000));
        assert!(seen.ends_with(b">: "), "{polls}");
        let content = terminal.files.read("text").expect("a file");
        // All that it had heard, and once.
        assert!(content == text || !is_whole && content == text[..512], "{polls}: {}", content.len());
        if is_whole {
            break;
        }
    }
}

#[test]
fn a_format_that_began_goes_on_to_its_end() {
    // Ctrl+C and Back can still take the place of a yes that was not read yet.
    type Stop = fn(&mut Terminal);
    let stops: [(usize, Stop); 3] = [
        (1, |terminal| _ = terminal.shell.feed(b"\x03")),
        (1, |terminal| terminal.shell.stop(terminal.now)),
        (0, Terminal::close),
    ];
    for (from, stop) in stops {
        // Wherever it is by then, and when a piece is dropped.
        for (rounds, polls) in (from..8).flat_map(|rounds| [None, Some(0), Some(2)].map(|polls| (rounds, polls))) {
            let mut terminal = Terminal::ready(empty_card(), Fake::default());
            terminal.files.save("a", b"1");
            terminal.send(b"storage format /ext\r");
            terminal.shell.feed(b"y");
            for _ in 0..rounds {
                run(terminal.shell.work(&mut terminal.commands, terminal.now));
                terminal.shell.take(&mut [0; 64]);
            }
            terminal.polls = polls;
            stop(&mut terminal);
            terminal.see();
            assert!(!terminal.files.has("a"), "{rounds}");
            assert_eq!(terminal.files.get().system(), Some(System::Fat16), "{rounds}");
        }
    }
}

/// How far it came by then depends on milliseconds that nobody sees.
#[test]
fn what_a_program_sent_before_it_left_is_done() {
    for rounds in 0..12 {
        let mut terminal = Terminal::ready(empty_card(), Fake::default());
        terminal.files.save("file", &[b'x'; 40_000]);
        terminal.shell.feed(b"storage list /ext\rstorage copy /ext/file /ext/other\rstorage remove /ext/file\r");
        for _ in 0..rounds {
            run(terminal.shell.work(&mut terminal.commands, terminal.now));
            terminal.shell.take(&mut [0; 64]);
        }
        terminal.close();
        assert_eq!(terminal.files.read("other").map(|file| file.len()), Some(40_000), "{rounds}");
        assert!(!terminal.files.has("file"), "{rounds}");
    }
}

#[test]
fn the_keyboard_of_a_computer_presses_the_keys() {
    let device = Fake::default();
    let did = device.did.clone();
    let mut terminal = Terminal::ready(empty_card(), device);
    terminal.send(b"input keyboard\r");
    // An arrow can come in two packets, and a space holds the next key.
    terminal.send(b"a\x1b");
    terminal.send(b"[A\r\x7f  ");
    terminal.send(b" \x1b[D b");
    assert_eq!(
        *did.borrow(),
        [
            "letter 0x61",
            "letter 0x11",
            "letter 0xd",
            "letter 0x8",
            "letter 0x20",
            "Left Press",
            "Left Long",
            "Left Release",
            "letter 0x62"
        ]
    );
    assert!(terminal.send(b"\x03").ends_with(b">: "));
}

#[test]
fn a_table_of_what_runs_comes_again() {
    let device = Fake::default();
    let did = device.did.clone();
    let mut terminal = Terminal::ready(empty_card(), device);
    let once = terminal.says("top 0");
    let lines: Vec<_> = once.split("\x1b[0K\r\n").collect();
    // Lined up by hand from the format that upstream has.
    assert_eq!(lines[0], "Threads: 2, ISR Time: 1.05%, Uptime: 1h2m5s");
    assert_eq!(
        lines[3],
        "AppID             Name                 State       Prio  Stack start  Stack  Stack Min    Heap  %CPU"
    );
    assert_eq!(
        lines[4],
        "gui               GuiSrv               Blocked       16   0x200123f0   2048       1100    5120  12.3"
    );
    assert_eq!(lines[6], "\x1b[0J");
    terminal.send(b"top 0.5s\r");
    assert_eq!(terminal.after(499), "");
    assert!(terminal.after(1).starts_with("\x1b[1;1HThreads: 2"));
    terminal.send(b"\x03");
    terminal.after(1_000);
    assert_eq!(did.borrow().len(), 3);
}

#[test]
fn a_path_leads_to_the_same_file_by_each_of_its_names() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    terminal.says("storage mkdir /ext/apps");
    terminal.files.save("apps/a b.txt", b"hello");
    for path in ["\"/ext/apps/a b.txt\"", "\"/any//apps///a b.txt/\""] {
        assert_eq!(terminal.says(&format!("storage stat {path}")), "File, size: 5b\r\n");
    }
    // The old internal memory is a folder of the card.
    terminal.says("storage mkdir /int/keys");
    assert!(terminal.files.has(".int/keys"));
    assert_eq!(terminal.says("storage list /int"), "\t[D] keys\r\n");
    assert_eq!(terminal.says("storage tree /int"), "\t[D] /int/keys\r\n");
    let whole = "\t[D] /int/keys\r\n\t[D] /ext/apps\r\n\t[F] /ext/apps/a b.txt 5b\r\n\t[D] /ext/.int\r\n\t[D] /ext/.int/keys\r\n";
    assert_eq!(terminal.says("storage tree /"), whole);
    for (path, error) in [
        ("/mnt/a", "filesystem not ready"),
        ("/else", "invalid name/path"),
        ("/extra", "invalid name/path"),
        ("/ext/none", "file/dir not exist"),
        ("/ext/a:b", "file/dir not exist"),
    ] {
        assert_eq!(terminal.says(&format!("storage stat {path}")), format!("Storage error: {error}\r\n"));
    }
    assert!(terminal.says("storage stat").starts_with("Usage:\r\nstorage <cmd>"));
    assert!(terminal.says("storage mkdir \"/ext/a").starts_with("Usage:"));
}

#[test]
fn to_look_at_the_old_internal_memory_writes_nothing() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    let missing = "Storage error: file/dir not exist\r\n";
    for (line, says) in [
        ("list /int", "\tEmpty\r\n"),
        ("tree /int", "\tEmpty\r\n"),
        ("list /int/keys", missing),
        ("stat /int/x", missing),
        ("read /int/x", missing),
        ("md5 /int/x", missing),
        ("rename /ext/none /int/x", missing),
        ("copy /ext/none /int/x", missing),
        ("copy /int /ext/copy", ""),
        ("migrate /int /ext/other", ""),
    ] {
        assert_eq!(terminal.says(&format!("storage {line}")), says, "{line}");
        assert!(!terminal.files.has(".int"), "{line}");
    }
    assert!(terminal.says("storage stat /int").starts_with("Storage, "));
    assert!(terminal.files.has("copy"));
    for line in ["storage mkdir /int/keys", "storage copy /ext/copy /int/copy", "storage rename /ext/copy /int/moved"] {
        terminal.says("storage remove /ext/.int/keys");
        terminal.says("storage remove /ext/.int/copy");
        terminal.says("storage remove /ext/.int");
        assert!(!terminal.files.has(".int"));
        assert_eq!(terminal.says(line), "", "{line}");
        assert!(terminal.files.has(".int"));
    }
    terminal.says("storage remove /ext/.int/moved");
    terminal.says("storage remove /ext/.int");
    terminal.send(b"storage write_chunk /int/a 1\r");
    terminal.send(b"1");
    assert_eq!(terminal.files.read(".int/a").as_deref(), Some(&b"1"[..]));
}

#[test]
fn a_folder_is_listed_whole_on_every_card() {
    for image in cards() {
        let files = Files::new(image);
        let mut terminal = Terminal::ready(files, Fake::default());
        terminal.says("storage mkdir /ext/many");
        for number in 0..200 {
            terminal
                .files
                .save(&format!("many/ação número {number:03} com um nome comprido.txt"), &[b'x'; 3][..number % 4]);
        }
        let list = terminal.says("storage list /ext/many");
        let lines: Vec<_> = list.split("\r\n").collect();
        assert_eq!(lines.len(), 201);
        assert_eq!(lines[7], "\t[F] ação número 007 com um nome comprido.txt 3b");
        assert_eq!(lines[199], "\t[F] ação número 199 com um nome comprido.txt 3b");
    }
}

#[test]
fn a_tree_is_copied_joined_and_kept_apart_from_itself() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    let long: Vec<u8> = (0..5_000u32).map(|number| (number / 7) as u8).collect();
    for folder in ["a", "a/deep", "a/deep/er", "a/empty"] {
        terminal.says(&format!("storage mkdir /ext/{folder}"));
    }
    terminal.files.save("a/deep/er/long.bin", &long);
    terminal.files.save("a/none.txt", b"");
    assert_eq!(terminal.says("storage copy /ext/a /ext/b"), "");
    assert_eq!(terminal.files.read("b/deep/er/long.bin"), Some(long.clone()));
    assert_eq!(terminal.files.read("b/none.txt"), Some(Vec::new()));
    assert!(terminal.files.has("b/empty"));

    let taken = "Storage error: file/dir already exist\r\n";
    let bad = "Storage error: invalid name/path\r\n";
    assert_eq!(terminal.says("storage copy /ext/a /ext/b"), taken);
    assert_eq!(terminal.says("storage copy /ext/a/none.txt /ext/b/none.txt"), taken);
    assert_eq!(terminal.says("storage rename /ext/a/none.txt /ext/b/none.txt"), taken);
    assert_eq!(terminal.says("storage copy /ext/a /ext/A/deep/in"), bad);
    assert_eq!(terminal.says("storage rename /ext/a /ext/a/deep/in"), bad);
    assert_eq!(terminal.says("storage migrate /ext/a /ext/a/deep"), bad);
    assert_eq!(terminal.says("storage remove /ext/a"), "Storage error: access denied\r\n");

    // Both have each file, and the numbers go on until one is free.
    terminal.files.save("b/deep/er/long1.bin", b"another");
    assert_eq!(terminal.says("storage migrate /ext/a /ext/b"), "");
    assert!(!terminal.files.has("a"));
    assert_eq!(terminal.files.read("b/deep/er/long2.bin"), Some(long));
    assert_eq!(terminal.files.read("b/deep/er/long1.bin").as_deref(), Some(&b"another"[..]));
    assert_eq!(terminal.files.read("b/none1.txt"), Some(Vec::new()));
    // One that is not there is not wrong.
    assert_eq!(terminal.says("storage migrate /ext/a /ext/b"), "");
    assert_eq!(terminal.says("storage migrate /ext/b/none.txt /ext/b/none1.txt"), "");
    assert!(terminal.files.has("b/none11.txt"));

    // One goes into the folder that it is in, and has a folder with its own name.
    for folder in ["c", "c/d", "c/d/d", "c/d/d1", "c/d/e", "c/d/e/d"] {
        terminal.says(&format!("storage mkdir /ext/{folder}"));
    }
    for path in ["c/d/d/x", "c/d/d1/y", "c/d/e/d/z"] {
        terminal.files.save(path, path.as_bytes());
    }
    assert_eq!(terminal.says("storage migrate /ext/c/d /ext/C"), "");
    for (path, was) in [("c/d/x", "c/d/d/x"), ("c/d1/y", "c/d/d1/y"), ("c/e/d/z", "c/d/e/d/z")] {
        assert_eq!(terminal.files.read(path).as_deref(), Some(was.as_bytes()), "{path}");
    }
    assert!(!terminal.files.has("c/d2") && !terminal.files.has("c/d1/x"));
}

#[test]
fn a_copy_that_is_stopped_leaves_no_half_of_a_file() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    terminal.files.save("long", &vec![7; 100_000]);
    let free = run(terminal.files.get().space()).expect("the space").free;
    assert_eq!(terminal.shell.feed(b"storage copy /ext/long /ext/other\r"), 34);
    for _ in 0..60 {
        run(terminal.shell.work(&mut terminal.commands, 100));
        while terminal.shell.take(&mut [0; 64]) > 0 {}
    }
    assert!(!terminal.files.has("other"));
    assert!(run(terminal.files.get().space()).expect("the space").free < free);
    terminal.send(b"\x03");
    assert!(!terminal.files.has("other"));
    assert_eq!(run(terminal.files.get().space()).expect("the space").free, free);
}

#[test]
fn a_person_writes_a_text() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    let first = terminal.send(b"storage write /ext/notes.txt\r");
    assert!(first.ends_with(b"exit by Ctrl+C.\r\n"));
    let text = "uma linha\n".repeat(60);
    assert_eq!(terminal.send(text.as_bytes()), text.as_bytes());
    assert_eq!(terminal.send(b"\x03"), b"\r\n\r\n>: ");
    assert_eq!(terminal.files.read("notes.txt"), Some(text.clone().into_bytes()));
    // It goes on where that ended, also when the cable is pulled out.
    terminal.send(b"storage write /ext/notes.txt\r");
    terminal.send(b"mais");
    terminal.close();
    assert_eq!(terminal.files.read("notes.txt"), Some((text + "mais").into_bytes()));
}

#[test]
fn bytes_after_an_error_are_not_commands() {
    let mut terminal = Terminal::ready(empty_card(), Fake::default());
    terminal.files.save("full", b"");
    assert!(terminal.send(b"storage write_chunk /ext/full 2000\r").ends_with(b"Ready\r\n"));
    terminal.files.ram.fail_after(2, oxiflipper_storage::Fault::Damaged);
    let answer = terminal.send(&b"power off\r".repeat(200));
    assert_eq!(String::from_utf8_lossy(&answer), "Storage error: internal error\r\n\r\n>: ");
}

#[test]
fn a_card_that_is_gone_is_an_answer() {
    let files = Files::new(Image::load(crate::EXFAT));
    let mut terminal = Terminal::ready(files, Fake::default());
    terminal.files.ram.fail_after(0, oxiflipper_storage::Fault::Gone);
    // Only when something is read of it is it known that nothing is there.
    for line in ["md5 /ext/keep.txt", "read /ext/keep.txt", "mkdir /ext/dir/x", "copy /ext/keep.txt /ext/x"] {
        let answer = terminal.says(&format!("storage {line}"));
        assert!(answer.ends_with("Storage error: filesystem not ready\r\n"), "{line}: {answer:?}");
    }
    assert_eq!(terminal.says("storage stat /"), "Storage\r\n");
}
