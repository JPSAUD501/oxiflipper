// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// How often somebody looks who never rests, in milliseconds.
const GRID: u32 = 10;

const SCREENS: [Screen; 17] = [
    Screen::Home,
    Screen::Gate,
    Screen::Typing,
    Screen::Sent,
    Screen::Script,
    Screen::Finished,
    Screen::Question,
    Screen::QuestionOverSending,
    Screen::Allowed,
    Screen::Alarm,
    Screen::Late,
    Screen::Layer,
    Screen::Other,
    Screen::Pressed,
    Screen::Named,
    Screen::NamedForGood,
    Screen::Mod,
];

/// Always the same numbers.
struct Dice(u32);

impl Dice {
    fn throw(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % sides
    }
}

/// What somebody does with the device at one moment.
#[derive(Clone, Copy, Debug)]
enum Doing {
    Down(Key),
    Up(Key),
    Comes(Screen),
}

fn act(shell: &mut Shell<Screen>, doing: Option<Doing>, now: u32) {
    match doing {
        Some(Doing::Down(key)) => shell.down(key, now),
        Some(Doing::Up(key)) => shell.up(key, now),
        Some(Doing::Comes(screen)) => {
            shell.tick(now);
            let _ = shell.happened(|app| {
                *app = screen;
                Change::Opened
            });
            shell.tick(now);
        }
        None => shell.tick(now),
    }
    if let Some(record) = shell.lock_to_keep() {
        shell.lock_is_kept(&record, true);
        shell.tick(now);
    }
    shell.show_on(&mut Frame::new());
}

/// Who only comes back when the shell says so sees what somebody sees who looks a hundred times a second, and as soon.
#[test]
fn nobody_misses_anything_by_resting() {
    for seed in 1..=60_u32 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9));
        let new = || {
            let mut settings = Settings { sound: Some(true), ..settings(Turn::Landscape) };
            settings.lock.after = if seed % 2 == 0 { LockAfter::Seconds10 } else { LockAfter::Never };
            settings.code = if seed % 4 == 0 { Code::new(&[Key::Up, Key::Down, Key::Up, Key::Ok]) } else { None };
            Shell::new(Screen::Home, settings)
        };
        let (mut always, mut rests) = (new(), new());
        // The clock goes round on the way.
        let start = u32::MAX - 30_000;
        always.start_up(start);
        rests.start_up(start);
        let (mut now, mut next) = (start, start);
        let mut down = None;
        let mut busy_until = 0_u32;
        for step in 0..12_000 {
            now = now.wrapping_add(GRID);
            // Somebody uses it for a while, and then nobody does.
            if step >= busy_until && dice.throw(1500) == 0 {
                busy_until = step + dice.throw(400);
            }
            let is_busy = step < busy_until;
            let doing = match down {
                Some(key) if dice.throw(25) == 0 => {
                    down = None;
                    Some(Doing::Up(key))
                }
                None if is_busy && dice.throw(20) == 0 => {
                    let key = Key::ALL[dice.throw(6) as usize];
                    down = Some(key);
                    Some(Doing::Down(key))
                }
                None if is_busy && dice.throw(60) == 0 => {
                    Some(Doing::Comes(SCREENS[dice.throw(SCREENS.len() as u32) as usize]))
                }
                _ => None,
            };
            act(&mut always, doing, now);
            if doing.is_some() || now.wrapping_sub(next) < u32::MAX / 2 {
                act(&mut rests, doing, now);
                next = now.wrapping_add(rests.rests_for());
            }
            let seen = |shell: &Shell<Screen>| (shell.says_now(), shell.is_lit(), shell.is_locked(), shell.app);
            assert!(seen(&always) == seen(&rests), "{seed} at {step}: {:?} {:?}", seen(&always), seen(&rests));
            assert!(always.shown == rests.shown, "{seed} at {step}: another picture of {:?}", always.app);
        }
    }
}

#[test]
fn a_still_picture_lets_the_device_rest() {
    let mut shell = shell(Screen::Allowed);
    wait(&mut shell, 5000);
    let now = shell.now;
    let mut looks = 0;
    while shell.now.wrapping_sub(now) < 10_000 {
        shell.tick(shell.now + shell.rests_for());
        assert!(!shell.show_on(&mut Frame::new()));
        looks += 1;
    }
    assert!(looks <= 14, "{looks}");
}
