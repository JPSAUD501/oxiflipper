// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{Heard, OnAir, Writer};
use oxiflipper_kit::{
    Ban, Ending, Nature, Part, Refusal, Right, Rights, Sent, Tuning, signal::Carrier, subghz::is_frequency,
};

/// The infrared light and the radio, as whoever has their drivers gives them to an app. The app names what it wants as a
/// value, and only what it may do gets here. Where the region lets it send, and whether something else has the part, is for
/// the driver to know.
///
/// When this is dropped, all that the app did with them is over.
pub trait Air {
    /// Does it, or says why not. What the answer has besides, as [`OnAir`] says for each, goes into `to`, which has room
    /// for the longest. The name of a file is a whole one here, from the root of the card.
    fn act(&mut self, ask: OnAir<'_>, to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>>;

    /// From now on the app sends one signal after the other with this part, and one key began all of them. So when the
    /// person ends that between two of them, the app hears [`Ending::Stopped`] too.
    fn keeps(&mut self, _part: Part) {}

    /// Ends all that the app does with this part, also what it listens to. [`Part::Pins`] is the mirror of the radio.
    fn stop(&mut self, part: Part) -> impl Future<Output = ()>;
}

/// For where no driver answers.
pub struct NoAir;

impl Air for NoAir {
    async fn act(&mut self, _: OnAir<'_>, _: &mut Writer<'_>) -> Result<(), Refusal> {
        Err(Refusal::NotPossible)
    }

    async fn stop(&mut self, _: Part) {}
}

/// Decides what of it an app may do. The app is on the other side of the wall, so nothing that it says about its rights or
/// its keys counts, only what the firmware saw itself.
pub(crate) struct Guard {
    /// What the package names, and what the person gave of it.
    named: Rights,
    given: Rights,
    is_locked: bool,
    /// The key that the app hears of right now `sends` on the picture.
    has_key: bool,
    /// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending).
    keeps_light: bool,
    keeps_radio: bool,
    /// The radio is on a pin, and may change to another one without a key.
    mirrors: bool,
}

/// What an app needs for something. None is that it only asks how something is.
fn takes(ask: &OnAir<'_>) -> Option<(Part, Nature)> {
    Some(match ask {
        OnAir::SendInfrared { .. } | OnAir::SendRaw { .. } | OnAir::MakeInfrared { .. } => {
            (Part::Infrared, Nature::Sends)
        }
        OnAir::ListenInfrared | OnAir::ListenInfraredRaw { .. } => (Part::Infrared, Nature::Listens),
        OnAir::SendCode { .. }
        | OnAir::SendPulses { .. }
        | OnAir::SendPacket { .. }
        | OnAir::MakeRadio { .. }
        | OnAir::SendFile { .. }
        | OnAir::PressFile { .. } => (Part::SubGhz, Nature::Sends),
        OnAir::Buttons { .. }
        | OnAir::Listen { .. }
        | OnAir::ListenRaw { .. }
        | OnAir::ListenForPackets { .. }
        | OnAir::Strength { .. } => (Part::SubGhz, Nature::Listens),
        OnAir::Mirror(Some(_)) => (Part::Pins, Nature::Serves),
        OnAir::MaySend { .. }
        | OnAir::Region
        | OnAir::Frequency { .. }
        | OnAir::Preset { .. }
        | OnAir::Has(_)
        | OnAir::Mirror(None) => return None,
    })
}

/// Whether there is a radio that can do it, wherever it is allowed.
fn is_possible(ask: &OnAir<'_>) -> bool {
    let is_there =
        |on: &Tuning, is_for_packets| is_frequency(on.frequency) && on.preset.is_for_packets() == is_for_packets;
    match ask {
        OnAir::SendRaw { carrier, .. } | OnAir::MakeInfrared { carrier, .. } => {
            let Carrier { frequency, duty } = carrier;
            (10_000..=1_000_000).contains(frequency) && (1..=1_000_000).contains(duty)
        }
        OnAir::SendCode { on, .. }
        | OnAir::SendPulses { on, .. }
        | OnAir::MakeRadio { on, .. }
        | OnAir::Listen { on }
        | OnAir::ListenRaw { on, .. } => is_there(on, false),
        OnAir::SendPacket { bytes, on, .. } => is_there(on, true) && bytes.len() <= Sent::LONGEST_PACKET,
        OnAir::ListenForPackets { on } => is_there(on, true),
        OnAir::Strength { on } => is_frequency(on.frequency),
        OnAir::MaySend { frequency } => is_frequency(*frequency),
        OnAir::SendInfrared { .. }
        | OnAir::ListenInfrared
        | OnAir::ListenInfraredRaw { .. }
        | OnAir::SendFile { .. }
        | OnAir::PressFile { .. }
        | OnAir::Buttons { .. }
        | OnAir::Region
        | OnAir::Frequency { .. }
        | OnAir::Preset { .. }
        | OnAir::Has(_)
        | OnAir::Mirror(_) => true,
    }
}

impl Guard {
    pub const fn new(named: Rights, given: Rights) -> Self {
        Self { named, given, is_locked: false, has_key: false, keeps_light: false, keeps_radio: false, mirrors: false }
    }

