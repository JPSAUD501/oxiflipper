// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card may do with the pins. The app here says anything, so only the guard stands before the driver.

use oxiflipper_calls::{I2cAsk, Request, Rest, Row, Steps, Ways, Wired, Writer, put_pin_news, read_answer};
use oxiflipper_kit::{
    Ban, By, Drive, Ending, I2cAddress, News, Part, Pin, Pull, Refusal, Right, Rights, SerialPort, SerialSettings,
    Shift, SpiMode, SpiSettings, signal::Level,
};
use oxiflipper_sandbox::Drivers;

use super::*;

/// A driver that does all that it is asked, and writes down what that was.
#[derive(Default)]
struct Driver {
    done: Vec<String>,
    refuses: Option<Refusal>,
    /// How many bytes it says that it read, whatever it was asked for.
    says: usize,
}

/// The driver, which the test looks at when the app is over.
struct Lent<'d>(&'d RefCell<Driver>);

impl Drivers for Lent<'_> {
    async fn wired(&mut self, wired: Wired<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let mut driver = self.0.borrow_mut();
        driver.done.push(format!("{wired:?}").split([' ', '(']).next().unwrap_or_default().to_owned());
        to.raw(&vec![7; driver.says]);
        driver.refuses.map_or(Ok(()), Err)
    }

    async fn stop(&mut self, part: Part) {
        self.0.borrow_mut().done.push(format!("stop {part:?}"));
    }
}

const RIGHTS: Rights = Rights::NONE.with(Right::Pins);
const DRIVE: Wired<'static> = Wired::Drive { pin: Pin::A7, how: Drive::Both, level: Level::Low };
const SET: Wired<'static> = Wired::Set(Pin::A7, Level::High);
const TALK: Wired<'static> = Wired::OpenSerial(SerialPort::Main, Ways::Both, SerialSettings::new(9_600));
const HEAR: Wired<'static> = Wired::OpenSerial(SerialPort::Main, Ways::Hears, SerialSettings::new(9_600));
const WRITE: Wired<'static> = Wired::Write(SerialPort::Main, b"?");
const NO_KEY: Result<(), Refusal> = Err(Refusal::NotAllowed(Ban::Key));

