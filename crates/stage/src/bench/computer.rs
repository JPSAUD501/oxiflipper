// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Ban, Bluetooth, BluetoothRole, By, Lasts, Missing, Nature, Part, Refusal, Right, Terminal, Usb, UsbRole,
    bluetooth::Beacon, hid::Report,
};

use super::{Act, Does, Hardware as _, Hears, Tools};

/// Some of the commands that the firmware has itself.
const COMMANDS: [&str; 4] = ["help", "info", "storage", "log"];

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
        self.bench.log(self.now, Act::Sends(part, channel, bytes.to_vec()));
        Ok(bytes.len())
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
        };
        self.be_device(Part::Usb, role.right(), does, act)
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
}

impl Bluetooth for Tools<'_> {
    fn be(&mut self, role: BluetoothRole<'_>) -> Result<(), Refusal> {
        let does = match role {
            BluetoothRole::Controls(_) => Does::Controls,
            BluetoothRole::Serial(_) => Does::Serial,
            BluetoothRole::Profile(_) => Does::Own,
        };
        if !role.is_possible() {
            return Err(Refusal::NotPossible);
        }
        self.be_device(Part::Bluetooth, role.right(), does, Act::IsKnownAs(role.who()))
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

    fn forget(&mut self) -> Result<(), Refusal> {
        let right = if self.bench.named.has(Right::Keyboard) { Right::Keyboard } else { Right::Accessory };
        self.check(Part::Bluetooth, right, Nature::Listens)?;
        self.stop(Part::Bluetooth);
        self.bench.log(self.now, Act::Forgets);
        Ok(())
    }

    fn beacon(&mut self, beacon: &Beacon) -> Result<(), Refusal> {
        if !beacon.pace.is_possible() {
            return Err(Refusal::NotPossible);
        }
        let before = self.bench.beacon.filter(|_| self.bench.does(Part::Beacon, Does::Works));
        let is_same = before.is_some_and(|before| (before.address, before.kind) == (beacon.address, beacon.kind));
        match self.check(Part::Beacon, Right::Accessory, Nature::Sends) {
            Err(Refusal::NotAllowed(Ban::Key)) if is_same => {}
            checked => checked?,
        }
        self.bench.beacon = Some(*beacon);
        self.begin(Part::Beacon, Does::Works, 0, Lasts::UntilStopped, Act::Beacon(*beacon));
        Ok(())
    }
}

impl Terminal for Tools<'_> {
    fn open(&mut self, name: &'static str) -> Result<(), Refusal> {
        if COMMANDS.contains(&name) {
            return Err(Refusal::InUse(By::Other));
        }
        self.listen(Part::Terminal, Right::Terminal, Hears::Commands)
    }

    fn print(&mut self, text: &str) -> Result<(), Refusal> {
        self.check(Part::Terminal, Right::Terminal, Nature::Listens)?;
        self.bench.log(self.now, Act::Prints(text.to_owned()));
        Ok(())
    }

    fn done(&mut self) -> Result<(), Refusal> {
        self.check(Part::Terminal, Right::Terminal, Nature::Listens)
    }
}
