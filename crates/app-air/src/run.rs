// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_files::Place;
use oxiflipper_kit::{Ban, Lasts, Missing, Part, Refusal, Tuning};
use oxiflipper_ports::codes::{self, BinRaw, Codes, Key, Press, Saying, Signal};
use oxiflipper_ports::{
    self as ports, Antenna, Ear, Emitter, Exchange, Files, Packets, Radio, Stop, Unheard, Untuned, Used,
};
use oxiflipper_signal::{Carrier, Repeat};
use oxiflipper_storage::File;

use crate::{
    Air, AppAir, LONGEST, Parts, Vault,
    budget::Budget,
    card,
    hear::Hearing,
    parts::{Pressed, Trouble, antenna},
    send::{End, KeptPulses, Made, Pulses, times},
    state::{Answer, Ears, OnRadio, Order, Task, Wish},
};

/// How long the hardware stays with the app after the last thing that it did with it, in milliseconds. A scan asks for one
/// strength after the other, and to take the hardware each time takes longer than that. It is at rest meanwhile.
const LINGER: u64 = 1_000;
/// The most that one press sends the same, whatever the file says.
const LONGEST_PRESS: u32 = 200;
/// What the app hears when it was on the air for all of [`LONGEST`]. After a minute it has all of that again.
const TIME_UP: Refusal = Refusal::NotAllowed(Ban::Airtime { minutes: 1 });

/// The tools of the radio, which are not the radio.
struct Tools<'t, 'p, V> {
    files: &'t mut Files<'p>,
    vault: &'t V,
    codes: &'t mut dyn Codes,
    budget: &'t mut Budget,
    chosen: Antenna,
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
    Packet([u8; ports::LONGEST_PACKET], usize),
    Made,
}

