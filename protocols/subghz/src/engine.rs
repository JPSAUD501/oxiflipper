// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Part};
use oxiflipper_signal::{Decoder, Encoder, Pulse};

use crate::protocols;
use crate::receiver::Receiver;
use crate::sender::Sender;
use crate::{
    BinRaw, BinRawFinder, Cipher, Code, Codes, Extra, Fact, Key, Maker, MakerKey, New, Owner, Press, Refused, Remote,
    Saved, Secret, SecretReader, Secrets, Selection, Sending, Settings, SettingsReader, ShortPulse, Strength,
    SubReader,
};

/// Knows how each protocol does it. It has room for all of them to listen, and for one code that it says.
#[derive(Clone, Debug)]
pub struct Engine {
    receiver: Receiver,
    /// None when there is nothing to say.
    sender: Option<Sender>,
}

impl Default for Engine {
    fn default() -> Self {
        Self { receiver: Receiver::new(Selection::NONE), sender: None }
    }
}

impl Codes for Engine {
    fn listen(&mut self, selection: Selection) {
        self.receiver = Receiver::new(selection);
    }

    fn hear(&mut self, pulse: Pulse) -> Option<Code> {
        self.receiver.feed(pulse)
    }

    fn silence(&mut self) -> Option<Code> {
        self.receiver.silence()
    }

    fn reset(&mut self) {
        self.receiver.reset();
    }

    fn is_same(&self, one: &Code, other: &Code) -> bool {
        let said = |mut code: Code| {
            match code.extra() {
                Extra::Pace(_) | Extra::Maker(_) | Extra::Held(_) => code.set_extra(Extra::None),
                _ => protocols::of_press(&mut code),
            }
            code
        };
        said(*one) == said(*other)
    }

    fn facts(&self, code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact)) {
        protocols::facts(code, secret, tell);
    }

    fn remote(&self, code: &Code, secret: &Secret) -> Option<Remote> {
        protocols::remote(code, secret)
    }

    fn button(&self, code: &Code, key: Key, secret: &Secret) -> Option<u8> {
        let remote = self.remote(code, secret)?;
        if key == Key::Ok {
            return Some(remote.button);
        }
        let button = protocols::button(code.protocol(), remote.button, key, secret)?;
        // Some remotes have fewer buttons than others of the same protocol.
        let is_there =
            self.with_remote(code, &Remote { button, ..remote }, secret).err() != Some(Refused::NoSuchButton);
        is_there.then_some(button)
    }

    fn owner(&self, code: &Code, key: Option<&MakerKey>) -> Option<Owner> {
        match key {
            Some(key) => protocols::owner(code, key),
            None => protocols::owner_without_key(code),
        }
    }

    fn owned(&self, code: &Code, owner: Option<&Owner>) -> Code {
        let mut code = *code;
        protocols::owned(&mut code, owner);
        code
    }

    fn with_remote(&self, code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused> {
        let mut code = *code;
        protocols::make(&mut code, remote, secret).map(|()| code)
    }

    fn create(&self, new: &New, secret: &Secret) -> Result<Code, Refused> {
        let mut code = Code::new(new.protocol, new.bits, 0).ok_or(Refused::CannotBeSent)?;
        protocols::blank(&mut code)?;
        match (code.extra(), secret) {
            (Extra::Maker(_), Secret::Maker(owner)) => {
                code.set_extra(Extra::Maker(Maker { name: Some(*owner.name()), seed: new.seed }));
            }
            (Extra::Seed(_), _) => code.set_extra(Extra::Seed(new.seed)),
            _ => {}
        }
        protocols::make(&mut code, &new.remote, secret).map(|()| code)
    }

    fn press(&mut self, code: &Code, press: &Press, secret: &Secret) -> Result<Sending, Refused> {
        let (mut sent, mut kept) = self.next(code, press, secret)?;
        self.say(&sent, secret)?;
        protocols::after(&mut sent);
        protocols::after(&mut kept);
        Ok(Sending { sent, kept })
    }

    fn say(&mut self, code: &Code, secret: &Secret) -> Result<(), Refused> {
        self.sender = None;
        self.sender = Some(Sender::new(code, secret)?);
        Ok(())
    }

    fn pulse(&mut self) -> Option<Pulse> {
        self.sender.as_mut()?.next()
    }

    fn again(&mut self) {
        if let Some(sender) = &mut self.sender {
            sender.again();
        }
    }

    fn read(&self, reader: &mut SubReader<'_>, part: &Part<'_>) -> Result<bool, Error> {
        reader.read(part)
    }

    fn finish(&self, reader: &mut SubReader<'_>) -> Result<Saved, Error> {
        reader.finish()
    }

    fn read_secret(
        &self,
        reader: &mut SecretReader,
        part: &Part<'_>,
        cipher: &mut dyn Cipher,
    ) -> Result<Option<Secrets>, Error> {
        reader.read(part, cipher)
    }

    fn read_settings(
        &self,
        reader: &mut SettingsReader,
        part: &Part<'_>,
        settings: &mut Settings<32, 1>,
    ) -> Result<(), Error> {
        reader.read(part, settings)
    }

    fn find_bits(
        &self,
        finder: &mut BinRawFinder,
        room: &[ShortPulse],
        strength: Strength,
        found: &mut BinRaw,
    ) -> bool {
        finder.hear(room, strength, found)
    }
}

impl Engine {
    /// What goes out now, and what the file keeps.
    fn next(&self, code: &Code, press: &Press, secret: &Secret) -> Result<(Code, Code), Refused> {
        let Some(remote) = self.remote(code, secret) else {
            return if press.key == Key::Ok { Ok((*code, *code)) } else { Err(Refused::NoSuchButton) };
        };
        let button = self.button(code, press.key, secret).ok_or(Refused::NoSuchButton)?;
        let is_same = button == remote.button;
        match remote.counter {
            Some(counter) if !protocols::keeps_counter(code.protocol(), button, press.key, secret) => {
                let next = Remote { counter: Some(protocols::count(code.protocol(), counter, press)), ..remote };
                let kept = self.with_remote(code, &next, secret)?;
                let sent = if is_same { kept } else { self.with_remote(code, &Remote { button, ..next }, secret)? };
                Ok((sent, kept))
            }
            // Nothing moves, so what was saved stays as it is.
            _ if is_same => Ok((*code, *code)),
            _ => Ok((self.with_remote(code, &Remote { button, ..remote }, secret)?, *code)),
        }
    }
}
