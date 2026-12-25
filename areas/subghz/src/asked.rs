// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation, what the display says meanwhile, and what the program gets.

use oxiflipper_design::{Content, Icon, Line, Message, Name, Picture, Progress, View};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SignalSendResult, SubghzDecodeResult, SubghzFactsResult,
    SubghzFindResult, SubghzFrequenciesResult, SubghzListenResult, SubghzPlace, SubghzRecordResult, SubghzRepeatResult,
    SubghzSave, SubghzSignal, SubghzStatusResult,
};
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::{Code, Extra, Maker, Pace, Protocol, Radio as Tuned, Secret, Selection, Strength};
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Step, options::Value as _, words::common};

use crate::{
    Counter, Hertz, How, Kind, List, ListEdit, Modulation, Of, Opened, Options, Place, Problem, Repeats, Screen,
    Sending, Sheet, Sky, Strongest, Subghz, What, WhenFull, Where, Which, Why, Work, finder, listen::long, words,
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
    Operation::SubghzFind,
    Operation::SubghzRepeat,
    Operation::SubghzStatus,
];

/// The longest recording that a program makes, in seconds.
const LONGEST: u32 = 600;
/// The longest search for a frequency, and the usual one.
const LONGEST_SEARCH: u32 = 120;
const SEARCH: u32 = 30;
/// How often a program lets the repeater send each signal.
const MOST_TIMES: u32 = 100;
/// So many seconds are enough for a GPS at each speed that it may have.
const LOOKS: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Asked {
    Send {
        times: u32,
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
    Find,
    Repeat,
    Status,
}

impl Subghz {
    pub(crate) fn begin_asked(request: &Request<'_>, options: &Options) -> Result<Self, ProblemCode> {
        let new = |asked, path| {
            let path = Line::whole(path).ok_or(ProblemCode::Invalid)?;
            Ok(Self { path, ..Self::new(Place::new(Screen::Asked(asked)), options) })
        };
        match request {
            Request::SignalSend(request) => {
                let which = Which::named(request.button).ok_or(ProblemCode::NotFound)?;
                Ok(Self { which, ..new(Asked::Send { times: request.times.max(1) }, request.path)? })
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
                area.radio.above = None;
                Ok(area)
            }
            Request::SubghzEdit(request) => new(Asked::Edit { counter: request.counter }, request.path),
            Request::SubghzFrequencies(request) => {
                let list = if request.is_for_hopping { List::Hopping } else { List::Mine };
                let hertz = |hertz| Hertz::new(hertz).map(Hertz::get).ok_or(ProblemCode::Invalid);
                let edit = match (request.add, request.remove, request.add_ours, request.remove_ours) {
                    (0, 0, false, false) => None,
                    (add, 0, false, false) => Some(ListEdit::Add(list, hertz(add)?)),
                    (0, remove, false, false) => Some(ListEdit::Remove(list, remove)),
                    (0, 0, is_on, is_off) if is_on != is_off => Some(ListEdit::Ours(is_on)),
                    _ => return Err(ProblemCode::Invalid),
                };
                new(Asked::Frequencies(edit), "")
            }
            Request::SubghzFind(request) => {
                let mut area = new(Asked::Find, "")?;
                let finding = &mut area.radio.finding;
                finding.seconds = Some(match request.seconds {
                    0 => SEARCH,
                    seconds if seconds <= LONGEST_SEARCH => seconds,
                    _ => return Err(ProblemCode::Invalid),
                });
                match request.weakest {
                    0 => {}
                    weakest @ 60..=97 => finding.above = Strength(-10 * weakest as i16),
                    _ => return Err(ProblemCode::Invalid),
                }
                Ok(area)
            }
            Request::SubghzRepeat(request) => {
                let mut area = new(Asked::Repeat, "")?;
                area.tune(request.frequency, request.modulation)?;
                area.radio.repeats_for = Some(request.seconds).filter(|seconds| *seconds != 0);
                match request.times {
                    0 => {}
                    times if times <= MOST_TIMES => area.radio.each = times,
                    _ => return Err(ProblemCode::Invalid),
                }
                Ok(area)
            }
            Request::SubghzStatus => {
                let mut area = new(Asked::Status, "")?;
                let watching = &mut area.radio.watching;
                (watching.looks_outside, watching.seconds) = (true, Some(LOOKS));
                Ok(area)
            }
            _ => Err(ProblemCode::Unsupported),
        }
    }

    /// Sets the radio for this one time, and leaves the settings of the person as they are.
    fn tune(&mut self, frequency: u32, modulation: &str) -> Result<(), ProblemCode> {
        let listening = &mut self.radio.listening;
        if frequency != 0 {
            listening.setting.frequency = Hertz::new(frequency).ok_or(ProblemCode::Invalid)?.get();
            listening.hop = None;
        }
        if !modulation.is_empty() {
            listening.setting.modulation = Modulation::read(modulation).ok_or(ProblemCode::Invalid)?;
        }
        Ok(())
    }

    pub(crate) fn asked_work(&self, asked: Asked) -> Option<Work> {
        let path = self.path.clone();
        Some(match asked {
            Asked::Send { times } => Work::Send(Sending {
                what: What::File(path),
                which: self.which,
                how: How::Times(times),
                moves: self.radio.moves,
                limits: self.radio.limits,
                antenna: self.radio.module.antenna(),
            }),
            Asked::Listen => Work::Listen(self.radio.listening),
            Asked::Facts => Work::Open { what: What::File(path) },
            Asked::Decode { which } => Work::Decode { what: What::File(path), opens: Some(which) },
            Asked::Save => match self.opened.as_ref()? {
                Opened { frequency, modulation: Some(modulation), kind: Kind::Code { code, .. }, .. } => {
                    let radio = Tuned { frequency: *frequency, preset: modulation.preset(), position: None };
                    Work::Make { path, radio, code: *code }
                }
                _ => return None,
            },
            Asked::Record { seconds } => Work::RecordTo { how: self.radio.recording(None), path, seconds },
            Asked::Edit { counter } => Work::Change { path, to: Counter::Is(counter) },
            Asked::Frequencies(Some(edit)) => Work::ChangeLists(edit),
            Asked::Frequencies(None) => Work::ReadLists,
            Asked::Find => Work::Find(self.radio.finding),
            Asked::Repeat => Work::Repeat(self.radio.repeating()),
            Asked::Status => Work::Watch(self.radio.watching),
        })
    }

    pub(crate) fn was_done(&mut self, asked: Asked, failure: Option<ProblemCode>) -> Step {
        let Some(code) = failure else {
            self.way.replace(Screen::Done(asked));
            return Change::Opened.into();
        };
        let why = self.why.as_ref();
        let problem = match asked {
            Asked::Send { .. } | Asked::Repeat if matches!(why, Some(Why::Barred(_))) => {
                self.way.replace(Screen::Refused);
                return Change::Opened.into();
            }
            Asked::Facts | Asked::Decode { .. } => return self.did_not_open(&What::File(self.path.clone()), code),
            Asked::Send { .. } => Problem::sending(why, code),
            Asked::Listen | Asked::Find | Asked::Repeat | Asked::Status => Problem::radio(why, code),
            Asked::Record { .. } if why.is_some() => Problem::radio(why, code),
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
                let lists = self.sheet.lists();
                JobFound::SubghzFrequencies(SubghzFrequenciesResult {
                    mine: lists.map_or(&[], |lists| lists.all(List::Mine)),
                    hopping: lists.map_or(&[], |lists| lists.all(List::Hopping)),
                    has_ours: lists.is_none_or(|lists| lists.has_ours),
                })
            }
            Asked::Find => JobFound::SubghzFind(match self.finder.now {
                Some(Strongest { hertz, strength }) => {
                    SubghzFindResult { frequency: hertz, strength: u32::from(strength.0.unsigned_abs() / 10) }
                }
                None => SubghzFindResult::default(),
            }),
            Asked::Repeat => JobFound::SubghzRepeat(SubghzRepeatResult { sent: self.sent }),
            Asked::Status => JobFound::SubghzStatus(self.status()),
        }
    }

    fn status(&self) -> SubghzStatusResult<'_> {
        let (gps_answers, satellites, time) = match &self.sky {
            Some(Sky::Speaks { satellites, time, .. }) => (true, satellites.unwrap_or(0), *time),
            _ => (false, 0, None),
        };
        let country = match &self.sheet {
            Sheet::Region(Some(region)) => str::from_utf8(&region.country).unwrap_or(""),
            _ => "",
        };
        SubghzStatusResult {
            module: self.radio.module.key(),
            has_module: self.has_module == Some(true),
            gps: self.radio.gps.key(),
            gps_answers,
            satellites: satellites.into(),
            place: self.here().map(as_place),
            has_time: time.is_some(),
            time: time.map_or(0, |time| {
                u32::from(time.hour) * 10_000 + u32::from(time.minute) * 100 + u32::from(time.second)
            }),
            country,
        }
    }

    fn signal(&self) -> Option<SubghzSignal<'_>> {
        let Opened { frequency, modulation, place, kind, .. } = self.opened.as_ref()?;
        let modulation = modulation.map_or("", |modulation| modulation.key());
        let place = place.map(as_place);
        let signal = SubghzSignal { frequency: *frequency, modulation, place, ..SubghzSignal::default() };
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
        if self.screen() == Screen::Asked(Asked::Repeat) {
            return self.show_repeating(to, sight);
        }
        // Some are about a file, and the others about the radio.
        let title = match self.title() {
            title if title.as_str().is_empty() => Line::of(sight.say(words::SIGNALS)),
            title => title,
        };
        let name = Name(title.as_str());
        let found = self.finder.now.map(|now| Line::from_format(format_args!("{} MHz", long(now.hertz).as_str())));
        let message = |picture, heading, progress| Content::Message(Message { picture, heading, body: "", progress });
        let content = match self.screen() {
            Screen::Asked(asked) => match asked {
                Asked::Send { .. } | Asked::Repeat => {
                    message(Picture::Emitting(Icon::Radio), sight.say(words::SENDING), None)
                }
                Asked::Listen => message(Picture::Receiving(Icon::Radio), sight.say(LISTENING), None),
                Asked::Find => message(Picture::Receiving(Icon::Globe), sight.say(finder::PRESS_CLOSE), None),
                Asked::Record { .. } => {
                    let progress = Some(Progress::Known(self.samples.percent));
                    message(Picture::Receiving(Icon::Sound), sight.say(RECORDING), progress)
                }
                Asked::Facts | Asked::Decode { .. } | Asked::Frequencies(None) | Asked::Status => {
                    Content::Loading(sight.say(words::OPENING))
                }
                Asked::Save | Asked::Edit { .. } | Asked::Frequencies(Some(_)) => {
                    Content::Loading(sight.say(words::SAVING))
                }
            },
            Screen::Done(asked) => {
                let said = match asked {
                    Asked::Send { .. } | Asked::Repeat => sight.say(words::SENT),
                    Asked::Listen => self.signal().map_or(sight.say(READ), |signal| signal.protocol),
                    Asked::Find => found.as_ref().map_or(sight.say(finder::NOTHING_YET), Line::as_str),
                    Asked::Facts | Asked::Decode { .. } | Asked::Frequencies(None) | Asked::Status => sight.say(READ),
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
            Screen::Done(Asked::Send { .. } | Asked::Repeat) => "sent",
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
    let kind = Kind::Code { code, secret: Secret::None, mode: 0 };
    Ok(Opened { frequency, modulation: Some(modulation), place: None, kind, when: Stamp::EARLIEST })
}

const fn as_place(place: Where) -> SubghzPlace {
    SubghzPlace {
        latitude: place.latitude.unsigned_abs(),
        is_south: place.latitude < 0,
        longitude: place.longitude.unsigned_abs(),
        is_west: place.longitude < 0,
    }
}
