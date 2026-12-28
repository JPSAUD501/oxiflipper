// SPDX-License-Identifier: GPL-3.0-only

//! The display of a device while a program of this computer has it.

use std::{
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::Duration,
};

use crate::{
    Device, Error, Problem,
    device::Session,
    oxi::{
        self,
        event::What,
        problem::{Code, Retry},
    },
    pb::main::Content,
    pb_gui::{
        InputKey, InputType, ScreenFrame, SendInputEventRequest, StartVirtualDisplayRequest, StopVirtualDisplayRequest,
    },
};

/// 128 by 64 dots, row by row, with the first dot in the lowest bit.
pub const PICTURE: usize = 1024;

/// The display, until this is dropped, the person takes it back or the connection ends. It does not come back by itself
/// then, as the person may have the device for something else.
pub struct Display {
    session: Arc<Session>,
    keys: Receiver<SendInputEventRequest>,
    /// Back is told as an event, because a program that was stopped may still read. None on another firmware.
    events: Option<Receiver<oxi::Event>>,
}

impl Device {
    /// Takes the display, with a first picture. The person reads on it who has it before they see that one.
    pub fn lend(&self, first: &[u8; PICTURE]) -> Result<Display, Error> {
        let session = self.session()?;
        let keys = session.connection.keys();
        let asked = StartVirtualDisplayRequest { first_frame: Some(frame(first)), send_input: true };
        session.ask_old([Content::GuiStartVirtualDisplayRequest(asked)], |_| {})?;
        let events = session.hello.map(|_| session.follow(0)).transpose()?;
        Ok(Display { session, keys, events })
    }
}

impl Display {
    pub fn draw(&self, picture: &[u8; PICTURE]) -> Result<(), Error> {
        self.session.connection.tell(Content::GuiScreenFrame(frame(picture)))
    }

    /// The next key, or none within that time. It is an error once the display is not this program's any more. Oxiflipper
    /// never gives Back, which takes the display from the program. Another firmware gives it like any other key, and
    /// nothing else ends the display there.
    pub fn key(&self, within: Duration) -> Result<Option<(InputKey, InputType)>, Error> {
        match self.keys.recv_timeout(within) {
            Ok(said) => match (InputKey::try_from(said.key), InputType::try_from(said.r#type)) {
                (Ok(key), Ok(r#type)) => Ok(Some((key, r#type))),
                _ => Err(Error::NotUnderstood("it has a key that is new")),
            },
            Err(RecvTimeoutError::Timeout) => {
                let mut events = self.events.iter().flat_map(Receiver::try_iter);
                if events.any(|event| matches!(event.what, Some(What::Stopped(_)))) {
                    return Err(Problem::new(Code::StoppedByPerson, Retry::AfterChange).into());
                }
                self.session.may_read().map(|()| None)
            }
            Err(RecvTimeoutError::Disconnected) => Err(Error::LinkLost { may_be_done: false }),
        }
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        // When it was taken already, the device says so to nobody.
        let _ = self.session.connection.tell(Content::GuiStopVirtualDisplayRequest(StopVirtualDisplayRequest {}));
    }
}

fn frame(picture: &[u8; PICTURE]) -> ScreenFrame {
    ScreenFrame { data: picture.to_vec(), ..ScreenFrame::default() }
}
