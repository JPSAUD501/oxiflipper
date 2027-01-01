// SPDX-License-Identifier: GPL-3.0-only

//! What the works do, where nobody but the trial sees it. No card is in, and nothing is wired to the header but one pin.

use core::{
    cell::{Cell, RefCell},
    task::{Context, Poll},
};

use embassy_time::Instant;
use oxiflipper_badusb::Layout;
use oxiflipper_design::Text;
use oxiflipper_hid::{Key, Lamps, Name, Report};
use oxiflipper_ports::{
    Ask, Bridge, BridgeNews, Card, Clock, Connected, DoorNews, DoorReader, Drives, Fault, Gone, HeardByte, Holder,
    Keyboard, Me, ModuleEnd, Modules, NoAnswer, NoneLeft, NotReady, Pin, PinSet, Pins, Power, Pull, Random,
    SerialBridge, SerialEar, SerialLine, Supply, Taken, Use, Wires,
};
use oxiflipper_storage::{Error, File, Stamp};

pub struct Time;

impl Clock for Time {
    fn now(&self) -> u64 {
        Instant::now().as_millis()
    }

    fn date(&self) -> Stamp {
        Stamp { year: 2026, month: 12, day: 26, hour: 12, minute: 0, second: 0 }
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        if self.now() >= moment {
            return Poll::Ready(());
        }
        embassy_time_driver::schedule_wake(Instant::from_millis(moment).as_ticks() + 1, cx.waker());
        Poll::Pending
    }
}

pub struct NoCard;

impl Card for NoCard {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut Ask<'_>, _: Option<&mut File>) -> Poll<Result<(), Error>> {
        Poll::Ready(Err(Error::Gone))
    }

    fn give_up(&self) {}
}

pub struct Always(pub u8);

impl Random for Always {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoneLeft> {
        bytes.fill(self.0);
        Ok(())
    }
}

/// A computer that is there as soon as somebody types, and what it makes of that.
#[derive(Default)]
pub struct Computer {
    since: Cell<Option<u64>>,
    /// The last letter, for as long as its key is down.
    down: Cell<Option<char>>,
    pub typed: RefCell<Text<16>>,
}

impl Keyboard for &Computer {
    fn begin(&mut self, _: &Me, _: bool) -> Result<(), NotReady> {
        self.since.set(Some(Time.now()));
        Ok(())
    }

    fn poll_computer(&mut self, _: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>> {
        let since = self.since.get();
        if since == known { Poll::Pending } else { Poll::Ready(since) }
    }

    fn poll_send(&mut self, _: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>> {
        if let Report::Keyboard(keyboard) = report {
            let is_down = |letter: &char| {
                let stroke = Layout::US.stroke(*letter);
                stroke.is_some_and(|(held, key)| keyboard.modifiers == held && keyboard.keys.contains(key))
            };
            let enter = keyboard.keys.contains(Key::ENTER).then_some('\n');
            let letter = (' '..='~').find(is_down).or(enter);
            if let Some(letter) = letter.filter(|_| letter != self.down.get()) {
                self.typed.borrow_mut().push(letter);
            }
            self.down.set(letter);
        }
        Poll::Ready(Ok(()))
    }

    fn called(&self) -> Name<19> {
        Name::new("Keyboard")
    }

    fn lamps(&self) -> Option<Lamps> {
        None
    }

    fn rest(&mut self) {
        self.since.set(None);
    }
}

/// The header, where only pin 2 is looked at.
#[derive(Default)]
pub struct Header {
    pub is_high: Cell<bool>,
}

impl Pins for &Header {
    fn uses(&self) -> [Use; Pin::PLACES] {
        [Use::Free; Pin::PLACES]
    }

    fn user(&self) -> Option<Holder> {
        None
    }

    fn take(&mut self, _: PinSet, _: bool) -> Result<(), Taken> {
        Ok(())
    }

    fn drive(&mut self, pin: Pin, to: Drives) {
        if pin == Pin::A7 {
            self.is_high.set(to == Drives::High);
        }
    }

    fn listen(&mut self, _: Pin, _: Pull) {}

    fn is_high(&self, pin: Pin) -> bool {
        pin == Pin::A7 && self.is_high.get()
    }

    fn changes(&self, _: Pin) -> u32 {
        0
    }

    fn stays(&mut self, _: Pin, _: &mut [u32]) -> usize {
        0
    }

    fn poll_volts(&mut self, _: &mut Context<'_>, _: Pin) -> Poll<Option<u16>> {
        Poll::Ready(Some(330))
    }

    fn lost(&self) -> Option<Taken> {
        None
    }

    fn rest(&mut self) {
        self.is_high.set(false);
    }
}

pub struct Nothing;

impl Power for Nothing {
    fn supply(&self) -> Supply {
        Supply::Off
    }

    fn poll_on(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Fault>> {
        Poll::Ready(Err(Fault::BatteryLow))
    }

    fn turn_off(&mut self) {}

    fn poll_volts(&mut self, _: &mut Context<'_>) -> Poll<Option<u16>> {
        Poll::Ready(None)
    }

    fn needs_low_rail(&self) -> bool {
        false
    }

    fn set_low_rail(&mut self, _: bool) -> bool {
        true
    }
}

impl Wires for Nothing {
    fn take(&mut self, _: bool) -> Result<(), Taken> {
        Ok(())
    }

    fn poll_talk(&mut self, _: &mut Context<'_>, _: u8, _: &[u8], _: &mut [u8]) -> Poll<Result<(), NoAnswer>> {
        Poll::Ready(Err(NoAnswer::Nobody))
    }

    fn rest(&mut self) {}
}

impl SerialBridge for Nothing {
    fn begin(&mut self, _: &Bridge, _: bool) -> Result<(), Taken> {
        Ok(())
    }

    fn poll_news(&mut self, _: &mut Context<'_>) -> Poll<BridgeNews> {
        Poll::Pending
    }

    fn poll_send(&mut self, _: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        Poll::Ready(bytes.len())
    }

    fn rest(&mut self) {}
}

impl SerialEar for Nothing {
    fn begin(&mut self, _: &SerialLine, _: bool) -> Result<(), Taken> {
        Ok(())
    }

    fn poll_hear(&mut self, _: &mut Context<'_>, _: &mut [u8]) -> Poll<HeardByte> {
        Poll::Pending
    }

    fn poll_send(&mut self, _: &mut Context<'_>, bytes: &[u8]) -> Poll<Result<usize, Taken>> {
        Poll::Ready(Ok(bytes.len()))
    }

    fn tell(&mut self, _: bool, _: bool) {}

    fn rest(&mut self) {}
}

impl DoorReader for Nothing {
    fn begin(&mut self, _: bool) -> Result<(), Taken> {
        Ok(())
    }

    fn poll_news(&mut self, _: &mut Context<'_>) -> Poll<DoorNews> {
        Poll::Pending
    }

    fn rest(&mut self) {}
}

impl Modules for Nothing {
    fn connected(&self) -> Option<Connected> {
        None
    }

    fn last_end(&self) -> Option<ModuleEnd> {
        None
    }
}
