// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Carrier, Pulse};

use crate::{
    Lasts, Refusal,
    rfid::{Card, Demodulation, em4305, t5577},
};

/// The cards and readers of 125 kHz. A file of one is a [`Card`] too: see [`CardReader`](crate::rfid::CardReader).
pub trait Rfid {
    /// Each card that is held to the device comes as [`News::Tag`](crate::News::Tag). While it stays there it comes once.
    /// It [`Listens`](crate::Nature::Listens).
    fn read(&mut self) -> Result<(), Refusal>;

    /// The device is this card for a reader. It [`Sends`](crate::Nature::Sends).
    fn be(&mut self, card: &Card) -> Result<(), Refusal>;

    /// Makes a blank this card, and reads it back. The firmware knows the kinds of blanks, and tries them until one took
    /// it. It ends with [`Ending::Whole`](crate::Ending::Whole) once the card is right, and waits for one until then. How each
    /// try went is [`News::Tried`](crate::News::Tried). It
    /// [`Sends`](crate::Nature::Sends).
    fn write(&mut self, card: &Card) -> Result<(), Refusal>;

    /// The same with a T5577 block by block, for an app that makes its own. `old` opens the blank, and it has `new`
    /// afterwards. Nothing is read back, because only the app knows what it is, so it ends with
    /// [`Ending::Whole`](crate::Ending::Whole) once every block went out.
    fn write_t5577(&mut self, image: &t5577::Image, old: t5577::Password, new: t5577::Password) -> Result<(), Refusal>;

    /// From now on [`News::Field`](crate::News::Field) says when a reader is there, and when it is not any more. It
    /// [`Listens`](crate::Nature::Listens). That of [`Nfc`](crate::Nfc) can be watched at the same time.
    fn watch_field(&mut self) -> Result<(), Refusal>;

    /// Keeps a field of this many Hz on, and says nothing in it: a sensor in a tire wakes up. It
    /// [`Sends`](crate::Nature::Sends).
    fn hold_field(&mut self, frequency: u32) -> Result<(), Refusal>;

    /// Turns the coil on and off as these pulses say, without a wave of its own: a reader of magnetic stripes takes it for
    /// one that is pulled through. There are at most [`PULSES`](crate::PULSES) of them. It
    /// [`Sends`](crate::Nature::Sends).
    fn send_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal>;

    /// The same as [`read`](Self::read), and only in one of the two ways, which finds a card sooner when it is known which
    /// one it needs. The strongest cards are heard both ways. It takes the place of `read`, and [`Listens`](crate::Nature::Listens).
    fn read_only(&mut self, how: Demodulation) -> Result<(), Refusal>;

    /// Writes all that is heard in this field to a file, until [`stop`](crate::Hardware::stop), as `.ask.raw` and
    /// `.psk.raw` have it. The field of a card is [`Demodulation::field`]. The name is as [`Files`](crate::Files) takes it,
    /// and what was there goes. What the card was too slow for is a [`News::Broken`](crate::News::Broken), and so is the
    /// time under the lock. When the file cannot go on it is [`News::Lost`](crate::News::Lost), with
    /// [`Refusal::File`](crate::Refusal::File). It takes the place of `read`, and [`Listens`](crate::Nature::Listens).
    fn record(&mut self, file: &str, field: Carrier) -> Result<(), Refusal>;

    /// The device is the card of such a file: it loads the field of a reader as the card did. It
    /// [`Sends`](crate::Nature::Sends).
    fn play(&mut self, file: &str, lasts: Lasts) -> Result<(), Refusal>;

    /// Makes this field, and gives all that is heard in it as [`News::Pulses`](crate::News::Pulses), for an app that knows a
    /// kind of card of its own. A high pulse is one in which the card loads the field. It takes the place of `read`, and
    /// [`Listens`](crate::Nature::Listens).
    fn listen(&mut self, field: Carrier) -> Result<(), Refusal>;

    /// Makes this field, and says something to a card with it: in a low pulse the field is off, as a blank wants its
    /// commands. Then the field stays on until [`stop`](crate::Hardware::stop), and what comes back is
    /// [`News::Pulses`](crate::News::Pulses). There are at most [`PULSES`](crate::PULSES) of them, and with none it is only
    /// the field. It [`Sends`](crate::Nature::Sends).
    fn ask(&mut self, field: Carrier, pulses: &[Pulse]) -> Result<(), Refusal>;

    /// The device is a card that no protocol here knows. A high pulse loads the field of the reader. The lengths count its
    /// waves, 8 for each, because a card has no clock but them: at 125 kHz they are microseconds. There are at most
    /// [`PULSES`](crate::PULSES) of them. It [`Sends`](crate::Nature::Sends).
    fn be_pulses(&mut self, pulses: &[Pulse], lasts: Lasts) -> Result<(), Refusal>;

    /// As [`write_t5577`](Self::write_t5577), for an EM4305 that asks for no password.
    fn write_em4305(&mut self, image: &em4305::Image) -> Result<(), Refusal>;

    /// Writes only these blocks of a T5577, as [`t5577::write_blocks`] says, and leaves the others as they are. It ends with
    /// [`Ending::Whole`](crate::Ending::Whole) once they went out. It [`Sends`](crate::Nature::Sends).
    fn write_blocks(&mut self, blocks: &[t5577::Block], password: t5577::Password) -> Result<(), Refusal>;

    /// Writes one block and locks it. **Nobody can ever write it again.** So the key that begins it has an action that
    /// `commits` too, and [`keep_sending`](crate::Hardware::keep_sending) is not enough. All else is as in
    /// [`write_blocks`](Self::write_blocks). No other write here locks a thing, and what the pulses of [`ask`](Self::ask) do
    /// only the app knows.
    fn lock_block(&mut self, block: t5577::Block, password: t5577::Password) -> Result<(), Refusal>;
}
