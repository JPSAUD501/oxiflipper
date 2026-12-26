// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation, what the display says meanwhile, and what the program gets.

use core::num::NonZeroU32;

use oxiflipper_design::{Content, Icon, Line, Message, Name, Picture, Progress, View};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SignalSendResult, SubghzDecodeResult, SubghzFactsResult,
    SubghzFrequenciesResult, SubghzListenResult, SubghzRecordResult, SubghzSave, SubghzSignal,
};
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::{Code, Extra, Maker, Pace, Protocol, Radio as Tuned, Secret, Selection};
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Step, options::Value as _, words::common};

use crate::{
    Counter, Hertz, How, Kind, List, ListEdit, Modulation, Of, Opened, Options, Place, Problem, Repeats, Screen,
    Sending, Subghz, What, WhenFull, Which, Why, Work, words,
};

const LISTENING: Both = Both("Listening", "Ouvindo");
const RECORDING: Both = Both("Recording", "Gravando");
const RECORDED: Both = Both("Recorded", "Gravado");
const READ: Both = Both("Read", "Lido");

pub(crate) const OPERATIONS: &[Operation] = &[
    Operation::SignalSend,
    Operation::SubghzListen,
    Operation::SubghzFacts,
    Operation::SubghzSave,
    Operation::SubghzEdit,
    Operation::SubghzRecord,
    Operation::SubghzDecode,
    Operation::SubghzFrequencies,
];

/// The longest recording that a program makes, in seconds.
const LONGEST: u32 = 600;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Asked {
    Send {
        /// None is for as long as the program holds the button.
        times: Option<NonZeroU32>,
    },
    Listen,
    Facts,
    Decode {
        which: u8,
    },
    /// What to save is what the area has open.
    Save,
    Record {
        seconds: u32,
    },
    Edit {
        counter: u32,
    },
    /// Nothing only asks which there are.
    Frequencies(Option<ListEdit>),
}

impl Subghz {
    pub(crate) fn begin_asked(request: &Request<'_>, options: &Options) -> Result<Self, ProblemCode> {
        let new = |asked, path| {
            let path = Line::whole(path).ok_or(ProblemCode::TooLong)?;
            Ok(Self { path, ..Self::new(Place::new(Screen::Asked(asked)), options) })
        };
        match request {
            Request::SignalSend(request) => {
                let which = Which::named(request.button).ok_or(ProblemCode::NotFound)?;
                let times = (!request.is_held).then(|| NonZeroU32::new(request.times).unwrap_or(NonZeroU32::MIN));
                Ok(Self { which, ..new(Asked::Send { times }, request.path)? })
            }
            Request::SubghzListen(request) => {
                let mut area = new(Asked::Listen, "")?;
                area.tune(request.frequency, request.modulation)?;
                let listening = &mut area.radio.listening;
                // What a person hides from a list would be a silence that a program cannot explain.
                listening.selection = Selection::ALL;
                listening.finds_unknown = false;
                (listening.repeats, listening.when_full) = (Repeats::OneRow, WhenFull::RemoveOld);
                (listening.saves_all, listening.ends_with_first) = (false, true);
                Ok(area)
            }
            Request::SubghzFacts(request) => new(Asked::Facts, request.path),
            Request::SubghzDecode(request) => {
                let which = u8::try_from(request.which).unwrap_or(u8::MAX);
                new(Asked::Decode { which }, request.path)
            }
            Request::SubghzSave(request) => {
                let mut area = new(Asked::Save, request.path)?;
                area.opened = Some(described(request)?);
                Ok(area)
            }
            Request::SubghzRecord(request) => {
                let seconds = request.seconds;
                if !(1..=LONGEST).contains(&seconds) {
                    return Err(ProblemCode::Invalid);
                }
                let mut area = new(Asked::Record { seconds }, request.path)?;
                area.tune(request.frequency, request.modulation)?;
                area.radio.recording.above = None;
                Ok(area)
            }
            Request::SubghzEdit(request) => new(Asked::Edit { counter: request.counter }, request.path),
            Request::SubghzFrequencies(request) => {
                let list = if request.is_for_hopping { List::Hopping } else { List::Mine };
                let hertz = |hertz| Hertz::new(hertz).map(Hertz::get).ok_or(ProblemCode::Invalid);
                let edit = match (request.add, request.remove) {
                    (0, 0) => None,
                    (add, 0) => Some(ListEdit::Add(list, hertz(add)?)),
                    (0, remove) => Some(ListEdit::Remove(list, remove)),
                    _ => return Err(ProblemCode::Invalid),
                };
                new(Asked::Frequencies(edit), "")
            }
            _ => Err(ProblemCode::Unsupported),
        }
    }