    /// The next thing that the app hears is a key, and it `sends` on the picture that the person sees.
    pub const fn key_sends(&mut self) {
        self.has_key = true;
    }

    /// The app heard it, and what it does from now on is not for this key.
    pub const fn is_over(&mut self) {
        self.has_key = false;
    }

    pub const fn lock(&mut self, is_locked: bool) {
        self.is_locked = is_locked;
        if is_locked {
            (self.keeps_light, self.keeps_radio, self.mirrors) = (false, false, false);
        }
    }

    /// Where it says whether a part goes on without a key for each time.
    const fn kept(&mut self, part: Part) -> Option<&mut bool> {
        match part {
            Part::Infrared => Some(&mut self.keeps_light),
            Part::SubGhz => Some(&mut self.keeps_radio),
            Part::Pins => Some(&mut self.mirrors),
            _ => None,
        }
    }

    pub const fn end(&mut self, part: Part) {
        if let Some(kept) = self.kept(part) {
            *kept = false;
        }
    }

    pub const fn hears(&mut self, heard: &Heard<'_>) {
        // One signal of several that is over by itself is not the end of them.
        if let Heard::Ended(part @ Part::Pins, _) | Heard::Ended(part, Ending::Stopped) | Heard::Lost(part, _) = heard {
            self.end(*part);
        }
    }

    fn check(&mut self, part: Part, nature: Nature) -> Result<(), Refusal> {
        // To send with a radio it is enough that the app names it. What counts is the key.
        let has = |right| self.named.has(right) && (self.given.has(right) || nature == Nature::Sends);
        let missing = part.rights().with(Right::Radio).iter().find(|right| !has(*right));
        let goes_on = self.kept(part).is_some_and(|kept| *kept);
        if let Some(right) = missing {
            Err(Refusal::NotAllowed(Ban::Right(right)))
        } else if self.is_locked {
            Err(Refusal::NotAllowed(Ban::Locked))
        } else if nature.needs_key() && !self.has_key && !goes_on {
            Err(Refusal::NotAllowed(Ban::Key))
        } else {
            Ok(())
        }
    }

    pub fn allows(&mut self, ask: &OnAir<'_>) -> Result<(), Refusal> {
        takes(ask).map_or(Ok(()), |(part, nature)| self.check(part, nature))?;
        if is_possible(ask) { Ok(()) } else { Err(Refusal::NotPossible) }
    }

    pub fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        if !matches!(part, Part::Infrared | Part::SubGhz) {
            return Err(Refusal::NotPossible);
        }
        self.check(part, Nature::Sends)?;
        self.kept(part).into_iter().for_each(|kept| *kept = true);
        Ok(())
    }

    /// The driver did it.
    pub const fn done(&mut self, ask: &OnAir<'_>) {
        if let OnAir::Mirror(pin) = ask {
            self.mirrors = pin.is_some();
        }
    }
}
