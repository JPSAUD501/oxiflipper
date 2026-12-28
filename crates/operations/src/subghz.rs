// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::fmt::Write as _;
use core::future::{Future as _, pending, poll_fn};
use core::pin::pin;
use core::task::Poll;

use oxiflipper_app::Needs;
use oxiflipper_area_subghz::{
    Burst, Chosen, Fault, Found as Its, Gives, Held, How, Kind, Meaning, Modulation, Opened, Sending, Setting, Stream,
    Tools, Watching, What, Which, Work, Wrong, facts, work_commands,
};
use oxiflipper_cc1101::Frequency;
use oxiflipper_chat::{Chat, Trouble};
use oxiflipper_console::Effect;
use oxiflipper_design::Line;
use oxiflipper_device::subghz::{
    ChatTrouble, Decoded, FileTrouble, Keys, Listening, Loaded, NoChat, NotEncrypted, Plain, Pulse, Radio, Run,
    SimpleKey, SubGhz, SubGhzCommands,
};
use oxiflipper_ports::codes::{Cipher, Code, Codes, Extra, Fact, Key, Pace, Protocol};
use oxiflipper_ports::ears::Ears;
use oxiflipper_ports::{Antenna, Barred, Card, Clock, Copies, Files, Gps, Packets, Radio as Air, Random};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::Level;
use oxiflipper_ui::{Ending, Language, NewNames};

use crate::{
    Calls, Paper, Takes,
    chat::Talk,
    ended, keep,
    station::{self, Came, Does},
};

type Station<'s> = station::Station<'s, Task, Its>;

/// No screen has a chat, so that is no work of the area.
#[allow(clippy::large_enum_variant, reason = "there is only one, and no heap for it")]
enum Task {
    Area(Work),
    Talk(Talk),
}

impl Does for Task {
    fn effect(&self) -> Effect {
        match self {
            Self::Area(work) => oxiflipper_ui::Work::effect(work),
            Self::Talk(_) => Effect::Sends,
        }
    }
}

/// What a job of these commands gets from the device.
pub struct SubGhzDrivers<'d, R: Air + Packets> {
    pub card: &'d dyn Card,
    pub radio: &'d mut R,
    pub gps: &'d mut dyn Gps,
    pub cipher: &'d mut dyn Cipher,
    pub codes: &'d mut dyn Codes,
    pub ears: &'d mut dyn Ears,
    pub random: &'d dyn Random,
    pub clock: &'d dyn Clock,
    /// How the device is called, for the others in a chat.
    pub name: &'d str,
}

/// The commands of the radio for remotes, for as long as this is there. Without drivers they only read a line.
pub async fn serve_subghz<R: Air + Packets>(calls: &Calls, mut drivers: Option<SubGhzDrivers<'_, R>>) -> ! {
    let mut held = Held::default();
    let (station, chat) = (Station::new(&calls.turns), Chat::new());
    let name = drivers.as_ref().map_or("", |drivers| drivers.name);
    let does = async |doing: station::Doing<'_, Task, Its>| {
        let Some(drivers) = &mut drivers else { return };
        let SubGhzDrivers { card, radio, gps, cipher, codes, ears, random, clock, .. } = drivers;
        let (files, clock) = (Files::new(*card), *clock);
        match &doing.work {
            Task::Area(work) => {
                let tools = Tools {
                    files,
                    clock,
                    radio: &mut **radio,
                    gps: &mut **gps,
                    cipher: &mut **cipher,
                    codes: &mut **codes,
                    ears: &mut **ears,
                    random: *random,
                    permit: doing.permit(),
                    names: NewNames::START,
                    change: &|| None,
                };
                let (stop, tell) = (doing.stop(), &doing.tell());
                doing.go(clock, || async { ended(work_commands(work, tools, &mut held, stop, tell).await) }).await;
            }
            Task::Talk(talk) => {
                let (permit, stop) = (doing.permit(), doing.stop());
                doing.go(clock, || talk.run(&chat, &calls.turns, &mut **radio, permit, stop, clock)).await;
            }
        }
    };
    station.serve(calls, SubGhzCommands::new(SubGhzDoor::new(&station, &chat, name)), does).await
}