impl AppAir<'_> {
    /// Does all that takes hardware, for as long as the app is there. It is polled beside the app, also while that is busy
    /// or hangs. `files` and `codes` are for this alone.
    pub async fn run(
        &self,
        parts: &mut impl Parts,
        mut files: Files<'_>,
        vault: &impl Vault,
        codes: &mut dyn Codes,
    ) -> ! {
        if let Some(settings) = self.with(|state| state.unread.take()) {
            card::read_settings(&mut files, settings).await;
            self.with(|state| state.settings = Some(settings));
            self.hand.wake();
        }
        let mut budget = Budget::new();
        loop {
            let chosen = parts.chosen();
            let (part, from) = match self.wait(&self.runner, |state| state.wish(chosen)).await {
                Wish::Files(name) => {
                    self.with(|state| state.order = None);
                    let answer = card::buttons(&mut files, vault, codes, name.as_str()).await;
                    self.answer(answer.map(Answer::Buttons).map_err(|Trouble(refusal)| refusal));
                    continue;
                }
                Wish::Open(part, from) => (part, from),
            };
            let done = if part == Part::Infrared {
                parts.light(async |ear, emitter| self.on_light(ear, emitter, chosen).await).await
            } else {
                let tools = Tools { files: &mut files, vault, codes: &mut *codes, budget: &mut budget, chosen };
                parts.radio(from, async |radio| self.on_radio(radio, from, tools).await).await
            };
            if let Err(refusal) = done {
                self.lose(part, refusal);
            }
        }
    }

    async fn task(&self, part: Part, from: Antenna, chosen: Antenna) -> Task {
        let next = || self.wait(&self.runner, |state| state.task(part, from, chosen));
        self.clock.within(LINGER, next).await.unwrap_or(Task::Leave)
    }

    async fn on_light(&self, ear: &mut dyn Ear, emitter: &mut dyn Emitter, chosen: Antenna) {
        loop {
            match self.task(Part::Infrared, Antenna::Inside, chosen).await {
                Task::Leave => return,
                Task::Listen(ears) => {
                    let hearing = match ears {
                        Ears::RawLight { silence } => Hearing::Raw(silence),
                        _ => Hearing::light(),
                    };
                    // Only a radio can be gone.
                    let _ = self.hear(Part::Infrared, ear, None, None, hearing).await;
                }
                Task::Do(Order::Light(what, lasts)) => {
                    self.answer(Ok(Answer::Done));
                    let is_toggled = self.with(|state| {
                        state.is_toggled = !state.is_toggled;
                        state.is_toggled
                    });
                    let end = self.play_light(emitter, what, is_toggled, lasts, LONGEST).await;
                    self.finish(end.told(Part::Infrared, Refusal::NotPossible));
                }
                Task::Do(Order::Listen(ears)) => self.begin(ears),
                Task::Do(_) => self.answer(Err(Refusal::NotPossible)),
            }
        }
    }

    fn begin(&self, ears: Ears) {
        self.with(|state| {
            state.ears = Some(ears);
            // What was not told yet is of what it listened to before.
            state.fresh = None;
        });
        self.answer(Ok(Answer::Done));
    }

    async fn on_radio<V: Vault>(&self, radio: &mut dyn Air, from: Antenna, mut tools: Tools<'_, '_, V>) {
        loop {
            // Nothing is on while nobody wants anything.
            Packets::rest(radio);
            let chosen = tools.chosen;
            match self.task(Part::SubGhz, from, chosen).await {
                Task::Leave => return,
                Task::Listen(ears) => {
                    if let Err(refusal) = self.hear_radio(radio, ears, chosen, tools.codes).await {
                        self.lose(Part::SubGhz, refusal);
                    }
                }
                Task::Do(Order::Listen(ears)) => match check(radio, &ears, chosen) {
                    Ok(_) => self.begin(ears),
                    Err(untuned) => self.answer(Err(Trouble::from(untuned).0)),
                },
                Task::Do(Order::Strength(on)) => {
                    let measured = self.measure(radio, &on, chosen).await;
                    self.answer(measured.map(Answer::Strength).map_err(|Trouble(refusal)| refusal));
                }
                Task::Do(Order::HasModule) => {
                    let has = radio.has_module();
                    self.with(|state| state.has_module = has);
                    self.answer(Ok(Answer::Has(has)));
                }
                Task::Do(Order::Radio(what, lasts)) => self.transmit_now(radio, what, lasts, &mut tools).await,
                Task::Do(_) => self.answer(Err(Refusal::NotPossible)),
            }
        }
    }

    async fn hear_radio(
        &self,
        radio: &mut dyn Air,
        ears: Ears,
        chosen: Antenna,
        codes: &mut dyn Codes,
    ) -> Result<(), Refusal> {
        let (on, hearing) = match &ears {
            Ears::Codes(on) => (on, Hearing::codes(codes)),
            Ears::Raw { on, silence } => (on, Hearing::Raw(*silence)),
            Ears::Packets(on) => {
                let exchange = Exchange::new(radio, tuning(on, chosen)).map_err(|untuned| Trouble::from(untuned).0)?;
                return self.hear_packets(exchange).await;
            }
            Ears::Light | Ears::RawLight { .. } => return Err(Refusal::NotPossible),
        };
        radio.tune(&tuning(on, chosen)).map_err(|untuned| Trouble::from(untuned).0)?;
        let (ear, meter) = Radio::listen(radio);
        self.hear(Part::SubGhz, ear, Some(meter), Some(on), hearing).await
    }

    async fn transmit_now<V: Vault>(
        &self,
        radio: &mut dyn Air,
        what: OnRadio,
        lasts: Lasts,
        tools: &mut Tools<'_, '_, V>,
    ) {
        let mut bits = BinRaw::EMPTY;
        let ready = match select(self.cut(), self.prepare(radio, what, tools, &mut bits)).await {
            Either::First(cut) => {
                self.answer(Ok(Answer::Done));
                return self.finish(End::Cut(cut).told(Part::SubGhz, TIME_UP));
            }
            Either::Second(Err(Trouble(refusal))) => {
                self.finish(None);
                return self.answer(Err(refusal));
            }
            Either::Second(Ok(ready)) => ready,
        };
        self.answer(Ok(Answer::Done));
        let end = self.play_radio(radio, &ready, &bits, lasts, tools).await;
        tools.budget.spend(self.clock.now());
        let why = match end {
            End::TooLong => TIME_UP,
            End::Late => match radio.may_send(ready.on.frequency, self.rules.limits()) {
                Err(barred) => Trouble::from(barred).0,
                Ok(()) if ready.used == Used::Outside && !radio.has_module() => {
                    self.with(|state| state.has_module = false);
                    return self.lose(Part::SubGhz, Refusal::Missing(Missing::Radio));
                }
                Ok(()) => Refusal::NotPossible,
            },
            _ => Refusal::NotPossible,
        };
        self.finish(end.told(Part::SubGhz, why));
    }

    /// Everything up to the first pulse. The counter of a remote is in its file before that one goes out, so that no empty
    /// battery leaves the file behind the receiver.
    async fn prepare<V: Vault>(
        &self,
        radio: &mut dyn Air,
        what: OnRadio,
        tools: &mut Tools<'_, '_, V>,
        bits: &mut BinRaw,
    ) -> Result<Ready, Trouble> {
        let Tools { files, vault, codes, budget, chosen } = tools;
        let (on, saved) = match &what {
            OnRadio::Code(_, on) | OnRadio::Pulses(_, on) | OnRadio::Packet { on, .. } | OnRadio::Made(on) => {
                (*on, None)
            }
            OnRadio::File { name, radio, .. } => {
                let (saved, file) = card::read(files, name.as_str(), bits).await?;
                let codes::Radio { frequency, preset, .. } = saved.radio;
                (Tuning { frequency, preset, radio: *radio }, Some((saved, file)))
            }
        };
        radio.may_send(on.frequency, self.rules.limits())?;
        let used = if matches!(what, OnRadio::Packet { .. }) {
            Packets::listen(radio, &tuning(&on, *chosen))?
        } else {
            radio.tune(&tuning(&on, *chosen))?
        };

        let mut least = 1;
        let signal = match what {
            OnRadio::Code(code, _) => {
                let (code, secret) = card::secret(files, *vault, *codes, code).await;
                codes.say(&code, &secret)?;
                Out::Code
            }
            OnRadio::Pulses(count, _) => Out::Pulses(count),
            OnRadio::Packet { bytes: given, count, .. } => {
                let mut bytes = [0; _];
                bytes.iter_mut().zip(given).for_each(|(place, byte)| *place = byte);
                Out::Packet(bytes, count)
            }
            OnRadio::Made(_) => Out::Made,
            OnRadio::File { name, key, step, .. } => {
                let (saved, file) = saved.ok_or(Trouble(Refusal::Missing(Missing::File)))?;
                least = saved.repeats.unwrap_or(1).clamp(1, LONGEST_PRESS);
                match saved.signal {
                    Signal::Code(code) => {
                        let (code, secret) = card::secret(files, *vault, *codes, code).await;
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
        };
        let most = budget.left(self.clock.now()).ok_or(Trouble(TIME_UP))?;
        Ok(Ready { on, used, most, signal, least })
    }

    async fn play_radio<V: Vault>(
        &self,
        radio: &mut dyn Air,
        ready: &Ready,
        bits: &BinRaw,
        lasts: Lasts,
        tools: &mut Tools<'_, '_, V>,
    ) -> End {
        let Ready { on, most, signal, least, .. } = ready;
        let carrier = Carrier { frequency: on.frequency, duty: 1_000_000 };
        let goes_on = || self.goes_on(lasts);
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
                kept = Repeat::new(KeptPulses::new(self, *count), times, goes_on);
                Pulses::Known(&mut kept)
            }
            Out::Made => Pulses::Made(Made::new(self, Part::SubGhz, lasts)),
            Out::Recording(file, from) => {
                let end = self.clock.now() + most;
                let mut file = file.clone();
                let mut left = times;
                loop {
                    let most = end.saturating_sub(self.clock.now());
                    let mut player = Pulses::Card(card::OnCard::play(tools.files, &mut file, *from));
                    match self.play(radio.emitter(), carrier, &mut player, most).await {
                        End::Whole => left = left.saturating_sub(1),
                        other => return other,
                    }
                    if left == 0 && !goes_on() {
                        return End::Whole;
                    }
                }
            }
            Out::Packet(bytes, count) => {
                let bytes = bytes.get(..*count).unwrap_or_default();
                let packets = self.send_packets(radio, on, bytes, times, lasts, tools.chosen);
                return match select3(self.cut(), packets, self.clock.sleep(*most)).await {
                    Either3::First(cut) => End::Cut(cut),
                    Either3::Second(end) => end,
                    Either3::Third(()) => End::TooLong,
                };
            }
        };
        self.play(radio.emitter(), carrier, &mut pulses, *most).await
    }

    async fn send_packets(
        &self,
        radio: &mut dyn Air,
        on: &Tuning,
        bytes: &[u8],
        times: u32,
        lasts: Lasts,
        chosen: Antenna,
    ) -> End {
        let Ok(mut exchange) = Exchange::new(radio, tuning(on, chosen)) else { return End::Late };
        let stop = Stop::new();
        let mut left = times;
        loop {
            match exchange.send(bytes, self.rules.limits(), &Pressed, &stop).await {
                Ok(()) => left = left.saturating_sub(1),
                Err(Unheard::Barred(barred)) => return End::Refused(Trouble::from(barred).0),
                Err(Unheard::Length) => return End::Refused(Refusal::NotPossible),
                Err(Unheard::Gone | Unheard::Stopped) => return End::Late,
            }
            if left == 0 && !self.goes_on(lasts) {
                return End::Whole;
            }
        }
    }
}

pub(crate) fn tuning(on: &Tuning, chosen: Antenna) -> ports::Tuning<'_> {
    let from = antenna(on.radio, chosen);
    ports::Tuning {
        hertz: on.frequency,
        registers: on.preset.registers().bytes(),
        from,
        is_isolated: false,
        copies: ports::Copies::default(),
    }
}

/// Whether the radio can listen there. It does so once it was told to the app.
fn check(radio: &mut dyn Air, ears: &Ears, chosen: Antenna) -> Result<Used, Untuned> {
    match ears {
        Ears::Codes(on) | Ears::Raw { on, .. } => radio.tune(&tuning(on, chosen)),
        Ears::Packets(on) => Packets::listen(radio, &tuning(on, chosen)),
        Ears::Light | Ears::RawLight { .. } => Err(Untuned::OutOfReach),
    }
}
