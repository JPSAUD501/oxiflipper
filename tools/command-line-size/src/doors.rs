// SPDX-License-Identifier: GPL-3.0-only

//! The doors of the areas, with a chip behind them that answers with whatever is there. Each has the calls of its trait as
//! they are written there.

use core::{hint::black_box, mem::MaybeUninit};

use crate::Chip;

pub fn anything<T>() -> T {
    // SAFETY: this program is only measured, so nobody reads it.
    unsafe { black_box(MaybeUninit::uninit()).assume_init() }
}

macro_rules! calls {
    () => {};
    (async fn $name:ident(&$($self:ident)+ $(, $given:ident: $type:ty)*) $(-> $answer:ty)?; $($rest:tt)*) => {
        async fn $name(&$($self)+ $(, $given: $type)*) $(-> $answer)? {
            core::hint::black_box(($($given,)*));
            $crate::doors::anything()
        }
        calls! { $($rest)* }
    };
    (fn $name:ident(&$($self:ident)+ $(, $given:ident: $type:ty)*) $(-> $answer:ty)?; $($rest:tt)*) => {
        fn $name(&$($self)+ $(, $given: $type)*) $(-> $answer)? {
            core::hint::black_box(($($given,)*));
            $crate::doors::anything()
        }
        calls! { $($rest)* }
    };
}

mod apps {
    use oxiflipper_device::apps::{Apps, NotOpened, Shelf};

    use super::Chip;

    impl Apps for Chip {
        calls! {
            fn listed(&self, number: usize) -> Option<(Shelf, &str)>;
            fn running(&self) -> Option<&str>;
            fn open(&mut self, name: &str, arguments: &str) -> Result<(), NotOpened>;
            fn close(&mut self) -> bool;
            fn signal(&mut self, signal: u32, argument: u32) -> bool;
        }
    }
}

mod bluetooth {
    use oxiflipper_device::bluetooth::{Bluetooth, NotTested, Test, Version};

    use super::Chip;

    impl Bluetooth for Chip {
        calls! {
            fn can_test(&self) -> bool;
            async fn version(&mut self) -> Option<Version>;
            fn has_company(&self) -> bool;
            async fn begin(&mut self, test: Test) -> Result<(), NotTested>;
            fn goes_on(&self) -> bool;
            fn strength(&mut self) -> Option<i32>;
            async fn end(&mut self) -> u32;
        }
    }
}

mod buzzer {
    use oxiflipper_device::{Still, buzzer::Buzzer};

    use super::Chip;

    impl Buzzer for Chip {
        calls! {
            fn still(&self) -> Option<Still>;
            fn sound(&mut self, frequency: Option<u32>);
        }
    }
}

mod contacts {
    use oxiflipper_device::contacts::{Contacts, Key, NotWritten};

    use super::Chip;

    impl Contacts for Chip {
        calls! {
            async fn search(&mut self, is_on: bool);
            async fn found(&mut self) -> Option<[u8; 8]>;
            fn start_reading(&mut self);
            fn read(&mut self) -> Option<Key>;
            fn start_writing(&mut self, key: Key);
            fn written(&mut self) -> Option<Result<(), NotWritten>>;
            fn emulate(&mut self, key: Key);
            fn stop(&mut self);
        }
    }
}

mod infrared {
    use oxiflipper_device::infrared::{Decoded, Infrared, Message, NoRemote, NotDecoded, Protocol, Signal};

    use super::Chip;

    impl Infrared for Chip {
        calls! {
            fn is_busy(&self) -> bool;
            fn protocol(&self, number: usize) -> Option<Protocol>;
            fn listen(&mut self, decodes: bool);
            fn heard(&mut self) -> Option<Signal>;
            async fn pulse(&mut self) -> Option<u32>;
            fn clear(&mut self);
            fn add(&mut self, pulse: u32) -> bool;
            fn send_raw(&mut self, frequency: u32, duty: u8);
            fn send(&mut self, message: Message);
            fn is_sending(&self) -> bool;
            fn stop(&mut self);
            async fn remote(&mut self, number: usize, into: &mut [u8]) -> Option<usize>;
            async fn signal(&mut self, remote: &str, number: usize, into: &mut [u8]) -> Result<Option<usize>, NoRemote>;
            async fn count(&mut self, remote: &str, signal: &str) -> Result<u32, NoRemote>;
            async fn send_one(&mut self, remote: &str, signal: &str, number: u32);
            async fn decode(&mut self, from: &str, to: Option<&str>) -> Result<(), NotDecoded>;
            async fn decoded(&mut self, into: &mut [u8]) -> Decoded;
        }
    }
}

mod nfc {
    use oxiflipper_device::{
        Moment,
        nfc::{Answer, CardTrouble, Kind, Nfc, NotLoaded, Place, Ultralight, Work},
    };

    use super::Chip;

    impl Nfc for Chip {
        calls! {
            fn is_busy(&self) -> bool;
            async fn start(&mut self, work: Work<'_>);
            fn ended(&mut self) -> Option<Result<(), CardTrouble>>;
            fn why_late(&self) -> CardTrouble;
            async fn stop(&mut self);
            fn found(&self, number: usize) -> Option<Kind>;
            fn answer(&self) -> Answer<'_>;
            fn page(&self) -> [u8; 4];
            fn ultralight(&self) -> Option<Ultralight<'_>>;
            async fn maker(&mut self, number: u8, into: &mut [u8]) -> Option<usize>;
            fn time(&self) -> Moment;
            async fn place(&mut self, path: &str) -> Place;
            async fn save(&mut self, path: &str) -> bool;
            async fn load(&mut self, path: &str) -> Result<Kind, NotLoaded>;
        }
    }
}

mod pins {
    use oxiflipper_device::pins::{Bus, NotSet, Pin, PinMode, Pins, Pull};