/// The radio for remotes, as the commands ask for it.
struct SubGhzDoor<'s> {
    station: &'s Station<'s>,
    chat: &'s Chat,
    name: &'s str,
    /// What came while the command only asked whether there is more.
    next: Option<Sign>,
    /// What comes next of these is the one with this number.
    pulses: Option<(Burst, usize)>,
    /// In tenths of a dBm.
    strength: Cell<i16>,
    loaded: Option<(Line, Antenna, u32)>,
}

/// What a command prints of what is decoded.
#[allow(clippy::large_enum_variant, reason = "there is one of them, and no heap for it")]
enum Sign {
    Code(Code, Meaning),
    Missed,
}

impl<'s> SubGhzDoor<'s> {
    const fn new(station: &'s Station<'s>, chat: &'s Chat, name: &'s str) -> Self {
        Self { station, chat, name, next: None, pulses: None, strength: Cell::new(NOTHING), loaded: None }
    }

    /// Only one job goes on at a time.
    async fn start(&self, work: Work) {
        self.station.finish().await;
        self.station.start(Task::Area(work));
    }

    /// The next thing that the job found. At its end there is how it ended.
    async fn found(&self) -> Result<Its, Ending> {
        loop {
            match self.station.news().await {
                Came::Fact(found) => return Ok(found),
                Came::Over(ending) => return Err(ending),
                Came::Progress(_) => {}
            }
        }
    }

    /// What it found until now.
    fn look(&self) -> Option<Its> {
        loop {
            match self.station.look()? {
                Came::Fact(found) => return Some(found),
                Came::Over(ending) => self.station.failed(ending),
                Came::Progress(_) => {}
            }
        }
    }

    /// Starts to send, and says false when that may not be there. What else is in the way is said after the command.
    async fn send(&self, what: What, times: u32, antenna: Antenna) -> bool {
        self.station.finish().await;
        if times == 0 {
            return true;
        }
        let settings = self.station.settings();
        self.station.start(Task::Area(Work::Send(Sending {
            what,
            which: Which::Key(Key::Ok),
            how: How::Times(times),
            seed: None,
            moves: settings.counter,
            limits: settings.limits,
            antenna,
            copies: Copies::default(),
        })));
        loop {
            match self.station.news().await {
                // It has all that it needs, and the first pulse is on its way.
                Came::Progress(_) | Came::Fact(Its::Sent(_)) => return true,
                Came::Fact(Its::Barred(_)) => return false,
                Came::Over(ending) => {
                    self.station.failed(ending);
                    return true;
                }
                Came::Fact(_) => {}
            }
        }
    }
}

/// In tenths of a dBm, before anybody asked the radio.
const NOTHING: i16 = -1_280;

const fn antenna(radio: Radio) -> Antenna {
    match radio {
        Radio::Inside => Antenna::Inside,
        Radio::Outside => Antenna::Outside,
    }
}

/// The first two lines are Momentum's own, and so are the short names for what most remotes have. After those each thing
/// that the screens say has a line, in their words.
fn describe(code: &Code, means: &Meaning, into: &mut [u8]) -> usize {
    let mut into = Paper::new(into);
    let digits = if code.bits() > 32 { 16 } else { 8 };
    let name = code.protocol().name();
    let _ = write!(into, "{name} {}bit\r\nKey:0x{:0digits$X}\r\n", code.bits(), code.key());
    for fact in means.facts() {
        let _ = match fact {
            Fact::Pulse(pulse) => write!(into, "Te:{pulse}us\r\n"),
            Fact::Guard(guard) => write!(into, "GT:Te*{guard}\r\n"),
            fact => {
                let (words, value) = facts::row(fact, code, Language::English);
                let name = match fact {
                    Fact::Serial(_) => "Sn",
                    Fact::Button(..) => "Btn",
                    Fact::Counter(_) => "Cnt",
                    Fact::Maker => "MF",
                    _ => words.of(Language::English),
                };
                write!(into, "{name}:{}\r\n", value.as_str())
            }
        };
    }
    into.len()
}

