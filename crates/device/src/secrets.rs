// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_console::{Arguments, Around, Command, Commands, Effect, Heard, Hears, List, Next, Page, Wrong};

const CTRL_C: u8 = 0x03;
/// How often it looks if the person answered.
const LOOK_EVERY: u64 = 100;
/// Of the cipher, in bytes.
const BLOCK: usize = 16;
/// The most that is encrypted at once, with the zero after a text.
const ROOM: usize = 512;
/// The factory filled these, and they cannot be made again.
const FACTORY_SLOTS: u32 = 10;

/// The keys that the second core of the chip keeps, and never shows.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Secrets {
    async fn has_key(&mut self, slot: u8) -> bool;
    /// AES with 256 bits in CBC, over whole blocks of 16 bytes. Says if it was done.
    async fn encrypt(&mut self, slot: u8, iv: &[u8; BLOCK], blocks: &mut [u8]) -> bool;
    async fn decrypt(&mut self, slot: u8, iv: &[u8; BLOCK], blocks: &mut [u8]) -> bool;

    /// Whether a key can be written here at all. Nobody is asked about one that cannot.
    fn can_store(&self) -> bool {
        true
    }
    /// Asks the person, on the display, if this key goes into the next free slot. It can never be taken out again, so
    /// nothing is written before they say yes there.
    fn ask_to_store(&mut self, key: &NewKey);
    /// The slot that it went into. None while nobody answered.
    async fn stored(&mut self) -> Option<Result<u8, NotStored>>;
    /// Takes the question away.
    fn forget_question(&mut self);
}

/// A key to keep for good.
#[derive(Clone)]
pub struct NewKey {
    pub slot: u8,
    pub is_encrypted: bool,
    /// 16 or 32 bytes, and before them the 12 of the IV when it is encrypted.
    bytes: [u8; 44],
    length: usize,
}

impl NewKey {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotStored {
    /// The person said no, or nothing.
    Refused,
    Failed,
}

const LIST: List = List::These(&[Command::new("crypto", "<cmd> <args>", "Encrypts with the keys inside of the chip")
    .words(&["decrypt", "encrypt", "has_key", "store_key"])
    .alone()]);

const USAGE: Wrong = Wrong::Say(
    "Usage:\r\n\
    crypto <cmd> <args>\r\n\
    Cmd list:\r\n\
    \tencrypt <key_slot:int> <iv:hex>\t - Using key from secure enclave and IV encrypt plain text with AES256CBC and encode to hex\r\n\
    \tdecrypt <key_slot:int> <iv:hex>\t - Using key from secure enclave and IV decrypt hex encoded encrypted with AES256CBC data to plain text\r\n\
    \thas_key <key_slot:int>\t - Check if secure enclave has key in slot\r\n\
    \tstore_key <key_slot:int> <key_type:str> <key_size:int> <key_data:hex>\t - Store key in secure enclave. !!! NON-REVERSIBLE OPERATION - READ MANUAL FIRST !!!\r\n",
);
const SLOT: Wrong = Wrong::Say("Incorrect or missing slot, expected int 1-100");
const TYPE: Wrong = Wrong::Say("Incorrect or missing key type, expected master, simple or encrypted");

/// `crypto`.
pub struct SecretCommands<S> {
    secrets: S,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Encrypt,
    Decrypt,
}

#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
pub enum Run {
    Has(u8),
    Cipher { way: Way, slot: u8, iv: [u8; BLOCK], text: Typed, step: Step },
    Store { key: NewKey, is_asked: bool },
}

#[derive(Clone, Copy)]
pub enum Step {
    Begins,
    Types,
    /// What was encrypted, from here on.
    Shows(usize),
}

/// What is typed to be encrypted, or two digits for each byte to decrypt.
pub struct Typed {
    bytes: [u8; ROOM],
    /// In letters, also of what found no room.
    length: usize,
    /// There is something that is no digit.
    is_wrong: bool,
}

impl Typed {
    const fn new() -> Self {
        Self { bytes: [0; ROOM], length: 0, is_wrong: false }
    }

    fn letter(&mut self, letter: u8) {
        // The last one is for the zero.
        if let Some(place) = self.bytes[..ROOM - 1].get_mut(self.length) {
            *place = letter;
        }
        self.length += 1;
    }

