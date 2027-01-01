// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    task::{Context, Poll},
};

use oxiflipper_calls::{Computer, Writer, answer_computer};
use oxiflipper_kit::{
    Bluetooth, ContactKeys, Hardware, I2c, Infrared, Leader, Leaves, News, Nfc, NoHardware, OneWire, Part, Pins, Power,
    Refusal, Rfid, Serial, Session, Spi, SubGhz, Terminal, Usb,
};
use oxiflipper_sandbox::Drivers;
use oxiflipper_usb::User;

use crate::{AppCable, Cable, NEWS, told::Use};

/// All that the app that is open has with a computer. Whoever runs the app keeps it, gives the app the [`port`](Self::port)
/// and takes the news from here.
pub struct AppComputer<C: Cable, T, S, L>(RefCell<Uses<C, T, S, L>>);

struct Uses<C: Cable, T, S, L> {
    cable: AppCable<C>,
    terminal: T,
    session: S,
    leader: L,
    /// The rest is for the drivers that have it.
    others: NoHardware,
}

/// The side of the app. When this goes, all that it did here is over.
pub struct Port<'c, C: Cable, T: Use, S: Use, L: Use>(&'c AppComputer<C, T, S, L>);

impl<C: Cable, T: Terminal + Use, S: Session + Use, L: Leader + Use> AppComputer<C, T, S, L> {
    pub const fn new(cable: AppCable<C>, terminal: T, session: S, leader: L) -> Self {
        Self(RefCell::new(Uses { cable, terminal, session, leader, others: NoHardware }))
    }

    /// For one app at a time.
    pub const fn port(&self) -> Port<'_, C, T, S, L> {
        Port(self)
    }

    /// See [`AppCable::in_the_way`].
    pub fn in_the_way(&self) -> Option<User> {
        self.0.borrow().cable.in_the_way()
    }

    /// See [`AppCable::take_over`].
    pub fn take_over(&self) {
        self.0.borrow_mut().cable.take_over();
    }

    /// See [`AppCable::is_sending`].
    pub fn is_sending(&self) -> bool {
        self.0.borrow().cable.is_sending()
    }

    /// The person does something that ends what they have to watch. The news say that it ended.
    pub fn leave(&self, how: Leaves) {
        self.0.borrow_mut().each(|part| part.leave(how));
    }

    /// What the app hears next, for [`Guest::news`](oxiflipper_sandbox::Guest::news). Its bytes or its text are in `into`.
    pub fn poll_news<'b>(&self, cx: &mut Context<'_>, into: &'b mut [u8; NEWS]) -> Poll<News<'b>> {
        let mut told = Poll::Pending;
        self.0.borrow_mut().each(|part| {
            if told.is_pending() {
                told = part.poll_told(cx, into);
            }
        });
        told.map(|told| told.news(into))
    }
}

impl<C: Cable, T: Use, S: Use, L: Use> Uses<C, T, S, L> {
    fn each(&mut self, mut does: impl FnMut(&mut dyn Use)) {
        does(&mut self.cable);
        does(&mut self.terminal);
        does(&mut self.session);
        does(&mut self.leader);
    }
}

impl<C: Cable, T: Terminal + Use, S: Session + Use, L: Leader + Use> Drivers for Port<'_, C, T, S, L> {
    async fn stop(&mut self, part: Part) {
        self.0.0.borrow_mut().stop(part);
    }

    async fn computer(&mut self, ask: Computer<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        answer_computer(&mut *self.0.0.borrow_mut(), ask, to)
    }
}

impl<C: Cable, T: Use, S: Use, L: Use> Drop for Port<'_, C, T, S, L> {
    fn drop(&mut self) {
        self.0.0.borrow_mut().each(|part| part.stop());
    }
}

impl<C: Cable, T: Terminal + Use, S: Session + Use, L: Leader + Use> Hardware for Uses<C, T, S, L> {
    fn stop(&mut self, part: Part) {
        match part {
            Part::Usb => self.cable.stop(),
            Part::Terminal => self.terminal.stop(),
            Part::Session => self.session.stop(),
            _ => {}
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.others.keep_sending(part)
    }

    fn usb(&mut self) -> &mut dyn Usb {
        &mut self.cable
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        &mut self.terminal
    }

    fn session(&mut self) -> &mut dyn Session {
        &mut self.session
    }

    fn leader(&mut self) -> &mut dyn Leader {
        &mut self.leader
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        &mut self.others
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        &mut self.others
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        &mut self.others
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        &mut self.others
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        &mut self.others
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        &mut self.others
    }

    fn pins(&mut self) -> &mut dyn Pins {
        &mut self.others
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        &mut self.others
    }

    fn spi(&mut self) -> &mut dyn Spi {
        &mut self.others
    }

    fn serial(&mut self) -> &mut dyn Serial {
        &mut self.others
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        &mut self.others
    }

    fn power(&mut self) -> &mut dyn Power {
        &mut self.others
    }
}