/// Why a file did not open, in the words of the command.
fn trouble(ending: Ending, fault: Option<&Fault>) -> FileTrouble {
    match (fault.map(|fault| (fault.wrong, fault.field.as_str())), ending) {
        (Some((Wrong::Newer, _)), _) => FileTrouble::WrongKind,
        (Some((Wrong::OtherFile, _) | (_, "Filetype" | "Version")), _) => FileTrouble::NoHead,
        (Some((Wrong::Unknown, "Preset")), _) => FileTrouble::UnknownPreset,
        (Some((Wrong::Unknown, _)), _) => FileTrouble::NoSender,
        (Some((_, "Frequency")), _) => FileTrouble::NoFrequency,
        (Some((_, "Preset")), _) => FileTrouble::NoPreset,
        (Some((Wrong::Value, "Custom_preset_data")), _) => FileTrouble::BadPreset,
        (Some((_, "Custom_preset_data")), _) => FileTrouble::PresetSize,
        (Some((_, "Protocol")), _) => FileTrouble::NoProtocol,
        (Some((Wrong::Missing | Wrong::Count | Wrong::Value, _)), _) => FileTrouble::BadKey,
        // It is a remote, and no recording.
        (None, Ending::Failed(ProblemCode::Invalid)) => FileTrouble::WrongKind,
        (None, _) => FileTrouble::NoFile,
    }
}

