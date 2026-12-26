// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Bluetooth, BluetoothRole, By, CARD_ANSWER, Missing, Nature, Part, Refusal, Right, Session, Terminal, Usb,
    UsbRole, ccid::Status, hid::Report,
};

use super::{Act, Answering, Bench, Does, Hears, Slot, Tools};

/// Some of the commands that the firmware has itself.
const COMMANDS: [&str; 4] = ["help", "info", "storage", "log"];

impl Bench {
    /// The app has a command of its own, so its lines come without a word from it.
    pub(crate) fn answers_commands(&mut self) {
        self.uses.entry(Part::Terminal).or_default().listens = Some(Hears::Commands);
    }

    /// How much of this one call takes.
    fn fits(&self, length: usize) -> usize {
        self.room.map_or(length, |room| room.min(length))
    }
}

impl Tools<'_> {
    fn press_on(&mut self, part: Part, report: Report) -> Result<(), Refusal> {
        self.check_other_end(part, Does::Controls)?;
        self.bench.log(self.now, Act::Presses(part, report));
        Ok(())
    }

    fn check_other_end(&self, part: Part, does: Does) -> Result<(), Refusal> {
        if !self.bench.does(part, does) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        if self.bench.connected.contains(&part) { Ok(()) } else { Err(Refusal::Missing(Missing::Computer)) }
    }

    fn send_to(&mut self, part: Part, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        let count = self.bench.fits(bytes.len());
        self.bench.log(self.now, Act::Sends(part, channel, bytes[..count].to_vec()));
        Ok(count)
    }

    /// Another thing at the end of the same cable has to be found again.
    fn be_device(&mut self, part: Part, right: Right, does: Does, act: Act) -> Result<(), Refusal> {
        let nature = if does == Does::Controls { Nature::Sends } else { Nature::Serves };
        self.serve(part, right, nature, does, act)?;
        self.bench.connected.remove(&part);
        Ok(())
    }
}

impl Usb for Tools<'_> {
    fn be(&mut self, role: UsbRole<'_>) -> Result<(), Refusal> {
        let (does, act) = match role {
            UsbRole::Controls(_) => (Does::Controls, Act::IsDevice(Part::Usb)),
            UsbRole::Serial | UsbRole::TwoSerials => (Does::Serial, Act::IsDevice(Part::Usb)),
            UsbRole::Disk { file, .. } => (Does::Works, Act::File(Part::Usb, file.to_owned())),
            UsbRole::Class(_) => (Does::Own, Act::IsDevice(Part::Usb)),
            UsbRole::SmartCard(_) => (Does::SmartCard, Act::IsDevice(Part::Usb)),
        };
        self.be_device(Part::Usb, role.right(), does, act)?;
        self.bench.card = if does == Does::SmartCard { Slot::HasCard } else { Slot::Empty };
        Ok(())
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.press_on(Part::Usb, report)
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        let does = if self.bench.does(Part::Usb, Does::Own) { Does::Own } else { Does::Serial };
        self.check_other_end(Part::Usb, does)?;
        self.send_to(Part::Usb, channel, bytes)
    }

    fn answer(&mut self, answer: Option<&[u8]>) -> Result<(), Refusal> {
        if !self.bench.does(Part::Usb, Does::Own) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.log(self.now, Act::AnswersRequest(answer.map(<[u8]>::to_vec)));
        Ok(())
    }

    fn put_card(&mut self, is_in: bool) -> Result<(), Refusal> {
        if !self.bench.does(Part::Usb, Does::SmartCard) {
            return Err(Refusal::NotAllowed(Ban::Key));
        }
        self.bench.card = if is_in { Slot::HasCard } else { Slot::Empty };
        self.bench.log(self.now, Act::PutsCard(is_in));
        Ok(())
    }

    fn answer_card(&mut self, answer: &[u8], status: Status) -> Result<(), Refusal> {
        if self.bench.card != Slot::Waits || answer.len() > CARD_ANSWER {
            return Err(Refusal::NotPossible);
        }
        self.bench.card = Slot::HasCard;
        self.bench.log(self.now, Act::CardSays(answer.to_vec(), status));
        Ok(())
    }
}

impl Bluetooth for Tools<'_> {
    fn be(&mut self, role: BluetoothRole<'_>) -> Result<(), Refusal> {
        let does = match role {
            BluetoothRole::Controls(_) => Does::Controls,
            BluetoothRole::Serial(_) => Does::Serial,
            BluetoothRole::Profile(_) => Does::Own,
        };
        self.be_device(Part::Bluetooth, role.right(), does, Act::IsDevice(Part::Bluetooth))
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.press_on(Part::Bluetooth, report)
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        if !self.bench.does(Part::Bluetooth, Does::Own) {
            self.check_other_end(Part::Bluetooth, Does::Serial)?;
        }
        self.send_to(Part::Bluetooth, channel, bytes)
    }
}

impl Terminal for Tools<'_> {
    fn open(&mut self, name: &str) -> Result<(), Refusal> {
        if COMMANDS.contains(&name) {
            return Err(Refusal::InUse(By::Other));
        }
        self.listen(Part::Terminal, Right::Terminal, Hears::Commands)
    }

    fn print(&mut self, text: &str) -> Result<usize, Refusal> {
        self.check(Part::Terminal, Right::Terminal, Nature::Listens)?;
        let count = text.floor_char_boundary(self.bench.fits(text.len()));
        self.bench.log(self.now, Act::Prints(text[..count].to_owned()));
        Ok(count)
    }

    fn take_keys(&mut self) -> Result<(), Refusal> {
        self.check(Part::Terminal, Right::Terminal, Nature::Listens)?;
        *self.bench.answering.as_mut().ok_or(Refusal::NotPossible)? = Answering::App;
        self.bench.log(self.now, Act::TakesKeys);
        Ok(())
    }

    fn done(&mut self) -> Result<(), Refusal> {
        self.check(Part::Terminal, Right::Terminal, Nature::Listens)?;
        if self.bench.answering.take().is_some() {
            self.bench.log(self.now, Act::IsDone);
        }
        Ok(())
    }
}

impl Session for Tools<'_> {
    fn open(&mut self) -> Result<(), Refusal> {
        self.serve(Part::Session, Right::Remote, Nature::Serves, Does::Carries, Act::Carries)
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<usize, Refusal> {
        self.check_session()?;
        let count = self.bench.fits(bytes.len());
        self.bench.log(self.now, Act::Feeds(bytes[..count].to_vec()));
        Ok(count)
    }

    fn take(&mut self, into: &mut [u8]) -> Result<usize, Refusal> {
        self.check_session()?;
        let count = into.len().min(self.bench.for_program.len());
        into.iter_mut().zip(self.bench.for_program.drain(..count)).for_each(|(place, byte)| *place = byte);
        Ok(count)
    }
}

impl Tools<'_> {
    fn check_session(&self) -> Result<(), Refusal> {
        if self.bench.does(Part::Session, Does::Carries) { Ok(()) } else { Err(Refusal::NotAllowed(Ban::Key)) }
    }
}