    fn digit(&mut self, letter: u8) {
        if let Some(place) = self.bytes.get_mut(self.length / 2) {
            let digit = char::from(letter).to_digit(16);
            self.is_wrong |= digit.is_none();
            *place = *place << 4 | digit.unwrap_or(0) as u8;
        }
        self.length += 1;
    }
}

impl<S: Secrets> SecretCommands<S> {
    pub const fn new(secrets: S) -> Self {
        Self { secrets }
    }

    async fn cipher(
        &mut self,
        way: Way,
        slot: u8,
        iv: &[u8; BLOCK],
        text: &mut Typed,
        step: &mut Step,
        around: Around<'_, '_>,
    ) -> Next {
        let Around { heard, page, .. } = around;
        match step {
            Step::Begins if !self.secrets.has_key(slot).await => {
                page.text("Unable to load key from slot ").number(slot.into());
                Next::Done
            }
            Step::Begins => {
                page.text(match way {
                    Way::Encrypt => "Enter plain text and press Ctrl+C to complete encryption:\r\n",
                    Way::Decrypt => "Enter Hex-encoded data and press Ctrl+C to complete decryption:\r\n",
                });
                *step = Step::Types;
                Next::Listen
            }
            Step::Types if !hear(way, text, heard, page) => Next::Listen,
            Step::Types if way == Way::Encrypt => {
                if text.length == 0 {
                    page.text("No input");
                    return Next::Done;
                }
                if text.length >= ROOM {
                    page.text("The input is longer than 511 letters");
                    return Next::Done;
                }
                text.length = (text.length + 1).next_multiple_of(BLOCK);
                if !self.secrets.encrypt(slot, iv, &mut text.bytes[..text.length]).await {
                    page.text("Failed to encrypt input");
                    return Next::Done;
                }
                page.text("Hex-encoded encrypted data:\r\n");
                *step = Step::Shows(0);
                Next::More
            }
            Step::Types => {
                let length = text.length / 2;
                if length > ROOM {
                    page.text("The input is longer than 512 bytes");
                } else if length == 0 || !text.length.is_multiple_of(2) {
                    page.text("Invalid or empty input");
                } else if text.is_wrong {
                    page.text("Failed to parse input");
                } else if !length.is_multiple_of(BLOCK)
                    || !self.secrets.decrypt(slot, iv, &mut text.bytes[..length]).await
                {
                    page.text("Failed to decrypt\r\n");
                } else {
                    // It is a text, so a zero ends it.
                    let end = text.bytes[..length].iter().position(|byte| *byte == 0).unwrap_or(length);
                    page.text("Decrypted data:\r\n").raw(&text.bytes[..end]).text("\r\n");
                }
                Next::Done
            }
            Step::Shows(at) => {
                let end = (*at + 80).min(text.length);
                page.text("\r\n");
                for byte in &text.bytes[*at..end] {
                    page.digits((*byte).into(), 16, 2);
                }
                *at = end;
                if end < text.length {
                    return Next::More;
                }
                page.text("\r\n");
                Next::Done
            }
        }
    }
}

/// True once Ctrl+C was typed.
#[inline(never)]
fn hear(way: Way, text: &mut Typed, heard: &mut Heard, page: &mut Page<'_>) -> bool {
    while let Some(byte) = heard.byte() {
        match byte {
            CTRL_C => {
                page.text("\r\n");
                return true;
            }
            b'\r' => {
                page.text("\r\n");
                if way == Way::Encrypt {
                    text.letter(b'\r');
                    text.letter(b'\n');
                }
            }
            b' '..=b'~' => {
                page.raw(&[byte]);
                match way {
                    Way::Encrypt => text.letter(byte),
                    // Two pastes can have one between them.
                    Way::Decrypt if byte == b' ' => {}
                    Way::Decrypt => text.digit(byte),
                }
            }
            _ => {}
        }
    }
    false
}

fn read_slot(arguments: &mut Arguments<'_>) -> Result<u8, Wrong> {
    match arguments.number() {
        Some(slot @ 1..=100) => Ok(slot as u8),
        _ => Err(SLOT),
    }
}

/// What the factory wrote is refused before anyone is asked: all of the first slots, and the key that is over them.
fn read_key(arguments: &mut Arguments<'_>) -> Result<NewKey, Wrong> {
    let slot = arguments.number().ok_or(SLOT)?;
    let is_encrypted = match arguments.word() {
        Some("master") => return Err(Wrong::Say("The master key belongs to the device, and is never written")),
        Some("simple") => false,
        Some("encrypted") => true,
        _ => return Err(TYPE),
    };
    let slot = match slot {
        ..=FACTORY_SLOTS => return Err(Wrong::Say("The slots up to 10 belong to the device, and are never written")),
        11..=99 => slot as u8,
        _ => return Err(Wrong::Say("The slot must be in the range 11-99")),
    };
    let length = match arguments.number() {
        Some(128) => 16,
        Some(256) => 32,
        _ => return Err(Wrong::Say("Incorrect or missing key size, expected 128 or 256")),
    };
    let length = if is_encrypted { length + 12 } else { length };
    let mut key = NewKey { slot, is_encrypted, bytes: [0; 44], length };
    let wrong = Wrong::Say("Incorrect or missing key data, expected hex encoded key with or without IV.");
    arguments.bytes(&mut key.bytes[..length]).ok_or(wrong)?;
    Ok(key)
}

impl<S: Secrets> Commands for SecretCommands<S> {
    type Run = Run;

