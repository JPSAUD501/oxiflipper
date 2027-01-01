// SPDX-License-Identifier: GPL-3.0-only

//! Draws on a computer what the firmware draws on the Flipper, with the same code.

use std::{env, error::Error, fs, path::Path};

use oxiflipper_design::{Fit, Frame, HOLD, Key, Line, Text, Turn};
use oxiflipper_pretend::Heap;
use oxiflipper_protocol::oxi::ActorWay;
use oxiflipper_ui::{
    Beside, Code, Condition, Date, Erase, Erased, Has, LENT_PICTURE, Language, LockRecord, Problem, Programs, Reason,
    SdCard, Settings, Shell, Unreadable,
};
use oxiflipper_updating::Reader;

mod app_icons;
mod apps;
mod brand;
mod film;
mod gallery;
mod glides;
mod sounds;

use oxiflipper_pictures::Sheet;

type System = oxiflipper_catalog::System<Heap>;

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    match env::args().nth(1).as_deref() {
        Some("screens") => {
            screens(&root.join("docs/screens"))?;
            apps::write(&root.join("docs/screens/apps"))
        }
        Some("gallery") => {
            let folder = root.join("docs/design/gallery");
            gallery::write(&folder)?;
            glides::write(&folder)?;
            app_icons::write(&folder)
        }
        Some("brand") => brand::write(&root.join("assets/brand")),
        Some("film") => film::make(env::args().skip(2)),
        Some("sounds") => sounds::write(&root.join("target/sounds")),
        _ => Err("say what to make: screens, gallery, brand, sounds or a film".into()),
    }
}

/// Each screen in both ways to hold the device and in both languages, in a folder for each area.
fn screens(folder: &Path) -> Result<(), Box<dyn Error>> {
    if folder.exists() {
        // What is not a screen any more has no picture.
        fs::remove_dir_all(folder)?;
    }
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            let shell = |system| {
                let settings = Settings::new(language, turn);
                let mut shell = Shell::of_scene(system, settings);
                shell.condition = Some(condition());
                shell
            };
            let save = |Hand { mut shell, now, .. }: Hand, area: Option<&str>, words: &str| {
                // The dolphin draws itself first, what takes a while says so, and a question takes OK by then. It is a tick
                // each hundredth of a second.
                (1..=89).for_each(|step| shell.tick(now + 10 * step));
                let look = shell.look(0);
                let (own, screen) = look.name().split_once('.').unwrap_or((look.name(), "first"));
                let (area, screen) = area.map_or((own, screen), |area| (area, look.name()));
                let dash = if words.is_empty() { "" } else { "-" };
                let name = format!("{area}/{screen}{dash}{words}.{held}.{suffix}");
                let frame = shell.draw();
                gallery::check(&name, &frame, Fit::Shortened)?;
                Sheet { scale: 4, columns: 1, turn }.save(&[frame], &folder.join(format!("{name}.png")))
            };
            let mut result = Ok(());
            System::scenes(&mut |words, system| {
                if result.is_ok() {
                    result = save(Hand { shell: shell(system), now: 0, keeps: true }, None, words);
                }
            });
            result?;
            for guest in System::guests() {
                let mut first = shell(System::default());
                first.come(guest.scene()).map_err(|problem| format!("a guest has no room: {problem:?}"))?;
                save(Hand { shell: first, now: 0, keeps: true }, None, "")?;
                let Some(details) = guest.details() else { continue };
                let mut hand = Hand { shell: shell(System::default()), now: 0, keeps: true };
                _ = hand.shell.come(guest.scene());
                // Until the person saw it, a tick at a time.
                (0..100).for_each(|_| hand.wait(10));
                (0..details).for_each(|_| hand.press(Key::Down, TAP));
                hand.press(Key::Ok, TAP);
                save(hand, None, "")?;
            }

            updater(folder, language, suffix, turn, held)?;

            // What the device shows by itself is the same over every area.
            for (words, area, pose) in POSES {
                let mut hand = Hand { shell: shell(System::default()), now: 0, keeps: true };
                pose(&mut hand);
                save(hand, area.then_some("shell"), words)?;
            }
        }
    }
    Ok(())
}

