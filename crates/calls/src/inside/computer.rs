// SPDX-License-Identifier: GPL-3.0-only

//! The cable, the terminal, the remote control and the program that leads the app, on the side of the app.

use oxiflipper_kit::{Leader, Mistake, Refusal, Session, Terminal, Usb, UsbRole, ccid::Status, hid::Report};

use super::hardware::Far;
use crate::{
    Request,
    computer::{Computer, UsbRoleBytes},
    hardware::{ROW, Rest},
    wire::Bad,
};

const GROUP: Request<'static> = Request::Computer(Rest::FOLLOWS);

impl Far<'_, '_> {
    fn tell(&mut self, ask: Computer<'_>) -> Result<(), Refusal> {
        self.ask(GROUP, ask, |_| Ok(()))
    }
}

impl Usb for Far<'_, '_> {
    fn be(&mut self, role: UsbRole<'_>) -> Result<(), Refusal> {
        self.tell(Computer::Be(UsbRoleBytes::Given(&role)))
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.tell(Computer::Press(report))
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        self.give(GROUP, bytes, |bytes| Computer::Send { channel, bytes })
    }

    fn answer(&mut self, answer: Option<&[u8]>) -> Result<(), Refusal> {
        self.tell(Computer::Answer(answer))
    }

    fn put_card(&mut self, is_in: bool) -> Result<(), Refusal> {
        self.tell(Computer::PutCard(is_in))
    }

    fn answer_card(&mut self, answer: &[u8], status: Status) -> Result<(), Refusal> {
        self.tell(Computer::AnswerCard { answer, status })
    }
}

impl Terminal for Far<'_, '_> {
    fn open(&mut self, name: &str) -> Result<(), Refusal> {
        self.tell(Computer::OpenTerminal(name))
    }

    fn print(&mut self, text: &str) -> Result<usize, Refusal> {
        let mut done = 0;
        loop {
            let left = &text[done..];
            let piece = &left[..left.floor_char_boundary(ROW)];
            match self.ask(GROUP, Computer::Print(piece), |answer| answer.take::<u16>()) {
                // The next one begins with a whole letter, whatever the firmware says.
                Ok(count) => {
                    let count = piece.floor_char_boundary(count.into());
                    done += count;
                    if count < piece.len() || done == text.len() {
                        return Ok(done);
                    }
                }
                Err(refusal) if done == 0 => return Err(refusal),
                Err(_) => return Ok(done),
            }
        }
    }

    fn take_keys(&mut self) -> Result<(), Refusal> {
        self.tell(Computer::TakeKeys)
    }

    fn done(&mut self) -> Result<(), Refusal> {
        self.tell(Computer::Done)
    }
}

impl Session for Far<'_, '_> {
    fn open(&mut self) -> Result<(), Refusal> {
        self.tell(Computer::OpenSession)
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<usize, Refusal> {
        self.give(GROUP, bytes, Computer::Feed)
    }

    fn take(&mut self, into: &mut [u8]) -> Result<usize, Refusal> {
        let mut done = 0;
        for room in into.chunks_mut(ROW) {
            let most = room.len();
            let taken = self.ask(GROUP, Computer::Take { most: most as u16 }, |answer| {
                let bytes: &[u8] = answer.take()?;
                room.get_mut(..bytes.len()).ok_or(Bad)?.copy_from_slice(bytes);
                Ok(bytes.len())
            });
            match taken {
                Ok(count) => {
                    done += count;
                    if count < most {
                        break;
                    }
                }
                Err(refusal) if done == 0 => return Err(refusal),
                Err(_) => break,
            }
        }
        Ok(done)
    }
}

impl Leader for Far<'_, '_> {
    fn answer(&mut self, answer: Result<(), Mistake<'_>>) -> Result<(), Refusal> {
        self.tell(Computer::AnswerLeader(answer.err()))
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.tell(Computer::SendLeader(bytes))
    }
}
