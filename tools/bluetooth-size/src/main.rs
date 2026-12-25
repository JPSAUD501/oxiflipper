// SPDX-License-Identifier: GPL-3.0-only

//! Calls everything that FindMy and the Bluetooth profiles have for the firmware, so that the linker keeps all of it. It
//! is only measured, and never runs. The driver of the second core is not in the number, and neither is P-224. When the
//! firmware has both, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/bluetooth-size/Cargo.toml --target-dir target/bluetooth-size \
//!     --target thumbv7em-none-eabihf
//! size -A target/bluetooth-size/thumbv7em-none-eabihf/release/bluetooth-size    # .text and .rodata
//! ```
//!
//! With `--no-default-features` it only reads and writes a file, which the firmware does anyway. That is to be taken from
//! the number. `--features findmy` or `--features profiles` adds one of them.

#![no_std]
#![no_main]

use core::hint::black_box;
use core::panic::PanicInfo;

use oxiflipper_files::{Data, Error, Header, Kind, Line, Writer, header, parts};

/// What is there without them: a file of each kind of value.
fn files(text: &str) {
    const KINDS: &[Kind<()>] = &[Kind { name: "A file", versions: 1..=1, kind: () }];
    let mut file = Header::new(KINDS);
    _ = black_box(parts(black_box(text.as_bytes()), |part| {
        file.read(&part)?;
        if let Some(field) = part.field {
            _ = black_box(field.value.numbers::<u32>().one());
            _ = black_box(field.value.switches().one());
            _ = black_box(field.value.bytes().all::<6>());
            black_box(field.value.beginning());
        }
        Ok::<(), Error>(())
    }));
    let [kind, version] = header(black_box("A file"), 1);
    let bytes = Line::Field("bytes", Data::Bytes(black_box(text.as_bytes())));
    let mut writer = Writer::new([kind, version, bytes, Line::Field("switch", Data::Switch(black_box(true)))]);
    while writer.fill(black_box(&mut [0; 64])) > 0 {}
}

#[cfg(feature = "findmy")]
mod findmy {
    use core::fmt;
    use core::hint::black_box;

    use oxiflipper_bluetooth::Address;
    use oxiflipper_files::Writer;
    use oxiflipper_findmy::{Battery, Contents, Network, Pair, PrivateKey, PublicKey, Signal, State, Tag};

    /// What has to be there all the time while a tag is on.
    #[unsafe(no_mangle)]
    static FINDMY_BYTES: usize = size_of::<State>();

    struct Out;

    impl fmt::Write for Out {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            black_box(text);
            Ok(())
        }
    }

    pub fn work(text: &str) {
        black_box(&FINDMY_BYTES);
        if let Ok(state) = black_box(State::read(black_box(text.as_bytes()))) {
            state.lines(|lines| {
                let mut writer = Writer::new(lines);
                while writer.fill(black_box(&mut [0; 64])) > 0 {}
            });
            black_box(state.beacon(Battery::of_percent(black_box(50))));
        }
        if let Ok(signal) = Signal::in_file(black_box(text), black_box(text.as_bytes())) {
            let network = signal.network().unwrap_or(black_box(Network::Tile));
            _ = black_box(signal.tag(network));
        }
        if let Some(signal) = Signal::new(black_box(Address([1; 6])), black_box(text.as_bytes())) {
            _ = black_box(signal.tag(black_box(Network::Samsung)));
        }
        _ = black_box(PublicKey::in_file(black_box(text.as_bytes())).map(|key| Tag::of_key(&key)));
        let private = PrivateKey::new(black_box([1; 28]));
        if let Some(pair) = private.and_then(|private| Pair::new(private, black_box(PublicKey([1; 28])))) {
            black_box(pair.file_name(black_box(text)));
            _ = black_box(pair.write(black_box(Contents::Whole), &mut Out));
        }
    }
}

#[cfg(feature = "profiles")]
mod profiles {
    use core::hint::black_box;

    use oxiflipper_bluetooth::{Address, Name, Pairings, Profile, battery, information, read_switch, serial, switch};
    use oxiflipper_files::Writer;
    use oxiflipper_hid::{BluetoothIdentity, RemoteSettings, bluetooth};

    /// What has to be there all the time while a phone is connected, and the room for the file of the pairings while it
    /// is read.
    #[unsafe(no_mangle)]
    static PROFILE_BYTES: [usize; 2] = [size_of::<Profile>() + size_of::<serial::Room>(), Pairings::LONGEST];

    pub fn work(text: &str) {
        black_box(&PROFILE_BYTES);
        let flipper = Address::of_chip(black_box(1));
        black_box(serial::profile(flipper, black_box(text), black_box(None)));
        black_box(BluetoothIdentity::of_remote(flipper, black_box(text), black_box(Name::EMPTY)).profile());
        // A `black_box` of a table keeps the table, and the sizes are worked out by the compiler.
        const PLACES: [u8; 4] = [
            information::SERVICE.places(),
            battery::SERVICE.places(),
            serial::SERVICE.places(),
            bluetooth::SERVICE.places(),
        ];
        black_box((information::SERVICE.parts, battery::SERVICE.parts, serial::SERVICE.parts));
        black_box((bluetooth::SERVICE.parts, &bluetooth::REPORT_MAP, PLACES));
        black_box((information::MANUFACTURER, information::SERIAL_NUMBER, information::FIRMWARE_REVISION));
        black_box(information::software_revision(black_box(text), black_box(text), black_box(text), black_box(text)));
        black_box(battery::state(black_box(true), black_box(false)));

        let mut room = serial::Room::new(black_box(1024));
        _ = black_box(room.receive(black_box(3)));
        black_box((room.emptied(), room.value(), serial::session(black_box(true)), serial::longest(black_box(23))));
        black_box(serial::wants_restart(black_box(text.as_bytes())));

        if let Ok(pairings) = black_box(Pairings::read(black_box(text.as_bytes()))) {
            black_box(pairings.start());
        }
        black_box((read_switch(black_box(text.as_bytes())), switch(black_box(true))));
        if let Ok(settings) = black_box(RemoteSettings::read(black_box(text.as_bytes()))) {
            let mut writer = Writer::new(settings.lines());
            while writer.fill(black_box(&mut [0; 64])) > 0 {}
        }
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let text = black_box("a file");
    files(text);
    #[cfg(feature = "findmy")]
    findmy::work(text);
    #[cfg(feature = "profiles")]
    profiles::work(text);
    loop {}
}
