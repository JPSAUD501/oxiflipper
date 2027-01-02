// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use oxiflipper_calls::{OnAir, Writer};
use oxiflipper_files::Place;
use oxiflipper_kit::{Ban, Lasts, Missing, Part, Refusal, Tuning};
use oxiflipper_ports::codes::{self, BinRaw, Codes, Key, Press, Saying, Signal, Step};
use oxiflipper_ports::{Antenna, Files, Packets, Used};
use oxiflipper_sandbox::{Can, Window};
use oxiflipper_signal::{Carrier, Repeat};
use oxiflipper_storage::File;

use crate::{
    Parts, Rules, Vault, card,
    desk::{Desk, Does},
    parts::{Air as Chip, Trouble, stretched, tuning},
    pulses::{End, KeptPulses, Made, NoCard, Pulses, packed, times},
    state::{Answer, Name, OnRadio, Order, Task},
};

/// The most that one press sends the same, whatever the file says.
const LONGEST_PRESS: u32 = 200;
/// What the app hears when it was on the air for all of [`LONGEST`](crate::LONGEST). After a minute it has all of that
/// again.
pub(crate) const TIME_UP: Refusal = Refusal::NotAllowed(Ban::Airtime { minutes: 1 });

/// The driver that sends with the radio all that is no packet.
pub struct Sends;

/// The tools of the radio, which are not the radio.
pub struct Tools<'t, 'p, V> {
    pub files: Files<'p>,
    pub vault: V,
    /// They are for this alone.
    pub codes: &'t mut dyn Codes,
    pub rules: &'t dyn Rules,
}

/// All that is known before the first pulse goes out.
struct Ready {
    on: Tuning,
    used: Used,
    /// For how many milliseconds at most.
    most: u64,
    signal: Out,
    /// How often its protocol or its file wants it.
    least: u32,
}

enum Out {
    /// What [`Codes`] is ready to say.
    Code,
    /// Those of a file that no protocol knows. They are beside it.
    Bits,
    Recording(File, Place),
    Pulses(usize),
    Made,
}

impl Does for Sends {
    const CAN: Can = Can::SENDS;

    fn order(desk: &Desk<'_>, ask: OnAir<'_>, _: &mut Writer<'_>) -> Result<Option<Order>, Refusal> {
        // A name that is cut would be another file.
        let name = |file| Name::whole(file).ok_or(Refusal::NotPossible);
        let (what, lasts) = match ask {
            OnAir::SendCode { code, on, lasts } => (OnRadio::Code(code, on), lasts),
            OnAir::SendPulses { pulses, on, lasts, goes_on } => {
                let mut pulses = pulses.values().map(|pulse| packed(stretched(pulse)));
                let Some(count) = desk.gather(&mut pulses, goes_on)? else { return Ok(None) };
                (OnRadio::Pulses(count, on), lasts)
            }
            OnAir::MakeRadio { on, lasts } => (OnRadio::Made(on), lasts),
            OnAir::SendFile { file, radio, lasts } => {
                (OnRadio::File { name: name(file)?, key: Key::Ok, step: Step::By(1), radio }, lasts)
            }
            OnAir::PressFile { file, key, step, radio, lasts } => {
                (OnRadio::File { name: name(file)?, key, step, radio }, lasts)
            }
            OnAir::Buttons { file } => {
                desk.is_free(Part::SubGhz)?;
                return Ok(Some(Order::Buttons(name(file)?)));
            }
            _ => return Err(Refusal::NotPossible),
        };
        Ok(Some(Order::Radio(what, lasts)))
    }
}

impl Sends {
    /// It goes on for as long as it is there, also while the app is busy or hangs.
    pub async fn serve<V: Vault>(
        desk: &Desk<'_>,
        window: &Window,
        parts: &mut impl Parts,
        tools: Tools<'_, '_, V>,
    ) -> Infallible {
        join(desk.serve::<Self>(window), Self::run(desk, parts, tools)).await.0
    }

