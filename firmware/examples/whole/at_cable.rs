// SPDX-License-Identifier: GPL-3.0-only

//! What the device is on the cable while a job or an app wants that. Each is a piece of its own, because only one of them is
//! there at a time.

use crate::{
    people::Terminal,
    piece::{Piece, piece},
    platform::{
        at_cable::AtCable,
        cable::{Acts, Stage},
    },
    ports::{
        bench::cable::PlugRole, bridge::Adapter, card_reader::CardRole, disk::DiskRole, key_cable::LoginKey,
        keyboard::Keyboard,
    },
};

macro_rules! at_cable {
    ($($Piece:ident, $name:literal, $Role:ty, owns $($file:literal)*;)+) => {
        $(
            pub struct $Piece;
            piece!($Piece, $name, owns $($file)*);

            // SAFETY: what stays is what a job and its role tell each other, which are bytes, numbers and the waker of the
            // executor. The device on the wires, which leads to the role, is in the errand itself.
            unsafe impl Piece for $Piece {
                type Job<'j> = (Stage<'j>, &'j $Role);
                type Done = ();

                async fn perform((stage, role): Self::Job<'_>) {
                    role.act(stage).await
                }
            }
        )+
    };
}

// Those that own nothing have only what an app, which has roles of its own in the flash, needs too.
at_cable! {
    DiskCode, "disk-at-cable.piece", DiskRole, owns "crates/usb/src/disk.rs";
    AdapterCode, "adapter.piece", Adapter<Terminal>, owns "crates/bridge/src/adapter.rs";
    ReaderCode, "card-reader.piece", CardRole, owns;
    LoginCode, "login-key.piece", LoginKey, owns;
    PlugCode, "plug.piece", PlugRole, owns;
    KeyboardCode, "keyboard.piece", Keyboard, owns;
}

/// There is one of each, for good.
pub struct AtCables {
    pub disk: AtCable<DiskCode, DiskRole>,
    pub adapter: AtCable<AdapterCode, Adapter<Terminal>>,
    pub reader: AtCable<ReaderCode, CardRole>,
    pub login_key: AtCable<LoginCode, LoginKey>,
    pub plug: AtCable<PlugCode, PlugRole>,
    pub keyboard: AtCable<KeyboardCode, Keyboard>,
}
