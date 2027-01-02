// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Part};
use oxiflipper_signal::{Encoder, Pulse};

use crate::{
    BinRaw, BinRawFinder, Cipher, Code, Fact, Key, MakerKey, New, Owner, Press, Refused, Remote, Saved, Secret,
    SecretReader, Secrets, Selection, Sending, Settings, SettingsReader, ShortPulse, Strength, SubReader,
};

/// After a silence as long as this one, in microseconds, whoever listens calls [`Codes::silence`]. No code has a longer
/// one inside, and upstream has nothing like it.
pub const SILENCE: u32 = 150_000;

/// What only somebody can do who knows how each protocol does it.
///
/// There is one place for what is heard and one for what is said, so it is lent to one job at a time. Whatever is not
/// about that place can be asked at any time.
pub trait Codes {
    /// Hears these from now on, all at once, and forgets what came before.
    fn listen(&mut self, selection: Selection);

    /// The code that this pulse ends, in what comes out of [`Debounce`](crate::Debounce) or of a recording. When it ends
    /// the codes of more than one protocol, the first in the order of [`Protocol`](crate::Protocol) counts.
    fn hear(&mut self, pulse: Pulse) -> Option<Code>;

    /// Nothing came for [`SILENCE`]. Most codes are over with the silence after them. Upstream only hears
    /// those once something else ends the silence.
    fn silence(&mut self) -> Option<Code>;

    /// Some of it was lost, so what comes next does not follow what was heard. It still remembers what it said last where
    /// that has to be, so that the rest of a code that goes on is not a new one.
    fn reset(&mut self);

    /// Whether a remote that is held said the same again. How fast it was measured to be is never twice the same, who made
    /// it is something that we found out, and some remotes number the codes of a press.
    fn is_same(&self, one: &Code, other: &Code) -> bool;

    /// What the code says about its remote, one thing after the other, and never more than [`Fact::MOST`].
    fn facts(&self, code: &Code, secret: &Secret, tell: &mut dyn FnMut(Fact));

    /// None when the protocol has no such parts.
    fn remote(&self, code: &Code, secret: &Secret) -> Option<Remote>;

    /// Which button a key of the Flipper stands for. None when that key does nothing.
    fn button(&self, code: &Code, key: Key, secret: &Secret) -> Option<u8>;

    /// Who made the remote, if it is one of this key, or if the code or its file is enough to know without any.
    /// [`Search`](crate::Search) asks this for a whole card.
    fn owner(&self, code: &Code, key: Option<&MakerKey>) -> Option<Owner>;

    /// The code with what its file says about who made it, or that nobody knows.
    fn owned(&self, code: &Code, owner: Option<&Owner>) -> Code;

    /// The same remote with another button, counter or serial.
    fn with_remote(&self, code: &Code, remote: &Remote, secret: &Secret) -> Result<Code, Refused>;

    /// The first code of a remote that did not exist before.
    fn create(&self, new: &New, secret: &Secret) -> Result<Code, Refused>;

    /// Gets ready to say what this press sends.
    fn press(&mut self, code: &Code, press: &Press, secret: &Secret) -> Result<Sending, Refused>;

    /// Gets ready to say this code as it is, so a counter in it does not move.
    fn say(&mut self, code: &Code, secret: &Secret) -> Result<(), Refused>;

    /// The next pulse of what it says. None after the last one, and when there is nothing to say.
    fn pulse(&mut self) -> Option<Pulse>;

    /// Says the same from its start. These remotes have no short way to say that a button is still held.
    fn again(&mut self);

    /// As [`SubReader::read`]. Most works open a file, and what reads it is as large as a few protocols, so it is here for
    /// the same reason as they are.
    fn read(&self, reader: &mut SubReader<'_>, part: &Part<'_>) -> Result<bool, Error>;

    /// As [`SubReader::finish`].
    fn finish(&self, reader: &mut SubReader<'_>) -> Result<Saved, Error>;

    /// As [`SecretReader::read`].
    fn read_secret(
        &self,
        reader: &mut SecretReader,
        part: &Part<'_>,
        cipher: &mut dyn Cipher,
    ) -> Result<Option<Secrets>, Error>;

    /// As [`SettingsReader::read`], with room for one preset at a time.
    fn read_settings(
        &self,
        reader: &mut SettingsReader,
        part: &Part<'_>,
        settings: &mut Settings<32, 1>,
    ) -> Result<(), Error>;

    /// As [`BinRawFinder::hear`]. All that listens looks for them.
    fn find_bits(&self, finder: &mut BinRawFinder, room: &[ShortPulse], strength: Strength, found: &mut BinRaw)
    -> bool;
}

/// The pulses of what somebody is ready to say, for whoever sends them.
pub struct Saying<'c>(pub &'c mut dyn Codes);

impl Iterator for Saying<'_> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        self.0.pulse()
    }
}

impl Encoder for Saying<'_> {
    fn again(&mut self) {
        self.0.again();
    }
}