    /// Sets the radio for this one time, and leaves the settings of the person as they are.
    fn tune(&mut self, frequency: u32, modulation: &str) -> Result<(), ProblemCode> {
        let mut setting = self.radio.listening.setting;
        if frequency != 0 {
            setting.frequency = Hertz::new(frequency).ok_or(ProblemCode::Invalid)?.get();
            self.radio.listening.hop = None;
        }
        if !modulation.is_empty() {
            setting.modulation = Modulation::read(modulation).ok_or(ProblemCode::Invalid)?;
        }
        (self.radio.listening.setting, self.radio.recording.setting) = (setting, setting);
        Ok(())
    }

    pub(crate) fn asked_work(&self, asked: Asked) -> Option<Work> {
        let path = self.path.clone();
        Some(match asked {
            Asked::Send { times } => Work::Send(Sending {
                what: What::File(path),
                which: self.which,
                how: times.map_or(How::Held, |times| How::Times(times.get())),
                moves: self.radio.moves,
                limits: self.radio.limits,
                antenna: self.radio.antenna,
            }),
            Asked::Listen => Work::Listen(self.radio.listening),
            Asked::Facts => Work::Open { what: What::File(path) },
            Asked::Decode { which } => Work::Decode { what: What::File(path), opens: Some(which) },
            Asked::Save => match self.opened.as_ref()? {
                Opened { radio, kind: Kind::Code { code, .. }, .. } => Work::Make { path, radio: *radio, code: *code },
                _ => return None,
            },
            Asked::Record { seconds } => Work::RecordTo { how: self.radio.recording, path, seconds },
            Asked::Edit { counter } => Work::Change { path, to: Counter::Is(counter) },
            Asked::Frequencies(Some(edit)) => Work::ChangeLists(edit),
            Asked::Frequencies(None) => Work::ReadLists,
        })
    }

    pub(crate) fn was_done(&mut self, asked: Asked, failure: Option<ProblemCode>) -> Step {
        let Some(code) = failure else {
            self.way.replace(Screen::Done(asked));
            return Change::Opened.into();
        };
        if let Some(step) = self.card_trouble(code) {
            return step;
        }
        let why = self.why.as_ref();
        let problem = match asked {
            Asked::Send { .. } if matches!(why, Some(Why::Barred(_))) => {
                self.way.replace(Screen::Refused);
                return Change::Opened.into();
            }
            Asked::Facts | Asked::Decode { .. } => return self.did_not_open(&What::File(self.path.clone()), code),
            Asked::Send { .. } => Problem::sending(why, code),
            Asked::Listen => Problem::radio(why),
            Asked::Record { .. } if why.is_some() => Problem::radio(why),
            Asked::Record { .. } | Asked::Save => Problem::file(words::NOT_SAVED, code),
            Asked::Edit { .. } | Asked::Frequencies(_) => Problem::file(words::NOTHING_CHANGED, code),
        };
        self.fail_instead(problem)
    }