    /// Does all that takes the radio or the files, and has the radio for no longer than there is something to do.
    pub async fn run<V: Vault>(desk: &Desk<'_>, parts: &mut impl Parts, mut tools: Tools<'_, '_, V>) -> Infallible {
        let tools = &mut tools;
        loop {
            let chosen = parts.chosen();
            let Some(from) = desk.wait(&desk.air.runner, |state| state.wish(Can::SENDS, chosen)).await else {
                let Some(Order::Buttons(name)) = desk.air.with(|state| state.order.take()) else { continue };
                let answer = card::buttons(&mut tools.files, &tools.vault, tools.codes, name.as_str()).await;
                desk.air.answer(answer.map(Answer::Buttons).map_err(|Trouble(refusal)| refusal));
                continue;
            };
            if let Err(refusal) =
                parts.radio(from, async |radio| on_radio(desk, radio, from, chosen, tools).await).await
            {
                desk.air.lose(Part::SubGhz, refusal);
            }
        }
    }
}

async fn on_radio<V: Vault>(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    from: Antenna,
    chosen: Antenna,
    tools: &mut Tools<'_, '_, V>,
) {
    loop {
        // Nothing is on while nobody wants anything.
        Packets::rest(radio);
        match desk.task::<Sends>(from, chosen).await {
            Task::Leave => return,
            Task::Do(Order::Radio(what, lasts)) => send_now(desk, radio, what, lasts, chosen, tools).await,
            Task::Do(_) | Task::Listen(_) => desk.air.answer(Err(Refusal::NotPossible)),
        }
    }
}

async fn send_now<V: Vault>(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    what: OnRadio,
    lasts: Lasts,
    chosen: Antenna,
    tools: &mut Tools<'_, '_, V>,
) {
    let mut bits = BinRaw::EMPTY;
    let ready = match select(desk.cut(), prepare(desk, radio, what, chosen, tools, &mut bits)).await {
        Either::First(cut) => {
            desk.air.answer(Ok(Answer::Done));
            return desk.air.finish(End::Cut(cut).told(Part::SubGhz, TIME_UP));
        }
        Either::Second(Err(Trouble(refusal))) => {
            desk.air.finish(None);
            return desk.air.answer(Err(refusal));
        }
        Either::Second(Ok(ready)) => ready,
    };
    desk.air.answer(Ok(Answer::Done));
    let end = play(desk, radio, &ready, &bits, lasts, tools).await;
    finish(desk, radio, end, (ready.used, ready.on.frequency), tools.rules);
}

/// It is out, or as much of it as there will ever be, and the app hears why.
pub(crate) fn finish(desk: &Desk<'_>, radio: &mut dyn Chip, end: End, (used, hertz): (Used, u32), rules: &dyn Rules) {
    let now = desk.clock.now();
    desk.air.with(|state| state.budget.spend(now));
    let why = match end {
        End::TooLong => TIME_UP,
        End::Late => match radio.may_send(hertz, rules.limits()) {
            Err(barred) => Trouble::from(barred).0,
            Ok(()) if used == Used::Outside && !radio.has_module() => {
                desk.air.with(|state| state.has_module = false);
                return desk.air.lose(Part::SubGhz, Refusal::Missing(Missing::Radio));
            }
            Ok(()) => Refusal::NotPossible,
        },
        _ => Refusal::NotPossible,
    };
    desk.air.finish(end.told(Part::SubGhz, why));
}

impl Desk<'_> {
    /// How long the next signal may be, in milliseconds.
    pub(crate) fn time_left(&self) -> Result<u64, Trouble> {
        let now = self.clock.now();
        self.air.with(|state| state.budget.left(now)).ok_or(Trouble(TIME_UP))
    }
}