impl SubGhz for SubGhzDoor<'_> {
    fn is_debug(&self) -> bool {
        self.station.settings().is_debug
    }

    fn name(&self) -> &str {
        self.name
    }

    async fn take(&mut self, radio: Radio) -> Radio {
        if radio == Radio::Inside {
            return radio;
        }
        self.start(Work::Watch(Watching { gps: None, looks_outside: true, seconds: None })).await;
        let mut has_module = false;
        while let Ok(found) = self.found().await {
            if let Its::HasModule(is_there) = found {
                has_module = is_there;
                break;
            }
        }
        self.station.finish().await;
        if has_module { Radio::Outside } else { Radio::Inside }
    }

    fn reaches(&self, _: Radio, frequency: u32) -> bool {
        Frequency::new(frequency).is_some()
    }

    async fn stop(&mut self) {
        // What was said last still goes out, as long as nobody stopped the radio.
        if self.station.goes_on() {
            self.chat.leave().await;
        }
        self.station.finish().await;
        *self = Self::new(self.station, self.chat, self.name);
    }

    async fn load_keys(&mut self) -> Keys {
        self.start(Work::LookForMakers).await;
        let mut keys = Keys { has_makers: false, has_own: false };
        while let Ok(found) = self.found().await {
            if let Its::Makers([has_makers, has_own]) = found {
                keys = Keys { has_makers, has_own };
            }
        }
        keys
    }

    async fn listen(&mut self, radio: Radio, frequency: u32, for_what: Listening) -> u32 {
        let setting = Setting {
            frequency,
            modulation: Chosen::Ours(Modulation::Am650),
            antenna: antenna(radio),
            copies: Copies::default(),
        };
        let gives = match for_what {
            Listening::Decoded => Gives::Codes,
            Listening::Pulses => Gives::Pulses,
            Listening::Strength => Gives::Strength,
        };
        self.start(Work::Follow { from: Stream::Air(setting), gives }).await;
        real(frequency)
    }

    fn decoded(&mut self, into: &mut [u8]) -> Option<Decoded> {
        let sign = match self.next.take() {
            Some(sign) => sign,
            None => loop {
                if let Some(sign) = sign(self.look()?) {
                    break sign;
                }
            },
        };
        Some(match sign {
            Sign::Code(code, means) => Decoded::Text(describe(&code, &means, into)),
            Sign::Missed => Decoded::Missed,
        })
    }

    fn pulse(&mut self) -> Option<Pulse> {
        loop {
            if let Some((burst, next)) = &mut self.pulses
                && let Some(pulse) = burst.pulses().get(*next)
            {
                *next += 1;
                return Some(match pulse.level() {
                    Level::High => Pulse::High(pulse.length()),
                    Level::Low => Pulse::Low(pulse.length()),
                });
            }
            self.pulses = None;
            match self.look()? {
                Its::Pulses(burst) => self.pulses = Some((burst, 0)),
                Its::Lost => return Some(Pulse::Missed),
                _ => {}
            }
        }
    }

    fn strength(&self) -> i32 {
        while let Some(found) = self.look() {
            if let Its::Louder { strength, .. } = found {
                self.strength.set(strength.0);
            }
        }
        self.strength.get().into()
    }

    async fn decode_file(&mut self, path: &str) -> Result<(), FileTrouble> {
        let path = Line::whole(path).ok_or(FileTrouble::NoFile)?;
        self.start(Work::Follow { from: Stream::File(path), gives: Gives::Codes }).await;
        let mut fault = None;
        loop {
            match self.found().await {
                Ok(Its::Opened(_)) => return Ok(()),
                Ok(Its::Fault(why)) => fault = Some(why),
                Ok(_) => {}
                Err(ending) => return Err(trouble(ending, fault.as_ref())),
            }
        }
    }

    async fn decode_more(&mut self) -> bool {
        loop {
            match self.found().await {
                Ok(found) => {
                    self.next = sign(found);
                    if self.next.is_some() {
                        return true;
                    }
                }
                Err(ending) => {
                    self.station.failed(ending);
                    return false;
                }
            }
        }
    }

    async fn send_key(&mut self, radio: Radio, frequency: u32, key: SimpleKey) -> bool {
        let SimpleKey { key, pulse, repeat } = key;
        let Some(code) = Code::new(Protocol::Princeton, 24, key.into()) else { return true };
        let code = code.with(Extra::Pace(Pace { pulse, guard: None }));
        self.send(What::Told { frequency, modulation: Modulation::Am650, code }, repeat, antenna(radio)).await
    }

    async fn send_loaded(&mut self) -> bool {
        match self.loaded.take() {
            Some((path, antenna, times)) => self.send(What::File(path), times, antenna).await,
            None => true,
        }
    }

    async fn send_carrier(&mut self, frequency: u32) -> Option<u32> {
        self.send(What::Wave(frequency), 1, Antenna::Inside).await.then(|| real(frequency))
    }

    fn is_sending(&self) -> bool {
        while self.look().is_some() {}
        self.station.goes_on()
    }

    async fn load(&mut self, radio: Radio, path: &str, repeat: u32, into: &mut [u8]) -> Result<Loaded, FileTrouble> {
        let path = Line::whole(path).ok_or(FileTrouble::NoFile)?;
        self.start(Work::Open { what: What::File(path.clone()) }).await;
        let (mut opened, mut fault) = (None, None);
        let ending = loop {
            match self.found().await {
                Ok(Its::Opened(Opened { frequency, kind, .. })) => opened = Some((frequency, kind)),
                Ok(Its::Fault(why)) => fault = Some(why),
                Ok(_) => {}
                Err(ending) => break ending,
            }
        };
        let (frequency, kind) = opened.ok_or_else(|| trouble(ending, fault.as_ref()))?;
        if Frequency::new(frequency).is_none() {
            return Err(FileTrouble::BadFrequency);
        }
        let protocol = match kind {
            Kind::Code { code, .. } if !code.protocol().can_be_sent() => return Err(FileTrouble::NoSender),
            Kind::Code { code, .. } => code.protocol().name(),
            // A sensor or a pager only speaks.
            Kind::Report(_) => return Err(FileTrouble::NoSender),
            Kind::Bits { .. } => "BinRAW",
            Kind::Recording { .. } => "RAW",
        };
        self.loaded = Some((path, antenna(radio), repeat));
        Ok(Loaded { frequency, protocol: keep(protocol, into) })
    }

    async fn start_chat(&mut self, radio: Radio, frequency: u32) -> Result<(), NoChat> {
        self.station.finish().await;
        let limits = self.station.settings().limits;
        self.chat.renew();
        self.station.start(Task::Talk(Talk { hertz: frequency, from: antenna(radio), limits }));
        let mut starts = pin!(async {
            if !self.chat.starts().await {
                // How the job ended says why.
                pending::<()>().await;
            }
        });
        let mut over = pin!(self.station.over());
        poll_fn(|cx| {
            if starts.as_mut().poll(cx).is_ready() {
                return Poll::Ready(Ok(()));
            }
            over.as_mut().poll(cx).map(|ending| {
                Err(if ending == Ending::Failed(ProblemCode::Region) { NoChat::Barred } else { NoChat::NoRadio })
            })
        })
        .await
    }

    fn say(&mut self, text: &[u8]) -> bool {
        self.chat.say(text)
    }

    fn hear(&mut self, into: &mut [u8]) -> usize {
        self.station.pass_over();
        self.chat.hear(into)
    }

    fn chat_trouble(&mut self) -> Option<ChatTrouble> {
        self.chat.trouble().map(|trouble| match trouble {
            Trouble::Barred(Barred::TimeUp { minutes }) => ChatTrouble::TimeUp { minutes },
            Trouble::Barred(_) => ChatTrouble::Restricted,
            Trouble::Lost => ChatTrouble::Lost,
            Trouble::Gone => ChatTrouble::Gone,
        })
    }

    async fn encrypt(&mut self, what: Plain, from: &str, to: &str, iv: &[u8; 16]) -> Result<(), NotEncrypted> {
        let (Some(from), Some(path)) = (Line::whole(from), Line::whole(to)) else {
            return Err(NotEncrypted::NotRead);
        };
        self.start(Work::Encrypt { path, from, start: Some(*iv), is_numbered: false }).await;
        let mut is_damaged = false;
        loop {
            match self.found().await {
                Ok(found) => is_damaged |= matches!(found, Its::Fault(_)),
                Err(Ending::Done) => return Ok(()),
                // Momentum has one answer for all that goes wrong with raw data.
                Err(ending) => {
                    let is_read = !is_damaged && ending != Ending::Failed(ProblemCode::NotFound);
                    let is_other = what == Plain::Raw || is_read;
                    return Err(if is_other { NotEncrypted::NotWritten } else { NotEncrypted::NotRead });
                }
            }
        }
    }
}

/// The chip moves in steps, so it is never quite where it was told to be.
fn real(frequency: u32) -> u32 {
    Frequency::new(frequency).map_or(frequency, Frequency::real)
}

fn sign(found: Its) -> Option<Sign> {
    match found {
        Its::Opened(Opened { kind: Kind::Code { code, means, .. }, .. }) => Some(Sign::Code(code, means)),
        Its::Lost => Some(Sign::Missed),
        _ => None,
    }
}

impl<S: SubGhz> Takes for SubGhzCommands<S> {
    fn needs(run: &Run) -> Option<Needs> {
        let radio = match run {
            Run::Usage { .. } | Run::DecodeFile { .. } | Run::Encrypt { .. } => return None,
            Run::SendCarrier { .. } => Radio::Inside,
            Run::Listen { radio, .. }
            | Run::SendKey { radio, .. }
            | Run::SendFile { radio, .. }
            | Run::Chat { radio, .. } => *radio,
        };
        Some(match radio {
            Radio::Inside => Needs::SUBGHZ,
            Radio::Outside => Needs::SUBGHZ_OUTSIDE,
        })
    }
}