/// What the updater shows, which has no shell around it, beside the screens before and after it.
fn updater(folder: &Path, language: Language, suffix: &str, turn: Turn, held: &str) -> Result<(), Box<dyn Error>> {
    /// The dolphin is over the sea.
    const AGE: u32 = 400;
    let mut result = Ok(());
    oxiflipper_updating::scenes(&mut |words, shows| {
        let name = format!("update/updater.{words}.{held}.{suffix}");
        let mut frame = Frame::new();
        shows.draw(&mut frame, Reader { language, turn }, AGE);
        if result.is_ok() {
            result = gallery::check(&name, &frame, Fit::Shortened).and_then(|()| {
                Sheet { scale: 4, columns: 1, turn }.save(&[frame], &folder.join(format!("{name}.png")))
            });
        }
    });
    result
}

/// What the device shows by itself, over whatever is there: what is special about it, whether it is of no area, and how to
/// get to it.
type Pose = (&'static str, bool, fn(&mut Hand));

const POSES: [Pose; 41] = [
    ("at-rest", false, |hand| hand.leaves_dolphin(18_000)),
    ("asleep", false, |hand| hand.leaves_dolphin(31_000)),
    ("", true, |hand| {
        hand.shell.has = Has { volume: true, light: true, bluetooth: true, turn_off: true };
        hand.shell.settings.sound = Some(true);
        hand.press(Key::Back, HOLD);
    }),
    ("while-others-find-it", true, |hand| hand.is_found()),
    ("while-others-find-it", true, |hand| {
        hand.is_found();
        hand.press(Key::Back, HOLD);
    }),
    ("", true, |hand| hand.shell.lock()),
    ("over-the-dolphin", true, |hand| {
        // One that plays already, because nothing reads the card here.
        System::scenes(&mut |words, system| {
            if words == "an-animation" {
                let settings = Settings::new(hand.shell.settings.language, hand.shell.settings.turn);
                hand.shell = Shell::of_scene(system, settings);
            }
        });
        hand.shell.condition = Some(condition());
        hand.shell.settings.lock_shows.dolphin = true;
        hand.shell.lock();
    }),
    ("with-a-passcode", true, |hand| hand.lock_with_code()),
    ("without-the-time", true, |hand| {
        hand.shell.settings.lock_shows.time = false;
        hand.shell.lock();
    }),
    ("", true, |hand| {
        hand.lock_with_code();
        hand.press(Key::Back, TAP);
        CODE[..2].iter().for_each(|key| hand.press(*key, TAP));
    }),
    ("a-wrong-one", true, |hand| {
        hand.lock_with_code();
        hand.give_wrong();
    }),
    ("waiting", true, |hand| {
        hand.wakes_after(2);
        hand.give_wrong();
    }),
    ("not-kept", true, |hand| {
        hand.lock_with_code();
        hand.keeps = false;
        hand.give_wrong();
    }),
    ("the-last-try", true, |hand| {
        hand.wakes_after(9);
        hand.shell.settings.lock.erase_after_ten = true;
        hand.press(Key::Back, TAP);
    }),
    ("", true, |hand| {
        hand.shell.has.turn_off = true;
        hand.shell.settings.sound = Some(true);
        hand.lock_with_code();
        hand.press(Key::Back, HOLD);
    }),
    ("", true, |hand| {
        hand.finds(Err(Unreadable));
        hand.press(Key::Back, TAP);
    }),
    ("", true, |hand| {
        hand.gives_the_last_wrong_one();
        hand.shell.has_erased(40);
        // The dolphin is out of the water by then.
        hand.wait(800);
    }),
    ("", true, |hand| {
        hand.gives_the_last_wrong_one();
        hand.shell.did_not_erase();
    }),
    ("", true, |hand| {
        hand.wakes(LockRecord { erase: Erase::Over(Erased::All), ..LockRecord::default() });
    }),
    ("but-not-the-card", true, |hand| {
        hand.wakes(LockRecord { erase: Erase::Over(Erased::AllButCard), ..LockRecord::default() });
    }),
    ("only-the-settings", true, |hand| {
        hand.wakes(LockRecord { erase: Erase::Over(Erased::Settings), ..LockRecord::default() });
    }),
    ("", true, |hand| {
        hand.shell.settings.code = Code::new(&CODE);
        hand.shell.ask_to_forget(0);
    }),
    ("", true, |hand| hand.shell.opens(Line::of(MOD))),
    ("", true, |hand| hand.shell.did_not_open(Line::of(MOD), problem(Reason::TooOld))),
    ("nothing-to-do", true, |hand| hand.shell.did_not_open(Line::of(MOD), problem(Reason::TooBig))),
    ("", true, |hand| {
        hand.shell.did_not_open(Line::of(MOD), problem(Reason::TooOld));
        // Nobody read it yet.
        hand.wait(1000);
        hand.press(Key::Down, TAP);
    }),
    ("a-new-level", false, |hand| hand.fills_level(7)),
    ("grown-up", false, |hand| {
        hand.fills_level(10);
        hand.press(Key::Ok, TAP);
    }),
    ("", true, |hand| {
        hand.shell.has.turn_off = true;
        if let Some(condition) = &mut hand.shell.condition {
            condition.has_cable = true;
        }
        // The last row of the panel.
        hand.press(Key::Back, HOLD);
        hand.press(Key::Up, TAP);
        hand.press(Key::Ok, HOLD);
        hand.wait(2000);
    }),
    ("while-an-agent-acts", true, |hand| _ = hand.shell.open("home.more", None)),
    ("", true, |hand| _ = hand.shell.lends("claude-pc", ActorWay::Usb)),
    ("of-a-module", true, |hand| _ = hand.shell.lends("", ActorWay::Header)),
    ("of-a-phone", true, |hand| _ = hand.shell.lends("", ActorWay::Bluetooth)),
    ("", true, |hand| {
        _ = hand.shell.lends("", ActorWay::Header);
        hand.shell.draws(&ball_game());
        hand.wait(2000);
    }),
    ("while-programs-are-connected", false, |hand| hand.is_used_by_programs()),
    ("while-watched", false, |hand| {
        hand.is_used_by_programs();
        // A screen without a line of its own.
        for key in [Key::Left, Key::Down, Key::Down, Key::Ok] {
            hand.press(key, TAP);
            hand.wait(1000);
        }
    }),
    ("at-rest-dark", false, |hand| {
        hand.shell.settings.display.dark = true;
        hand.leaves_dolphin(18_000);
    }),
    ("dark", false, |hand| {
        hand.shell.settings.display.dark = true;
        hand.press(Key::Left, TAP);
        hand.wait(1000);
    }),
    ("dark", true, |hand| hand.is_dark_on("settings.display")),
    ("dark", true, |hand| {
        hand.shell.settings.display.dark = true;
        hand.press(Key::Back, HOLD);
    }),
    ("dark", true, |hand| {
        hand.shell.settings.display.dark = true;
        hand.lock_with_code();
        hand.press(Key::Back, TAP);
    }),
];

/// What a program may draw: dark, so that it is clear where its picture ends.
fn ball_game() -> [u8; LENT_PICTURE] {
    let is_light = |x: usize, y: usize| {
        let is_paddle = matches!((x, y), (6..8, 20..36) | (120..122, 30..46));
        is_paddle || matches!((x, y), (80..84, 26..30)) || (63..65).contains(&x) && y % 8 < 4
    };
    let byte =
        |at: usize| (0..8).filter(|bit| !is_light(at % 16 * 8 + bit, at / 16)).fold(0, |byte, bit| byte | 1 << bit);
    std::array::from_fn(byte)
}

const CODE: [Key; 4] = [Key::Up, Key::Right, Key::Ok, Key::Left];
const MOD: &str = "Snake";
/// How long a key is down for a press.
const TAP: u32 = 50;

fn problem(reason: Reason) -> Problem {
    let path = Line::of("/ext/apps/Games/snake.fap");
    Problem { made_for: Text::of("1.2"), this_has: Text::of("2.0"), ..Problem::new(reason, path) }
}

/// Whoever holds the device, for as long as it takes to get there.
struct Hand {
    shell: Shell<System>,
    now: u32,
    /// Whether what the lock has to find again can be written down.
    keeps: bool,
}

impl Hand {
    fn is_dark_on(&mut self, screen: &str) {
        self.shell.settings.display.dark = true;
        _ = self.shell.open(screen, None);
        // Until nothing says that a program opened it.
        self.wait(5000);
    }

    /// As the person sees the key.
    fn press(&mut self, key: Key, milliseconds: u32) {
        let key = self.shell.settings.turn.pressed(key);
        self.shell.down(key, self.now);
        self.wait(milliseconds);
        self.shell.up(key, self.now);
        self.wait(TAP);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.now += milliseconds;
        self.shell.tick(self.now);
        if let Some(record) = self.shell.lock_to_keep() {
            self.shell.lock_is_kept(&record, self.keeps);
        }
    }

    /// The device starts, and stays there until every wait is over.
    fn wakes(&mut self, record: LockRecord) {
        self.finds(Ok(record));
    }

    fn finds(&mut self, found: Result<LockRecord, Unreadable>) {
        self.shell.bring_back_lock(found, self.now);
        self.shell.start_up(self.now);
        self.wait(5 * 60_000);
    }

    /// With so many wrong passcodes in a row before.
    fn wakes_after(&mut self, wrong: u8) {
        self.wakes(LockRecord { code: Code::new(&CODE), wrong, is_locked: true, erase: Erase::No });
    }

    fn give_wrong(&mut self) {
        self.press(Key::Back, TAP);
        CODE.iter().for_each(|_| self.press(Key::Down, TAP));
    }

    fn gives_the_last_wrong_one(&mut self) {
        self.wakes_after(9);
        self.shell.settings.lock.erase_after_ten = true;
        self.give_wrong();
    }

    /// Nobody touches a key while the dolphin is there.
    fn leaves_dolphin(&mut self, milliseconds: u32) {
        _ = self.shell.open("home.dolphin", None);
        self.wait(milliseconds);
    }

    /// Its passport, with the last point that this level takes.
    fn fills_level(&mut self, level: u8) {
        let dolphin = &mut self.shell.home.dolphin;
        dolphin.set_level(level);
        let left = dolphin.progress().map_or(0, |(now, all)| all - now);
        dolphin.set_points(dolphin.points() + left);
        _ = self.shell.open("home.passport", None);
        // Until nothing says that a program opened it.
        self.wait(5000);
    }

    /// The beacon goes on, and there is no card.
    fn is_found(&mut self) {
        self.shell.was_on(Beside::Beacon);
        self.shell.sd_card(SdCard::Missing);
    }

    /// By each way that there is, and one of them looks along.
    fn is_used_by_programs(&mut self) {
        if let Some(condition) = &mut self.shell.condition {
            condition.is_connected = true;
            condition.programs = Programs { by_cable: true, by_module: true, is_watching: true };
        }
    }

    fn lock_with_code(&mut self) {
        self.shell.settings.code = Code::new(&CODE);
        self.shell.lock();
    }
}

/// An afternoon that the pictures show.
fn condition() -> Condition {
    Condition {
        time: Text::of("14:32"),
        date: Some(Date { weekday: 5, day: 25, month: 12 }),
        battery: Some(78),
        name: Text::of("Tucano"),
        ..Condition::default()
    }
}
