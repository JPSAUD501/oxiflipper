// SPDX-License-Identifier: GPL-3.0-only

//! What the device is on the cable while a job or an app wants that. Each is a piece of its own, because only one of them is
//! there at a time.

use crate::{
    people::Terminal,
    piece::{Piece, piece},
    platform::{
        at_cable::{AtCable, at_cable},
        cable::Role,
        sets::{Done, Lacks, OnHeader, WithHeader},
    },
    ports::{
        app_cable::{self, AppAtCable},
        bench::cable::PlugRole,
        bridge::{Adapter, job::Wired},
        card_reader::CardRole,
        disk::DiskRole,
        key_cable::LoginKey,
        keyboard::Keyboard,
    },
};

// Those that own nothing have only what another one has too: an app is one of these with a desk of its own.
at_cable! {
    DiskCode, "disk-at-cable.piece", DiskRole, owns "crates/usb/src/disk.rs";
    AdapterCode, "adapter.piece", Adapter<Terminal>, owns "crates/bridge/src/adapter.rs";
    ReaderCode, "card-reader.piece", CardRole, owns;
    LoginCode, "login-key.piece", LoginKey, owns;
    PlugCode, "plug.piece", PlugRole, owns;
    KeyboardCode, "keyboard.piece", Keyboard, owns;
    AppControls, "app-controls.piece", AppAtCable<Terminal> as app_cable::Controls, owns;
    AppPorts, "app-ports.piece", AppAtCable<Terminal> as app_cable::Ports, owns;
    AppClass, "app-class.piece", AppAtCable<Terminal> as app_cable::Class, owns;
    AppCard, "app-card.piece", AppAtCable<Terminal> as app_cable::Card, owns;
}

/// There is one of each, for good.
pub struct AtCables {
    pub disk: AtCable<DiskCode, DiskRole>,
    pub adapter: AtCable<AdapterCode, Adapter<Terminal>>,
    pub reader: AtCable<ReaderCode, CardRole>,
    pub login_key: AtCable<LoginCode, LoginKey>,
    pub plug: AtCable<PlugCode, PlugRole>,
    pub keyboard: AtCable<KeyboardCode, Keyboard>,
    pub app_controls: AtCable<AppControls, AppAtCable<Terminal>>,
    pub app_ports: AtCable<AppPorts, AppAtCable<Terminal>>,
    pub app_class: AtCable<AppClass, AppAtCable<Terminal>>,
    pub app_card: AtCable<AppCard, AppAtCable<Terminal>>,
}

/// The side of the job of the adapter. What the cable has of it is another piece, which comes when the cable does.
pub struct BridgeDriver;
piece!(BridgeDriver, "bridge.piece", owns "firmware/src/ports/bridge/job.rs");

// SAFETY: the pins and the cable go back when it ends, and of the role the cable has the table of the firmware.
unsafe impl Piece for BridgeDriver {
    type Job<'j> = (&'static Adapter<Terminal>, &'static dyn Role, WithHeader<'j>);
    type Done = Done;

    async fn perform((adapter, role, does): Self::Job<'_>) -> Done {
        let mut bridge = Wired::new(&adapter.between, role);
        Ok(does(OnHeader::Bridge(&mut bridge).into()).ok_or(Lacks::Room)?.await)
    }
}