    const LIST: &'static List = &LIST;

    fn start(&mut self, _: &Command, arguments: &mut Arguments<'_>) -> Result<Run, Wrong> {
        let way = match arguments.word() {
            Some("encrypt") => Way::Encrypt,
            Some("decrypt") => Way::Decrypt,
            Some("has_key") => return read_slot(arguments).map(Run::Has),
            Some("store_key") => {
                let key = read_key(arguments)?;
                if !self.secrets.can_store() {
                    return Err(Wrong::Say("This firmware writes no keys yet"));
                }
                return Ok(Run::Store { key, is_asked: false });
            }
            _ => return Err(USAGE),
        };
        let slot = read_slot(arguments)?;
        let mut iv = [0; BLOCK];
        arguments.bytes(&mut iv).ok_or(Wrong::Say("Incorrect or missing IV, expected 16 bytes in hex"))?;
        Ok(Run::Cipher { way, slot, iv, text: Typed::new(), step: Step::Begins })
    }

    fn effect(run: &Run) -> Effect {
        match run {
            Run::Has(_) | Run::Cipher { .. } => Effect::Reads,
            Run::Store { .. } => Effect::Critical,
        }
    }

    fn hears(run: &Run) -> Hears {
        match run {
            Run::Has(_) => Hears::Stop,
            Run::Cipher { .. } => Hears::All,
            Run::Store { .. } => Hears::OnlyStop,
        }
    }

    async fn next(&mut self, run: &mut Run, around: Around<'_, '_>) -> Next {
        let (key, is_asked) = match run {
            Run::Has(slot) => {
                let has_key = self.secrets.has_key(*slot).await;
                around.page.text(if has_key { "Successfully loaded key" } else { "Unable to load key" });
                around.page.text(" from slot ").number((*slot).into());
                return Next::Done;
            }
            Run::Cipher { way, slot, iv, text, step } => {
                return self.cipher(*way, *slot, iv, text, step, around).await;
            }
            Run::Store { key, is_asked } => (key, is_asked),
        };
        let page = around.page;
        if !*is_asked {
            // Only the next free slot can be written, and which one that is has to be what they typed.
            if key.slot > 1 && !self.secrets.has_key(key.slot - 1).await {
                page.text("Slot ").number(u64::from(key.slot) - 1).text(" before ").number(key.slot.into());
                page.text(" is empty, which is not allowed");
                return Next::Done;
            }
            if self.secrets.has_key(key.slot).await {
                page.text("Key slot ").number(key.slot.into()).text(" is already used");
                return Next::Done;
            }
            *is_asked = true;
            self.secrets.ask_to_store(key);
        }
        match self.secrets.stored().await {
            None => return Next::At(around.now + LOOK_EVERY),
            Some(Ok(slot)) => _ = page.text("Success. Stored to slot: ").number(slot.into()),
            Some(Err(NotStored::Refused)) => _ = page.text("Not allowed on the Flipper"),
            Some(Err(NotStored::Failed)) => _ = page.text("Failure"),
        }
        Next::Done
    }

    async fn stop(&mut self, run: &mut Run) {
        if let Run::Store { is_asked: true, .. } = run {
            self.secrets.forget_question();
        }
    }
}
