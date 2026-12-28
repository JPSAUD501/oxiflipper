// SPDX-License-Identifier: GPL-3.0-only

//! The lines of a terminal, as somebody who has scripts for Momentum's app gives them.

use oxiflipper_design::{Key, Touch, Turn};
use oxiflipper_kit::{
    App, Battery, Card, Clock, DateTime, Hours, Language, Naming, NoHardware, Note, Order, Random, Sound, Units, With,
};
use oxiflipper_stage::{Body, Slot};
use oxiflipper_totp::Authenticator;
use oxiflipper_totp::command::Input;

struct Silence;

impl Sound for Silence {
    fn play(&mut self, notes: &[Note]) -> usize {
        notes.len()
    }

    fn add(&mut self, notes: &[Note]) -> usize {
        notes.len()
    }

    fn stream(&mut self, _rate: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}

struct Terminal {
    app: Authenticator,
    slot: Slot,
    now: u32,
}

fn with<R>(slot: &mut Slot, now: u32, act: impl FnOnce(&mut With<'_>) -> R) -> R {
    let time = DateTime::from_seconds(1_798_209_120);
    act(&mut With {
        now,
        language: Language::English,
        units: Units::Metric,
        name: "Flipper",
        turn: Turn::Landscape,
        clock: Clock { time, millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear },
        battery: Battery::default(),
        naming: Naming::default(),
        random: &mut Random::new(1),
        files: slot,
        sound: &mut Silence,
        device: &mut Body::default().device(Authenticator::RIGHTS),
        hardware: &mut NoHardware,
        room: &mut [],
    })
}

/// As the platform opens it.
fn open(slot: &mut Slot) -> Authenticator {
    with(slot, 0, |with| {
        let mut app = Authenticator::open(None, with);
        app.opened(None, with);
        app
    })
}

impl Terminal {
    /// Opened for the first time, with no PIN.
    fn new() -> Self {
        let mut slot = Slot::new(Card::In(&[]));
        let app = open(&mut slot);
        let mut terminal = Self { app, slot, now: 0 };
        terminal.touch(Key::Ok);
        terminal.work();
        terminal
    }

    fn touch(&mut self, key: Key) {
        let Self { app, slot, now } = self;
        with(slot, *now, |with| app.touch(Touch::Press(key), key == Key::Ok, with));
    }

    /// As the platform does it, until there is nothing more to do now.
    fn work(&mut self) {
        while self.app.wakes().is_some_and(|then| then.wrapping_sub(self.now) as i32 <= 0) {
            let Self { app, slot, now } = self;
            with(slot, *now, |with| app.wake(with));
        }
        self.now += 10;
    }

    /// What is on the terminal after the line, with these keys after it and those on the device.
    fn run(&mut self, line: &str, typed: &str, keys: &[Key]) -> String {
        let mut out = String::new();
        let (mut typed, mut keys) = (typed.bytes(), keys.iter());
        let mut input = Input::Line(line);
        for _ in 0..1_000 {
            let Self { app, slot, now } = self;
            if with(slot, *now, |with| app.command(input, &mut out, with)).is_over {
                self.work();
                return out;
            }
            self.work();
            if let Some(key) = keys.next() {
                self.touch(*key);
            }
            input = typed.next().map_or(Input::Time, Input::Key);
        }
        panic!("{line} never ends, after {out}");
    }

    fn list(&mut self) -> Vec<String> {
        self.run("list --tsv", "", &[]).lines().skip(1).map(str::to_owned).collect()
    }
}

#[test]
fn accounts_are_added_moved_changed_and_deleted() {
    let mut terminal = Terminal::new();
    assert_eq!(terminal.run("ls", "", &[]), "There are no tokens\r\n");
    terminal.run("add \"My mail\" -a sha256 -d 8 -l 60 -b enter", "JBSWY3DPEHPK3PXP\r", &[]);
    terminal.run("add Game -a steam -d 5 -e base64 -u", "SGVsbG8h3q2+7w==\r", &[]);
    let added = terminal.run("add Bank -t hotp -i 7", "JBSWY3DP\r", &[]);
    assert!(added.ends_with("\x1b[92mToken \"Bank\" has been successfully added\r\n\x1b[0m"), "{added:?}");
    assert!(!added.contains("JBSW"), "the secret is only shown to who asks for it");
    let table = "\
        +-----+---------------------------+--------+----+------+\r\n\
        | #   | Name                      | Algo   | Ln | Type |\r\n\
        +-----+---------------------------+--------+----+------+\r\n\
        | 1   | My mail                   | sha256 | 8  | totp |\r\n\
        | 2   | Game                      | steam  | 5  | totp |\r\n\
        | 3   | Bank                      | sha1   | 6  | hotp |\r\n\
        +-----+---------------------------+--------+----+------+\r\n";
    assert_eq!(terminal.run("list", "", &[]), table);

    terminal.run("mv 3 1", "", &[]);
    terminal.run("update 2 -n Letters -d 6", "", &[]);
    terminal.run("rm 3", "n", &[]);
    assert_eq!(terminal.list(), ["1\tBank\tsha1\t6\thotp", "2\tLetters\tsha256\t6\ttotp", "3\tGame\tsteam\t5\ttotp"]);
    terminal.run("rm 1 -f", "", &[]);
    assert_eq!(terminal.list(), ["1\tLetters\tsha256\t6\ttotp", "2\tGame\tsteam\t5\ttotp"]);

    // Somebody has to say yes on the device.
    let refused = terminal.run("export", "", &[Key::Ok]);
    assert!(!refused.contains("otpauth"), "{refused:?}");
    let all = terminal.run("export", "", &[Key::Down, Key::Ok]);
    let addresses: Vec<&str> = all.lines().filter(|line| line.starts_with("otpauth")).collect();
    assert_eq!(
        addresses,
        [
            "otpauth://totp/Letters?secret=JBSWY3DPEHPK3PXP&algorithm=sha256&digits=6&period=60",
            "otpauth://totp/Game?secret=JBSWY3DPEHPK3PXP&algorithm=steam&digits=5&period=30",
        ]
    );
}

#[test]
fn a_command_that_makes_no_sense_changes_nothing() {
    let mut terminal = Terminal::new();
    terminal.run("add Mail", "JBSWY3DP\r", &[]);
    let before = terminal.slot.text("totp.conf").map(str::to_owned);
    let typed = [
        ("add Other", "9\r"),
        ("add Other", "JBSW\x03"),
        ("add Other -d 7", ""),
        ("update 2 -d 8", ""),
        ("rm 0", ""),
        ("mv 1 1", ""),
        ("tz 15", ""),
        ("notify loud", ""),
        ("automation -k abc", ""),
        ("pin", ""),
        ("pin set -c 11", ""),
        // Nobody made a key there.
        ("pin set -c 12", ""),
        ("reset", "no\r"),
    ];
    for (line, keys) in typed {
        terminal.run(line, keys, &[]);
        assert_eq!(terminal.slot.text("totp.conf").map(str::to_owned), before, "after {line}");
    }
}

#[test]
fn a_pin_from_the_terminal_is_asked_for_on_the_device() {
    let mut terminal = Terminal::new();
    terminal.run("add Mail", "JBSWY3DP\r", &[]);
    terminal.run("tz -3.5", "", &[]);
    let changed = terminal.run("pin set", "\x1b[A\x1b[D\r", &[]);
    assert!(changed.ends_with("\x1b[92mPIN has been successfully changed\r\n\x1b[0m"), "{changed:?}");

    let Terminal { slot, .. } = terminal;
    let mut slot = slot;
    let app = open(&mut slot);
    let mut terminal = Terminal { app, slot, now: 0 };
    let listed = terminal.run("list --tsv", "", &[Key::Up, Key::Left, Key::Ok]);
    assert!(listed.starts_with("Pleases enter PIN on your flipper device\r\n"), "{listed:?}");
    assert!(listed.ends_with("1\tMail\tsha1\t6\ttotp\r\n"), "{listed:?}");
    assert!(terminal.run("tz", "", &[]).contains("Current timezone offset is -3.5"));
}

#[test]
fn the_settings_of_the_terminal_are_kept_until_a_reset() {
    let mut terminal = Terminal::new();
    terminal.run("add Bank -t hotp -i 7 -b tab -b slower", "JBSWY3DP\r", &[]);
    let details = "Property\tValue\r\nIndex\t1\r\nType\thotp\r\nName\tBank\r\nHashing algorithm\tsha1\r\n\
        Number of digits\t6\r\nToken counter\t7\r\nAutomation features\tType <Tab> key at the end\r\n\
        \tType slower\r\n";
    assert_eq!(terminal.run("lsattr 1 --tsv", "", &[]), details);

    let color = |text: String| text.replace("\x1b[92m", "").replace("\x1b[96m", "").replace("\x1b[0m", "");
    let set = color(terminal.run("automation bt usb -k azerty -w 1.5", "", &[]));
    assert_eq!(set, "Automation method is set to \"usb\" and \"bt\" (AZERTY) [1.5 sec.]\r\n");
    terminal.run("notify vibro", "", &[]);
    assert_eq!(color(terminal.run("notify", "", &[])), "Current notification method is \"vibro\"\r\n");
    let file = terminal.slot.text("totp.conf").expect("a file");
    let expected = "NotificationMethod: 2\nAutomationMethod: 3\nAutomationKbLayout: 1\nBadBTProfile: 0\n\
        AutomationInitialDelay: 1500\n";
    assert!(file.contains(expected), "{file}");

    terminal.run("reset", "yes\r", &[]);
    assert_eq!(terminal.slot.text("totp.conf"), None);
    terminal.touch(Key::Ok);
    terminal.work();
    assert_eq!(terminal.run("ls", "", &[]), "There are no tokens\r\n");
    assert!(terminal.run("notify", "", &[]).contains("\"sound\""));
}
