// SPDX-License-Identifier: GPL-3.0-only

use core::pin::pin;

use embassy_futures::select::select;
use embassy_time::Timer;
use oxiflipper_usb::{Keyboard, KeyboardState, LAST_WORDS, Own, OwnState, Serial, SerialState};

use super::{Kind, Parts, Shared, Work};
use crate::{
    platform::cable::{CommandLine, Guest, Stage},
    ports::card_reader,
    usb,
};

/// What an app is at the cable, from when the device begins to be it.
pub struct Part<'s> {
    pub(super) parts: &'s Parts,
    pub(super) work: Shared<Work>,
    pub(super) stage: Stage<'s>,
}

impl Part<'_> {
    pub async fn play(&self, command_line: &impl CommandLine) {
        let Self { parts, work, stage } = self;
        let desk = &work.desk;
        match &work.kind {
            Kind::Controls(identity) => {
                let room = stage.room(KeyboardState::new(identity));
                let job = async {
                    let mut keys = Keyboard::new(&room);
                    select(stage.users.recalled(), desk.serve_keyboard(&mut keys)).await;
                    select(keys.let_go(), Timer::after(LAST_WORDS)).await;
                };
                stage.play(&room, pin!(job)).await;
            }
            Kind::Ports { is_two } => {
                let room = stage.room(SerialState::new(parts.name, true));
                let job = async {
                    let (mut ports, users) = (Serial::both(&room), stage.users);
                    let (first, apps) = ports.split_at_mut(if *is_two { 0 } else { 1 });
                    let session = async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                        command_line.session(port, guest).await;
                    };
                    select(desk.serve_ports(apps), usb::beside(users, first.first_mut(), session)).await;
                    usb::settle(&mut ports).await;
                };
                stage.play(&room, pin!(job)).await;
            }
            Kind::Own(shape) => {
                let room = stage.room(OwnState::new(shape, desk));
                let job = async {
                    select(stage.users.recalled(), Own::new(&room).serve()).await;
                };
                stage.play(&room, pin!(job)).await;
            }
            Kind::Card(identity) => card_reader::read(stage, identity, parts.card.cards()).await,
        }
    }
}