/// Everything up to the first pulse. The counter of a remote is in its file before that one goes out, so that no empty
/// battery leaves the file behind the receiver.
async fn prepare<V: Vault>(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    what: OnRadio,
    chosen: Antenna,
    tools: &mut Tools<'_, '_, V>,
    bits: &mut BinRaw,
) -> Result<Ready, Trouble> {
    let Tools { files, vault, codes, rules } = tools;
    let (on, saved) = match &what {
        OnRadio::Code(_, on) | OnRadio::Pulses(_, on) | OnRadio::Made(on) => (*on, None),
        OnRadio::File { name, radio, .. } => {
            let (saved, file) = card::read(files, name.as_str(), bits).await?;
            let codes::Radio { frequency, preset, .. } = saved.radio;
            (Tuning { frequency, preset, radio: *radio }, Some((saved, file)))
        }
        OnRadio::Packet { .. } => return Err(Trouble(Refusal::NotPossible)),
    };
    radio.may_send(on.frequency, rules.limits())?;
    let used = radio.tune(&tuning(&on, chosen))?;

    let mut least = 1;
    let signal = match what {
        OnRadio::Code(code, _) => {
            let (code, secret) = card::secret(files, vault, *codes, code).await;
            codes.say(&code, &secret)?;
            Out::Code
        }
        OnRadio::Pulses(count, _) => Out::Pulses(count),
        OnRadio::File { name, key, step, .. } => {
            let (saved, file) = saved.ok_or(Trouble(Refusal::Missing(Missing::File)))?;
            least = saved.repeats.unwrap_or(1).clamp(1, LONGEST_PRESS);
            match saved.signal {
                Signal::Code(code) => {
                    let (code, secret) = card::secret(files, vault, *codes, code).await;
                    let press = codes.press(&code, &Press { key, step, mode: saved.mode }, &secret)?;
                    if press.kept != code {
                        card::update(files, name.as_str(), &press.kept).await?;
                    }
                    Out::Code
                }
                // Nobody knows its buttons.
                _ if key != Key::Ok => return Err(Trouble(Refusal::NotPossible)),
                Signal::BinRaw => Out::Bits,
                Signal::Raw(from) => Out::Recording(file, from),
            }
        }
        OnRadio::Made(_) | OnRadio::Packet { .. } => Out::Made,
    };
    Ok(Ready { on, used, most: desk.time_left()?, signal, least })
}

async fn play<V: Vault>(
    desk: &Desk<'_>,
    radio: &mut dyn Chip,
    ready: &Ready,
    bits: &BinRaw,
    lasts: Lasts,
    tools: &mut Tools<'_, '_, V>,
) -> End {
    let Ready { on, most, signal, least, .. } = ready;
    let carrier = Carrier { frequency: on.frequency, duty: 1_000_000 };
    let goes_on = || desk.goes_on(lasts);
    let times = times(lasts, *least);
    let (mut code, mut unknown, mut kept);
    let mut pulses = match signal {
        Out::Code => {
            code = Repeat::new(Saying(&mut *tools.codes), times, goes_on);
            Pulses::Known(&mut code)
        }
        Out::Bits => {
            unknown = Repeat::new(bits.play(), times, goes_on);
            Pulses::Known(&mut unknown)
        }
        Out::Pulses(count) => {
            kept = Repeat::new(KeptPulses::new(desk, *count), times, goes_on);
            Pulses::Known(&mut kept)
        }
        Out::Made => Pulses::<NoCard>::Made(Made::new(desk, Part::SubGhz, lasts)),
        Out::Recording(file, from) => {
            let end = desk.clock.now() + most;
            let mut file = file.clone();
            let mut left = times;
            loop {
                let most = end.saturating_sub(desk.clock.now());
                let mut player = Pulses::Card(card::OnCard::play(&mut tools.files, &mut file, *from));
                match desk.play(radio.emitter(), carrier, &mut player, most).await {
                    End::Whole => left = left.saturating_sub(1),
                    other => return other,
                }
                if left == 0 && !goes_on() {
                    return End::Whole;
                }
            }
        }
    };
    desk.play(radio.emitter(), carrier, &mut pulses, *most).await
}