    use super::Chip;

    impl Pins for Chip {
        calls! {
            fn is_debug(&self) -> bool;
            fn pin(&self, number: usize) -> Option<Pin>;
            fn mode(&self, number: usize) -> PinMode;
            async fn set_mode(&mut self, number: usize, mode: PinMode) -> Result<(), NotSet>;
            async fn set_pull(&mut self, number: usize, pull: Pull) -> Result<(), NotSet>;
            async fn is_high(&mut self, number: usize) -> Result<bool, NotSet>;
            async fn set_high(&mut self, number: usize, is_high: bool) -> Result<(), NotSet>;
            async fn has_power(&mut self) -> bool;
            async fn set_power(&mut self, is_on: bool) -> Result<(), NotSet>;
            fn let_go(&mut self);
        }
    }

    impl Bus for Chip {
        calls! {
            async fn find_chips(&mut self) -> Option<u128>;
        }
    }
}

mod rfid {
    use oxiflipper_device::rfid::{NotRaw, Pulse, RawHead, Rfid, Tag, TagKind, Trouble, Wave, Written};

    use super::Chip;

    impl Rfid for Chip {
        calls! {
            fn kind(&self, number: usize) -> Option<TagKind>;
            fn describe(&self, tag: &Tag, into: &mut [u8]) -> usize;
            fn read(&mut self, wave: Wave);
            fn found(&mut self) -> Option<Tag>;
            fn write(&mut self, tag: &Tag);
            fn written(&mut self) -> Option<Written>;
            fn emulate(&mut self, tag: &Tag);
            async fn read_raw(&mut self, wave: Wave, path: &str);
            async fn emulate_raw(&mut self, path: &str) -> bool;
            fn trouble(&mut self) -> Option<Trouble>;
            async fn analyze(&mut self, path: &str) -> Result<RawHead, NotRaw>;
            async fn pulse(&mut self) -> Pulse;
            async fn stop(&mut self);
        }
    }
}

mod scripts {
    use oxiflipper_device::scripts::{Said, Scripts};

    use super::Chip;

    impl Scripts for Chip {
        calls! {
            async fn run(&mut self, path: &str) -> bool;
            fn said(&mut self, into: &mut [u8]) -> Option<Said>;
            fn stop(&mut self);
        }
    }
}

mod secrets {
    use oxiflipper_device::secrets::{NewKey, NotStored, Secrets};

    use super::Chip;

    impl Secrets for Chip {
        calls! {
            async fn has_key(&mut self, slot: u8) -> bool;
            async fn encrypt(&mut self, slot: u8, iv: &[u8; 16], blocks: &mut [u8]) -> bool;
            async fn decrypt(&mut self, slot: u8, iv: &[u8; 16], blocks: &mut [u8]) -> bool;
            fn ask_to_store(&mut self, key: &NewKey);
            async fn stored(&mut self) -> Option<Result<u8, NotStored>>;
            fn forget_question(&mut self);
        }
    }
}

mod subghz {
    use oxiflipper_device::subghz::{
        ChatTrouble, Decoded, FileTrouble, Keys, Listening, Loaded, NoChat, NotEncrypted, Plain, Pulse, Radio,
        SimpleKey, SubGhz,
    };

    use super::Chip;

    impl SubGhz for Chip {
        calls! {
            fn is_debug(&self) -> bool;
            fn name(&self) -> &str;
            async fn take(&mut self, radio: Radio) -> Radio;
            fn reaches(&self, radio: Radio, frequency: u32) -> bool;
            async fn stop(&mut self);
            async fn load_keys(&mut self) -> Keys;
            async fn listen(&mut self, radio: Radio, frequency: u32, for_what: Listening) -> u32;
            fn decoded(&mut self, into: &mut [u8]) -> Option<Decoded>;
            fn pulse(&mut self) -> Option<Pulse>;
            fn strength(&self) -> i32;
            async fn decode_file(&mut self, path: &str) -> Result<(), FileTrouble>;
            async fn decode_more(&mut self) -> bool;
            async fn send_key(&mut self, radio: Radio, frequency: u32, key: SimpleKey) -> bool;
            async fn send_loaded(&mut self) -> bool;
            async fn send_carrier(&mut self, frequency: u32) -> Option<u32>;
            fn is_sending(&self) -> bool;
            async fn load(&mut self, radio: Radio, path: &str, repeat: u32, into: &mut [u8]) -> Result<Loaded, FileTrouble>;
            async fn start_chat(&mut self, radio: Radio, frequency: u32) -> Result<(), NoChat>;
            fn say(&mut self, text: &[u8]) -> bool;
            fn hear(&mut self, into: &mut [u8]) -> usize;
            fn chat_trouble(&mut self) -> Option<ChatTrouble>;
            async fn encrypt(&mut self, what: Plain, from: &str, to: &str, iv: &[u8; 16]) -> Result<(), NotEncrypted>;
        }
    }
}

mod updates {
    use oxiflipper_device::updates::{Updates, Work};

    use super::Chip;

    impl Updates for Chip {
        calls! {
            fn start(&mut self, work: Work, path: &str);
            fn ended(&mut self) -> Option<Result<(), &'static str>>;
            fn stop(&mut self);
            fn restart(&mut self);
        }
    }
}