    pub(crate) fn answer(&self, asked: Asked) -> JobFound<'_> {
        match asked {
            Asked::Send { .. } => JobFound::SignalSend(SignalSendResult { sent: self.sent }),
            Asked::Listen => JobFound::SubghzListen(SubghzListenResult { signal: self.signal() }),
            Asked::Facts => JobFound::SubghzFacts(SubghzFactsResult { signal: self.signal() }),
            Asked::Decode { .. } => {
                let count = self.rows.count(Of::Recording) as u32;
                JobFound::SubghzDecode(SubghzDecodeResult { count, signal: self.signal() })
            }
            Asked::Save => JobFound::SubghzSave,
            Asked::Record { .. } => JobFound::SubghzRecord(SubghzRecordResult {
                milliseconds: self.samples.tenths.saturating_mul(100),
                is_cut: self.samples.is_cut,
            }),
            Asked::Edit { .. } => JobFound::SubghzEdit,
            Asked::Frequencies(_) => {
                let lists = self.lists.as_ref();
                JobFound::SubghzFrequencies(SubghzFrequenciesResult {
                    mine: lists.map_or(&[], |lists| lists.all(List::Mine)),
                    hopping: lists.map_or(&[], |lists| lists.all(List::Hopping)),
                    has_ours: lists.is_none_or(|lists| lists.has_ours),
                })
            }
        }
    }

    fn signal(&self) -> Option<SubghzSignal<'_>> {
        let Opened { radio, kind, .. } = self.opened.as_ref()?;
        let modulation = Modulation::of(&radio.preset).map_or("", |modulation| modulation.key());
        let signal = SubghzSignal { frequency: radio.frequency, modulation, ..SubghzSignal::default() };
        Some(match kind {
            Kind::Recording { milliseconds, pulses } => {
                SubghzSignal { protocol: "RAW", milliseconds: *milliseconds, pulses: *pulses, ..signal }
            }
            Kind::Bits { bits, pulse } => SubghzSignal { protocol: "BinRAW", bits: *bits, pulse: *pulse, ..signal },
            Kind::Code { code, secret, .. } => {
                let remote = code.remote(secret);
                let counter = remote.and_then(|remote| remote.counter);
                let (pulse, maker) = match code.extra() {
                    Extra::Pace(pace) => (pace.pulse, ""),
                    Extra::Maker(Maker { name: Some(name), .. }) => (0, name.as_str()),
                    _ => (0, ""),
                };
                SubghzSignal {
                    protocol: code.protocol().name(),
                    bits: code.bits().into(),
                    key: &self.key,
                    pulse,
                    maker,
                    serial: remote.map_or(0, |remote| remote.serial as u32),
                    button: remote.map_or(0, |remote| remote.button.into()),
                    is_rolling: code.protocol().is_rolling(),
                    has_counter: counter.is_some(),
                    counter: counter.unwrap_or(0),
                    ..signal
                }
            }
        })
    }

    pub(crate) fn show_asked(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title();
        let name = match self.screen() {
            Screen::Asked(Asked::Listen | Asked::Frequencies(_))
            | Screen::Done(Asked::Listen | Asked::Frequencies(_)) => Name(sight.say(words::SIGNALS)),
            _ => Name(title.as_str()),
        };
        let message = |picture, heading, progress| Content::Message(Message { picture, heading, body: "", progress });
        let content = match self.screen() {
            Screen::Asked(asked) => match asked {
                Asked::Send { .. } => message(Picture::Emitting(Icon::Radio), sight.say(words::SENDING), None),
                Asked::Listen => message(Picture::Receiving(Icon::Radio), sight.say(LISTENING), None),
                Asked::Record { .. } => {
                    let progress = Some(Progress::Known(self.samples.percent));
                    message(Picture::Receiving(Icon::Sound), sight.say(RECORDING), progress)
                }
                Asked::Facts | Asked::Decode { .. } | Asked::Frequencies(None) => {
                    Content::Loading(sight.say(common::OPENING))
                }
                Asked::Save | Asked::Edit { .. } | Asked::Frequencies(Some(_)) => {
                    Content::Loading(sight.say(words::SAVING))
                }
            },
            Screen::Done(asked) => {
                let said = match asked {
                    Asked::Send { .. } => sight.say(words::SENT),
                    Asked::Listen => self.signal().map_or(sight.say(READ), |signal| signal.protocol),
                    Asked::Facts | Asked::Decode { .. } | Asked::Frequencies(None) => sight.say(READ),
                    Asked::Record { .. } => sight.say(RECORDED),
                    Asked::Save | Asked::Edit { .. } | Asked::Frequencies(Some(_)) => sight.say(words::SAVED),
                };
                message(Picture::Icon(Icon::Check), said, None)
            }
            _ => return,
        };
        let is_going_on = matches!(self.screen(), Screen::Asked(_));
        let back = is_going_on.then(|| sight.say(common::STOP));
        let id = match self.screen() {
            Screen::Asked(Asked::Send { .. }) => "sending",
            Screen::Done(Asked::Send { .. }) => "sent",
            Screen::Asked(_) => "asked",
            _ => "answered",
        };
        to.view(id, &View { back, ..View::new(name, content) });
    }
}

/// The remote that a program describes, as something that is open.
fn described(asked: &SubghzSave<'_>) -> Result<Opened, ProblemCode> {
    let protocol =
        Protocol::named(asked.protocol).filter(|protocol| protocol.can_be_saved()).ok_or(ProblemCode::Unsupported)?;
    let bits = u16::try_from(asked.bits).map_err(|_| ProblemCode::Invalid)?;
    let key = asked.key.iter().fold(0, |key, byte| key << 8 | u64::from(*byte));
    let extra = match protocol {
        Protocol::Princeton | Protocol::Smc5326 | Protocol::HoltekHt12x | Protocol::Legrand => {
            if asked.pulse == 0 {
                return Err(ProblemCode::Invalid);
            }
            Extra::Pace(Pace { pulse: asked.pulse, guard: None })
        }
        Protocol::KeeLoq | Protocol::StarLine => Extra::Maker(Maker::default()),
        // Their files say more than a key.
        Protocol::FaacSlh
        | Protocol::SecurityPlus2
        | Protocol::AlutechAt4n
        | Protocol::KingGatesStylo4k
        | Protocol::SomfyKeytis
        | Protocol::HormannBiSecur => return Err(ProblemCode::Unsupported),
        Protocol::NiceFlorS if bits == 72 => return Err(ProblemCode::Unsupported),
        _ => Extra::None,
    };
    let code = Code::new(protocol, bits, key).ok_or(ProblemCode::Invalid)?.with(extra);
    let frequency = Hertz::new(asked.frequency).ok_or(ProblemCode::Invalid)?.get();
    let modulation = match asked.modulation {
        "" => Modulation::Am650,
        name => Modulation::read(name).ok_or(ProblemCode::Invalid)?,
    };
    let radio = Tuned { frequency, preset: modulation.preset(), position: None };
    Ok(Opened { radio, kind: Kind::Code { code, secret: Secret::None, mode: 0 }, when: Stamp::EARLIEST })
}
