// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use embassy_futures::join::join;
use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_kit::{Missing, Part, Radio as Wanted, Refusal, Tuning};
use oxiflipper_ports::codes::{Codes, Preset, SILENCE, Selection, Strength};
use oxiflipper_ports::{Antenna, Packets, Radio};
use oxiflipper_sandbox::{Can, Window};
use oxiflipper_signal::{Debounce, Pulse};

use crate::{
    Parts,
    desk::{Desk, Does, Room},
    hear::{Hearing, Listening, Raws},
    parts::{Air as Chip, Trouble, tuning},
    state::{Answer, Ears, Fresh, Order, State, Task},
};

/// After so many milliseconds the chip knows how loud it is where it just went.
const SETTLES: u64 = 2;

/// The driver that hears with the radio, and says how loud it is there.
pub struct Hears;

impl Does for Hears {
    const CAN: Can = Can::HEARS;

    fn order(desk: &Desk<'_>, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<Option<Order>, Refusal> {
        if let Some(ears) = Ears::of(&ask) {
            return desk.listen(ears);
        }
        match ask {
            OnAir::Strength { on } => desk.is_free(Part::SubGhz).map(|()| Some(Order::Strength(on))),
            OnAir::Has(Wanted::Outside) => Ok(Some(Order::HasModule)),
            OnAir::Has(_) => {
                to.put(true);
                Ok(None)
            }
            _ => Err(Refusal::NotPossible),
        }
    }
}

impl Hears {
    /// It goes on for as long as it is there, also while the app is busy or hangs. `codes` are for this alone.
    pub async fn serve(desk: &Desk<'_>, window: &Window, parts: &mut impl Parts, codes: &mut dyn Codes) -> Infallible {
        join(desk.serve::<Self>(window), Self::run(desk, parts, codes)).await.0
    }

    /// Does all that takes the radio, and has it for no longer than there is something to do.
    pub async fn run(desk: &Desk<'_>, parts: &mut impl Parts, codes: &mut dyn Codes) -> Infallible {
        loop {
            let chosen = parts.chosen();
            let from = desk.wait(&desk.air.runner, |state| state.wish(Can::HEARS, chosen)).await;
            let from = from.unwrap_or(chosen);
            if let Err(refusal) =
                parts.radio(from, async |radio| on_radio(desk, radio, from, chosen, codes).await).await
            {
                desk.air.lose(Part::SubGhz, refusal);
            }
        }
    }
}

async fn on_radio(desk: &Desk<'_>, radio: &mut dyn Chip, from: Antenna, chosen: Antenna, codes: &mut dyn Codes) {
    loop {
        // Nothing is on while nobody wants anything.
        Packets::rest(radio);
        match desk.task::<Hears>(from, chosen).await {
            Task::Leave => return,
            Task::Listen(ears) => {
                if let Err(refusal) = hear(desk, radio, ears, chosen, codes).await {
                    desk.air.lose(Part::SubGhz, refusal);
                }
            }
            Task::Do(Order::Listen(ears @ (Ears::Codes(on) | Ears::Raw { on, .. }))) => {
                // It listens there once it was told to the app.
                match radio.tune(&tuning(&on, chosen)) {
                    Ok(_) => desk.begin(ears),
                    Err(untuned) => desk.air.answer(Err(Trouble::from(untuned).0)),
                }
            }
            Task::Do(Order::Strength(on)) => {
                let measured = measure(desk, radio, &on, chosen).await;
                desk.air.answer(measured.map(Answer::Strength).map_err(|Trouble(refusal)| refusal));
            }
            Task::Do(Order::HasModule) => {
                let has = radio.has_module();
                desk.air.with(|state| state.has_module = has);
                desk.air.answer(Ok(Answer::Has(has)));
            }
            Task::Do(_) => desk.air.answer(Err(Refusal::NotPossible)),
        }
    }
}

async fn hear(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    ears: Ears,
    chosen: Antenna,
    codes: &mut dyn Codes,
) -> Result<(), Refusal> {
    let (on, hearing): (_, &mut dyn Hearing) = match &ears {
        Ears::Codes(on) => (on, &mut Coded(Debounce::default(), codes)),
        Ears::Raw { on, silence } => (on, &mut Raws { silence: *silence }),
        _ => return Err(Refusal::NotPossible),
    };
    radio.tune(&tuning(on, chosen)).map_err(|untuned| Trouble::from(untuned).0)?;
    let (ear, meter) = Radio::listen(radio);
    desk.hear(Part::SubGhz, ear, Some(meter), Some(on), hearing).await
}

/// How loud it is somewhere, for one moment.
async fn measure(desk: &Desk<'_>, radio: &mut dyn Chip, on: &Tuning, chosen: Antenna) -> Result<Strength, Trouble> {
    // The chip only says it of a signal, and it is the same place.
    let preset = if on.preset.is_for_packets() { Preset::Am650 } else { on.preset };
    radio.tune(&tuning(&Tuning { preset, ..*on }, chosen))?;
    let (ear, meter) = Radio::listen(radio);
    ear.listen(SILENCE);
    let _listening = Listening(ear);
    desk.clock.sleep(SETTLES).await;
    meter.strength().map(Strength).ok_or(Trouble(Refusal::Missing(Missing::Radio)))
}

/// All protocols look at each pulse.
struct Coded<'c>(Debounce, &'c mut dyn Codes);

impl Hearing for Coded<'_> {
    fn silence_after(&mut self) -> u32 {
        self.1.listen(Selection::ALL);
        SILENCE
    }

    fn hear(&mut self, pulse: Pulse, _: &mut State, _: &mut Room<'_>) -> Option<Fresh> {
        let Self(debounce, codes) = self;
        debounce.feed(pulse).and_then(|pulse| codes.hear(pulse)).map(fresh)
    }

    fn silence(&mut self, _: &mut State) -> Option<Fresh> {
        let Self(debounce, codes) = self;
        let last = debounce.silence().and_then(|pulse| codes.hear(pulse));
        let after = codes.silence();
        last.or(after).map(fresh)
    }

    fn lose(&mut self) {
        let Self(debounce, codes) = self;
        *debounce = Debounce::default();
        codes.reset();
    }
}

/// How loud it was is for whoever has the radio to say.
const fn fresh(code: oxiflipper_ports::codes::Code) -> Fresh {
    Fresh::Code(code, Strength(i16::MIN))
}