#[derive(Clone, Copy, Debug)]
enum Ask {
    Stop(Part),
    Wired(Wired<'static>),
}

/// What the app asks for during one event, and the answer that it gets to each.
type Asked = Vec<(Ask, Result<(), Refusal>)>;

fn wired(asked: &[(Wired<'static>, Result<(), Refusal>)]) -> Asked {
    asked.iter().map(|(wired, answer)| (Ask::Wired(*wired), *answer)).collect()
}

/// An app that asks for all of this and then shows its word.
fn during(asked: Asked) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut before = None;
    for (ask, answer) in asked {
        let step: Step = match ask {
            Ask::Stop(part) => asks(Request::Stop(part)),
            Ask::Wired(wired) => Box::new(move |desk, _| {
                let length = write(desk, |to| {
                    to.put(Request::Wired(Rest::FOLLOWS));
                    to.put(wired);
                });
                left(Call::Ask, length)
            }),
        };
        steps.push(expects(before, step));
        before = Some((ask, answer));
    }
    steps.push(expects(before, offers(Action::press("Go").sends())));
    steps
}

fn expects(before: Option<(Ask, Result<(), Refusal>)>, mut then: Step) -> Step {
    Box::new(move |desk, length| {
        if let Some((ask, answer)) = before {
            assert_eq!(read_answer(&mut Reader::new(&desk[..length])), Ok(answer), "{ask:?}");
        }
        then(desk, length)
    })
}

enum Then {
    /// A key that `sends` on the picture, and what the app does then.
    Key(Asked),
    /// A timer.
    Timer(Asked),
    Tells(News<'static>, Asked),
    Locks(bool),
}

enum Hears {
    Key,
    Timer,
    News(News<'static>),
}

/// Goes through all of it with one app, and gives what got to the driver.
fn play(rights: Rights, driver: Driver, all: Vec<Then>) -> Vec<String> {
    let (room, screen, driver) = (Room::new(), Screen::new(), RefCell::new(driver));
    let mut steps = vec![offers(Action::press("Go").sends())];
    let mut events = vec![Ok(Hears::Timer)];
    for then in all {
        let (hears, asked) = match then {
            Then::Key(asked) => (Hears::Key, asked),
            Then::Timer(asked) => (Hears::Timer, asked),
            Then::Tells(news, asked) => (Hears::News(news), asked),
            Then::Locks(is_locked) => {
                events.push(Err(is_locked));
                continue;
            }
        };
        events.push(Ok(hears));
        steps.extend(during(asked));
    }
    let window = &Window::new(rights, rights);
    let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
    room.run(with(window, Lent(&driver), async {
        for event in events {
            let heard = match event {
                Err(is_locked) => {
                    window.lock(is_locked);
                    continue;
                }
                Ok(Hears::Key) => tell(&mut guest, OK, NOW, |_| ()).await,
                Ok(Hears::Timer) => tell(&mut guest, Event::Wake, NOW, |_| ()).await,
                Ok(Hears::News(news)) => {
                    let (heard, crosses) = comes(&mut guest, async { window.tell(&news, put_pin_news) }).await;
                    assert!(crosses);
                    heard.map(|heard| heard.expect("it is news"))
                }
            };
            assert_eq!(heard, Ok(()));
        }
    }));
    driver.into_inner().done
}

#[test]
fn an_app_drives_a_pin_only_after_a_key_that_says_so() {
    let watch = Wired::Watch { pin: Pin::B2, pull: Pull::Up };
    let all = vec![
        Then::Timer(wired(&[(watch, Ok(())), (DRIVE, NO_KEY), (SET, NO_KEY), (Wired::PowerOn, NO_KEY)])),
        Then::Key(wired(&[(SET, NO_KEY), (DRIVE, Ok(())), (SET, Ok(()))])),
        // The key was for the board, so more of it takes no other, and what the app did not begin does.
        Then::Timer(wired(&[(DRIVE, Ok(())), (SET, Ok(())), (TALK, NO_KEY), (Wired::RestartPower { off: 9 }, NO_KEY)])),
        Then::Tells(News::Ended(Part::Pins, Ending::Stopped), wired(&[(SET, NO_KEY), (DRIVE, NO_KEY)])),
    ];
    assert_eq!(play(RIGHTS, Driver::default(), all), ["Watch", "Drive", "Set", "Drive", "Set"]);
}

#[test]
fn what_the_app_stopped_takes_a_key_again() {
    let stop = (Ask::Stop(Part::Pins), Ok(()));
    let mut asked = wired(&[(DRIVE, Ok(())), (TALK, Ok(())), (WRITE, Ok(()))]);
    asked.push(stop);
    let close = Wired::Close(SerialPort::Main);
    let all = vec![
        Then::Key(asked),
        Then::Timer(wired(&[(DRIVE, NO_KEY), (WRITE, Ok(())), (HEAR, Ok(())), (WRITE, NO_KEY), (TALK, NO_KEY)])),
        Then::Key(wired(&[(TALK, Ok(())), (close, Ok(())), (TALK, Ok(()))])),
        Then::Timer(wired(&[(close, Ok(())), (WRITE, NO_KEY), (TALK, NO_KEY)])),
    ];
    assert!(play(RIGHTS, Driver::default(), all).contains(&"stop Pins".to_owned()));
}

#[test]
fn under_the_lock_there_is_nothing_and_the_5_v_stay() {
    let locked = Err(Refusal::NotAllowed(Ban::Locked));
    let restart = Wired::RestartPower { off: 9 };
    let all = vec![
        Then::Key(wired(&[(DRIVE, Ok(())), (Wired::PowerOn, Ok(()))])),
        Then::Locks(true),
        Then::Key(wired(&[(DRIVE, locked), (HEAR, locked), (restart, locked), (Wired::IsPowerOn, Ok(()))])),
        Then::Locks(false),
        Then::Timer(wired(&[(SET, NO_KEY), (restart, Ok(())), (HEAR, Ok(()))])),
    ];
    play(RIGHTS, Driver::default(), all);
}

#[test]
fn without_the_right_a_key_changes_nothing() {
    let refused = Err(Refusal::NotAllowed(Ban::Right(Right::Pins)));
    let level = Wired::Level(Pin::B2);
    let all = vec![Then::Key(wired(&[(DRIVE, refused), (level, refused), (Wired::PowerOn, refused)]))];
    assert!(play(Rights::NONE.with(Right::Radio), Driver::default(), all).is_empty());
}

#[test]
fn what_the_driver_refused_did_not_begin() {
    let refusal = Refusal::InUse(By::Module);
    let all = vec![Then::Key(wired(&[(DRIVE, Err(refusal)), (SET, NO_KEY)])), Then::Timer(wired(&[(DRIVE, NO_KEY)]))];
    assert_eq!(play(RIGHTS, Driver { refuses: Some(refusal), ..Driver::default() }, all), ["Drive"]);
}

/// The kit asks for none of this, but an app is not bound to the kit.
#[test]
fn what_the_pins_cannot_do_never_gets_to_the_driver() {
    let read = |count| Steps::new([I2cAsk::Read(count)].into_iter()).expect("one is few");
    let spi = SpiSettings::new(1_000_000, SpiMode::Mode0);
    const ENDLESS: &[Shift] = &[Shift { beats: 33, write: [None; 2], read: Some(Pin::A6) }];
    let refused = [
        Wired::Millivolts(Pin::B2),
        Wired::Sample { pins: Row::new(&[]).expect("none are few"), rate: 10 },
        Wired::Ask { pin: Pin::B2, low: u32::MAX, silence: 1 },
        Wired::Wave { pin: Pin::B2, frequency: 1_000, duty: 1 },
        Wired::Wave { pin: Pin::A7, frequency: 0, duty: 1 },
        Wired::Sound(Pin::B2),
        Wired::Oppose(Pin::A7, Pin::A7),
        Wired::Shift { clock: Pin::A7, speed: 1, steps: Row::new(ENDLESS).expect("one is few") },
        Wired::OpenI2c { speed: 0 },
        Wired::I2c { address: I2cAddress::Short(0x80), steps: read(1) },
        Wired::I2c { address: I2cAddress::Short(0x23), steps: read(u16::MAX) },
        Wired::OpenSpi(SpiSettings { bits: 99, ..spi }),
        Wired::Spi { write: &[], read: u16::MAX, goes_on: false },
        Wired::OpenSerial(SerialPort::Main, Ways::Both, SerialSettings::new(0)),
    ];
    let begins = [(DRIVE, Ok(())), (Wired::OpenSpi(spi), Ok(()))];
    let impossible = refused.map(|wired| (wired, Err(Refusal::NotPossible)));
    let all = vec![Then::Key(wired(&[&begins[..], &impossible].concat()))];
    assert_eq!(play(RIGHTS, Driver::default(), all), ["Drive", "OpenSpi"]);
}

/// An app gets no more than fits on its desk, whatever a driver says, and is not over because of it.
#[test]
fn an_answer_that_does_not_fit_is_a_broken_one() {
    let level = (Wired::Level(Pin::A7), Err(Refusal::Broken));
    play(RIGHTS, Driver { says: REQUEST, ..Driver::default() }, vec![Then::Timer(wired(&[level, level]))]);
}
