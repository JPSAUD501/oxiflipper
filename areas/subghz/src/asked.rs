// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks for by the name of an operation, what the display says meanwhile, and what the program gets.

use core::num::NonZeroU32;

use oxiflipper_design::{Content, Icon, Line, Message, Name, Picture, Progress, View};
use oxiflipper_ports::Limits;
use oxiflipper_ports::codes::{
    Code, Extra, Maker, Name as KeyName, Pace, Protocol, Radio as Tuned, Selection, Strength,
};
use oxiflipper_ports::ears::weather::{Battery, Temperature};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SignalSendResult, SubghzBand, SubghzCreate, SubghzCreateResult,
    SubghzDecodeResult, SubghzEdit, SubghzEditResult, SubghzEncryptResult, SubghzFactsResult, SubghzFindResult,
    SubghzFound, SubghzFrequenciesResult, SubghzKeep, SubghzKeepResult, SubghzKindsResult, SubghzLesson,
    SubghzListenResult, SubghzMakerKinds, SubghzMakers, SubghzMissing, SubghzPage, SubghzPlace, SubghzRecordResult,
    SubghzRegionResult, SubghzRepeatResult, SubghzReport, SubghzSave, SubghzSend, SubghzSendResult, SubghzSignal,
    SubghzStatusResult, SubghzStepsResult, SubghzTemperature, SubghzTire, SubghzWeather,
};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Stays, Step, Wrong, options::Value as _, words::common};

use crate::{
    Brand, Celsius, Changes, Chosen, CounterMoves, ENDING, Given, Hertz, How, Kind, List, ListEdit, Meaning, Model,
    Modulation, Module, Numbers, Of, Opened, Options, Origin, Page, Place, Problem, Radio, Repeats, Report, Reports,
    Screen, Sheet, Sky, Strongest, Subghz, Way, What, WhenFull, Where, Which, Why, Work,
    finder::{self, Find},
    job::said_seed,
    lessons::{Course, Lesson},
    listen::long,
    part::{Cut, Group, any, has},
    say, words,
};

const LISTENING: Both = Both("Listening", "Ouvindo");
const RECORDING: Both = Both("Recording", "Gravando");
const RECORDED: Both = Both("Recorded", "Gravado");
const READ: Both = Both("Read", "Lido");
const NOTHING_HEARD: Both = Both("Nothing heard", "Nada ouvido");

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
    Operation::SubghzKinds,
    Operation::SubghzCreate,
    Operation::SubghzSteps,
    Operation::SubghzRegion,
    Operation::SubghzEncrypt,
    Operation::SubghzKeep,
    Operation::SubghzSend,
];

/// The longest recording that a program makes, in seconds.
const LONGEST: u32 = 600;
/// The longest search for a frequency, and the usual one.
const LONGEST_SEARCH: u32 = 120;
const SEARCH: u32 = 30;
const MOST_PRESSES: u32 = 20;
/// How often a program lets the repeater send each signal.
const MOST_TIMES: u32 = 100;
/// How often a program sends a code that no file has. It is as long as a person can hold a key.
const MOST_SENT: u32 = 200;
/// So many seconds are enough for a GPS at each speed that it may have.
const LOOKS: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
    /// What changes is in the sheet.
    Edit,
    /// Nothing only asks which there are.
    Frequencies(Option<ListEdit>),
    Find,
    Repeat,
    Status,
    /// Of this maker, or the makers.
    Kinds(Option<Brand>),
    /// Its numbers are in the sheet.
    Create {
        model: Model,
        is_numbered: bool,
    },
    Steps {
        /// See [`Course::way_named`]. None is the first one.
        way: Option<u8>,
    },
    Region,
    /// What to encrypt is in the sheet.
    Encrypt {
        is_numbered: bool,
    },
    /// What it takes it from is in the sheet when that is a recording, and else it listens.
    Keep {
        which: u8,
    },
    /// The code is what the area has open.
    Tell {
        times: u32,
    },
}

impl Subghz {
    pub(crate) fn begin_asked<C: Cut>(&mut self, request: &Request<'_>, options: &Options) -> Result<(), Wrong> {
        self.radio = Radio::of(options);
        let (asked, path) = match request {
            Request::SignalSend(request) if const { has::<C>(Group::ToSend) } => {
                self.which = crate::work::button(request.button).ok_or(ProblemCode::NotFound)?;
                let times = (!request.is_held).then(|| NonZeroU32::new(request.times).unwrap_or(NonZeroU32::MIN));
                (Asked::Send { times }, request.path)
            }
            Request::SubghzListen(request) if const { has::<C>(Group::ToHear) } => {
                self.listen_for_one(request.frequency, request.modulation, false, request.takes_sensors)?;
                (Asked::Listen, "")
            }
            Request::SubghzKeep(request) if const { has::<C>(Group::ToKeep) } && request.from.is_empty() => {
                if request.which != 0 {
                    return Err(Wrong::value("which"));
                }
                let SubghzKeep { frequency, modulation, takes_unknown, takes_sensors, .. } = *request;
                self.listen_for_one(frequency, modulation, takes_unknown, takes_sensors)?;
                (Asked::Keep { which: 0 }, request.path)
            }
            Request::SubghzKeep(request) if const { has::<C>(Group::ToTake) } && !request.from.is_empty() => {
                let SubghzKeep { frequency, modulation, takes_unknown, takes_sensors, .. } = *request;
                if frequency != 0 || !modulation.is_empty() || takes_unknown || takes_sensors {
                    return Err(Wrong::value("from"));
                }
                self.sheet = Sheet::Tape(Line::whole(request.from).ok_or(Wrong::too_long("from"))?);
                (Asked::Keep { which: u8::try_from(request.which).unwrap_or(u8::MAX) }, request.path)
            }
            Request::SubghzSend(request) if const { has::<C>(Group::ToSend) } => {
                if request.times > MOST_SENT {
                    return Err(Wrong::value("times"));
                }
                let SubghzSend { protocol, bits, key, frequency, modulation, pulse, times } = *request;
                let told = SubghzSave { path: "", protocol, bits, key, frequency, modulation, pulse };
                self.opened = Some(described(&told)?);
                // It is this code that was asked for.
                self.radio.moves = CounterMoves::By(0);
                (Asked::Tell { times: times.max(1) }, "")
            }
            Request::SubghzFacts(request) if const { has::<C>(Group::ToRead) } => (Asked::Facts, request.path),
            Request::SubghzDecode(request) if const { has::<C>(Group::ToDecode) } => {
                (Asked::Decode { which: u8::try_from(request.which).unwrap_or(u8::MAX) }, request.path)
            }
            Request::SubghzSave(request) if const { has::<C>(Group::ToSave) } => {
                self.opened = Some(described(request)?);
                (Asked::Save, request.path)
            }
            Request::SubghzRecord(request) if const { has::<C>(Group::ToRecord) } => {
                let seconds = request.seconds;
                if !(1..=LONGEST).contains(&seconds) {
                    return Err(Wrong::value("seconds"));
                }
                self.tune(request.frequency, request.modulation)?;
                self.radio.above = None;
                (Asked::Record { seconds }, request.path)
            }
            Request::SubghzEdit(request) if const { has::<C>(Group::ToEdit) } => {
                self.sheet = Sheet::Changes(changes(request)?);
                (Asked::Edit, request.path)
            }
            Request::SubghzFrequencies(request) if const { has::<C>(Group::ToList) } => {
                let list = if request.is_for_hopping { List::Hopping } else { List::Mine };
                let hertz = |hertz| Hertz::new(hertz).map(Hertz::get).ok_or(Wrong::value("add"));
                let edit = match (request.add, request.remove, request.add_ours, request.remove_ours) {
                    (0, 0, false, false) => None,
                    (add, 0, false, false) => Some(ListEdit::Add(list, hertz(add)?)),
                    (0, remove, false, false) => Some(ListEdit::Remove(list, remove)),
                    (0, 0, is_on, is_off) if is_on != is_off => Some(ListEdit::Ours(is_on)),
                    _ => return Err(Wrong::value("remove")),
                };
                (Asked::Frequencies(edit), "")
            }
            Request::SubghzFind(request) if const { has::<C>(Group::ToLook) } => {
                let finding = &mut self.radio.finding;
                finding.seconds = Some(match request.seconds {
                    0 => SEARCH,
                    seconds if seconds <= LONGEST_SEARCH => seconds,
                    _ => return Err(Wrong::value("seconds")),
                });
                finding.presses = match request.presses {
                    0 => 1,
                    presses if presses <= MOST_PRESSES => presses as u8,
                    _ => return Err(Wrong::value("presses")),
                };
                match request.weakest {
                    0 => {}
                    weakest @ 60..=97 => finding.above = Strength(-10 * weakest as i16),
                    _ => return Err(Wrong::value("weakest")),
                }
                (Asked::Find, "")
            }
            Request::SubghzRepeat(request) if const { has::<C>(Group::ToLook) } => {
                self.tune(request.frequency, request.modulation)?;
                self.radio.repeats_for = Some(request.seconds).filter(|seconds| *seconds != 0);
                match request.times {
                    0 => {}
                    times if times <= MOST_TIMES => self.radio.each = times,
                    _ => return Err(Wrong::value("times")),
                }
                (Asked::Repeat, "")
            }
            Request::SubghzStatus if const { has::<C>(Group::ToLook) } => {
                let watching = &mut self.radio.watching;
                (watching.looks_outside, watching.seconds) = (true, Some(LOOKS));
                (Asked::Status, "")
            }
            Request::SubghzKinds(request) if const { has::<C>(Group::ToTeach) } => {
                let brand = match request.maker {
                    "" => None,
                    name => Some(Brand::named(name).ok_or(ProblemCode::NotFound)?),
                };
                (Asked::Kinds(brand), "")
            }
            Request::SubghzCreate(request) if const { has::<C>(Group::ToMake) } => {
                let model = Model::named(request.maker, request.kind, request.frequency)?;
                let given = given(request);
                let has_name = request.path.strip_suffix(ENDING).is_some_and(|path| !path.ends_with('/'));
                if !has_name {
                    return Err(Wrong::value("path"));
                }
                if model.recipe().given(Numbers::default(), &given).is_none() {
                    return Err(ProblemCode::Invalid.into());
                }
                self.sheet = Sheet::New { given, free: None };
                (Asked::Create { model, is_numbered: request.is_numbered }, request.path)
            }
            Request::SubghzSteps(request) if const { has::<C>(Group::ToTeach) } => {
                let way = match request.way {
                    "" => None,
                    name => Some(Course::way_named(name).ok_or(Wrong::value("way"))?),
                };
                (Asked::Steps { way }, request.path)
            }
            Request::SubghzRegion if const { has::<C>(Group::ToLook) } => (Asked::Region, ""),
            Request::SubghzEncrypt(request) if const { has::<C>(Group::ToEncrypt) } => {
                let start = match request.iv {
                    [] => None,
                    all => Some(all.try_into().map_err(|_| Wrong::value("iv"))?),
                };
                let from = Line::whole(request.from).ok_or(Wrong::too_long("from"))?;
                self.sheet = Sheet::Plain { from, start, free: None };
                (Asked::Encrypt { is_numbered: request.is_numbered }, request.path)
            }
            _ => return Err(ProblemCode::Unsupported.into()),
        };
        self.path = Line::whole(path).ok_or(Wrong::too_long("path"))?;
        self.way = Way::new(Place::new(Screen::Asked(asked)));
        Ok(())
    }

    /// Listens until something comes, whatever the person set for their own list.
    fn listen_for_one(
        &mut self,
        frequency: u32,
        modulation: &str,
        takes_unknown: bool,
        takes_sensors: bool,
    ) -> Result<(), Wrong> {
        self.tune(frequency, modulation)?;
        let listening = &mut self.radio.listening;
        // What a person hides from a list would be a silence that a program cannot explain.
        listening.selection = Selection::ALL;
        listening.reports = if takes_sensors { Reports::ALL } else { Reports::NONE };
        listening.finds_unknown = takes_unknown;
        (listening.repeats, listening.when_full) = (Repeats::OneRow, WhenFull::RemoveOld);
        (listening.saves_all, listening.ends_with_first) = (false, true);
        Ok(())
    }

    /// Sets the radio for this one time, and leaves the settings of the person as they are.
    fn tune(&mut self, frequency: u32, modulation: &str) -> Result<(), Wrong> {
        let listening = &mut self.radio.listening;
        if frequency != 0 {
            listening.setting.frequency = Hertz::new(frequency).ok_or(Wrong::value("frequency"))?.get();
            listening.hop = None;
        }
        if !modulation.is_empty() {
            listening.setting.modulation = Chosen::read(modulation).ok_or(Wrong::value("modulation"))?;
        }
        Ok(())
    }

    pub(crate) fn asked_work<C: Cut>(&self, asked: Asked) -> Option<Work> {
        let path = self.path.clone();
        Some(match asked {
            Asked::Send { times } if const { has::<C>(Group::ToSend) } => {
                let how = times.map_or(How::Held, |times| How::Times(times.get()));
                Work::Send(self.sending(What::File(path), self.which, how))
            }
            Asked::Listen if const { has::<C>(Group::ToHear) } => Work::Listen(self.radio.listening),
            Asked::Facts if const { has::<C>(Group::ToRead) } => Work::Open { what: What::File(path) },
            Asked::Decode { which } if const { has::<C>(Group::ToDecode) } => {
                Work::Decode { what: What::File(path), opens: Some(which) }
            }
            Asked::Save if const { has::<C>(Group::ToSave) } => match self.opened.as_ref()? {
                Opened { frequency, modulation: Some(modulation), kind: Kind::Code { code, .. }, .. } => {
                    let radio = Tuned { frequency: *frequency, preset: modulation.preset(), position: None };
                    Work::Make { path, radio, code: *code }
                }
                _ => return None,
            },
            Asked::Keep { which } if const { any::<C>(&[Group::ToKeep, Group::ToTake]) } => {
                let from = match &self.sheet {
                    Sheet::Tape(path) => Origin::Recording { path: path.clone(), which },
                    _ => Origin::Air(self.radio.listening),
                };
                Work::Keep { path, from }
            }
            Asked::Tell { times } if const { has::<C>(Group::ToSend) } => match self.opened.as_ref()? {
                Opened { frequency, modulation: Some(modulation), kind: Kind::Code { code, .. }, .. } => {
                    let what = What::Told { frequency: *frequency, modulation: *modulation, code: *code };
                    Work::Send(self.sending(what, Which::Key(oxiflipper_ports::codes::Key::Ok), How::Times(times)))
                }
                _ => return None,
            },
            Asked::Record { seconds } if const { has::<C>(Group::ToRecord) } => {
                Work::RecordTo { how: self.radio.recording(None), path, seconds }
            }
            Asked::Edit if const { has::<C>(Group::ToEdit) } => match &self.sheet {
                Sheet::Changes(to) => Work::Change { path, to: *to },
                _ => return None,
            },
            Asked::Frequencies(Some(edit)) if const { has::<C>(Group::ToList) } => Work::ChangeLists(edit),
            Asked::Frequencies(None) if const { has::<C>(Group::ToList) } => Work::ReadLists,
            Asked::Find if const { has::<C>(Group::ToLook) } => Work::Find(self.radio.finding),
            Asked::Repeat if const { has::<C>(Group::ToLook) } => Work::Repeat(self.radio.repeating()),
            Asked::Status if const { has::<C>(Group::ToLook) } => Work::Watch(self.radio.watching),
            Asked::Kinds(brand) if const { has::<C>(Group::ToTeach) } => Work::LookForKeys(brand),
            Asked::Create { model, is_numbered } if const { has::<C>(Group::ToMake) } => match &self.sheet {
                Sheet::New { given, .. } => Work::Create { path, model, given: *given, is_numbered },
                _ => return None,
            },
            Asked::Steps { .. } if const { has::<C>(Group::ToTeach) } => Work::Open { what: What::File(path) },
            Asked::Region if const { has::<C>(Group::ToLook) } => Work::ReadRegion,
            Asked::Encrypt { is_numbered } if const { has::<C>(Group::ToEncrypt) } => match &self.sheet {
                Sheet::Plain { from, start, .. } => {
                    Work::Encrypt { path, from: from.clone(), start: *start, is_numbered }
                }
                _ => return None,
            },
            // Another part does it.
            _ => return None,
        })
    }

    pub(crate) fn was_done<C: Cut>(&mut self, asked: Asked, failure: Option<ProblemCode>) -> Step {
        let Some(code) = failure else {
            self.take_answer::<C>(asked);
            self.way.replace(Screen::Done(asked));
            return Change::Opened.into();
        };
        self.was_refused(asked, code)
    }

    pub(crate) fn was_refused(&mut self, asked: Asked, code: ProblemCode) -> Step {
        // It was to be made there, and is not.
        if let (
            Asked::Create { is_numbered: true, .. } | Asked::Encrypt { is_numbered: true },
            Sheet::New { free, .. } | Sheet::Plain { free, .. },
        ) = (asked, &mut self.sheet)
        {
            *free = None;
        }
        if let Some(step) = self.card_trouble(code) {
            return step;
        }
        let why = self.why.as_ref();
        let problem = match asked {
            Asked::Send { .. } | Asked::Tell { .. } | Asked::Repeat if matches!(why, Some(Why::Barred(_))) => {
                self.way.replace(Screen::Refused);
                return Change::Opened.into();
            }
            Asked::Facts | Asked::Decode { .. } | Asked::Steps { .. } => {
                return self.did_not_open(&What::File(self.path.clone()), code);
            }
            Asked::Send { .. } | Asked::Tell { .. } => Problem::sending(why, code),
            Asked::Listen | Asked::Find | Asked::Repeat | Asked::Status => Problem::radio(why, code),
            Asked::Record { .. } | Asked::Keep { .. } if why.is_some_and(|why| !matches!(why, Why::Fault(_))) => {
                Problem::radio(why, code)
            }
            Asked::Record { .. } | Asked::Keep { .. } | Asked::Save | Asked::Encrypt { .. } => {
                Problem::file(words::NOT_SAVED, code)
            }
            Asked::Create { .. } => Problem::making(words::NOT_SAVED, why, code),
            Asked::Edit => Problem::making(words::NOT_SAVED, why, code),
            Asked::Frequencies(_) => Problem::file(words::NOT_SAVED, code),
            Asked::Kinds(_) | Asked::Region => Problem::file(words::DOES_NOT_OPEN, code),
        };
        self.fail_instead(problem.told())
    }

    /// Puts what the screen does not have in one piece together, as the program gets it.
    fn take_answer<C: Cut>(&mut self, asked: Asked) {
        match (asked, &mut self.sheet) {
            (Asked::Create { .. }, Sheet::New { free, .. }) if const { has::<C>(Group::ToMake) } => {
                self.path = free.take().unwrap_or_else(|| self.path.clone());
                self.sheet = self.lesson(None);
            }
            (Asked::Encrypt { .. }, Sheet::Plain { free, .. }) if const { has::<C>(Group::ToEncrypt) } => {
                self.path = free.take().unwrap_or_else(|| self.path.clone());
            }
            (Asked::Steps { way }, _) if const { has::<C>(Group::ToTeach) } => self.sheet = self.lesson(way),
            (Asked::Find, _) if const { has::<C>(Group::ToLook) } => {
                // The time was up while somebody was still at it.
                let is_new = |now: &Strongest| self.finder.finds().next().is_none_or(|last| last.hertz != now.hertz);
                if self.finder.now.is_some_and(|now| is_new(&now)) {
                    self.finder.rest();
                }
                let told = |find: Find| SubghzFound {
                    frequency: find.hertz,
                    strength: u32::from(find.strength.0.unsigned_abs() / 10),
                    times: find.times.into(),
                };
                self.sheet = Sheet::Finds(self.finder.finds().map(told).collect());
            }
            (Asked::Region, Sheet::Region { region: Some(region), waits }) if const { has::<C>(Group::ToLook) } => {
                let bands = region.bands.iter().zip(waits).filter_map(|(band, minutes)| {
                    let band = (*band)?;
                    Some(SubghzBand {
                        from: band.from,
                        to: band.to,
                        power: band.power.into(),
                        duty: band.duty.into(),
                        minutes: (*minutes).into(),
                    })
                });
                self.sheet = Sheet::Bands { country: region.country, bands: bands.collect() };
            }
            _ => {}
        }
    }

    /// How a receiver learns the remote that is open.
    fn lesson(&self, way: Option<u8>) -> Sheet {
        let is_rolling =
            |opened: &&Opened| matches!(&opened.kind, Kind::Code { code, .. } if code.protocol().is_rolling());
        let course = self.opened.as_ref().filter(is_rolling).and_then(Opened::course);
        let lesson = course.and_then(|course| course.lesson(way.map_or("", Course::name_of_way)));
        Sheet::Lesson { course, lesson }
    }

    /// For which kinds the card has what is needed.
    pub(crate) fn found_known(&mut self, work: &Work, known: u8) -> Step {
        if let Work::LookForKeys(Some(brand)) = work {
            let missing = (0..brand.models().len() as u32).filter(|at| known & 1 << at == 0);
            self.sheet = Sheet::Missing(missing.map(|row| SubghzMissing { row }).collect());
        }
        Change::Stay.into()
    }

    /// When nothing was made because something has that name, a program gets the one that is free.
    pub(crate) fn answer_of_failed(&self) -> JobFound<'_> {
        match &self.sheet {
            Sheet::New { free: Some(path), .. } => {
                JobFound::SubghzCreate(SubghzCreateResult { path: path.as_str(), ..SubghzCreateResult::default() })
            }
            Sheet::Plain { free: Some(path), .. } => {
                JobFound::SubghzEncrypt(SubghzEncryptResult { path: path.as_str() })
            }
            _ => JobFound::Unknown,
        }
    }

    fn told_lesson(&self) -> Option<SubghzLesson<'_>> {
        match &self.sheet {
            Sheet::Lesson { course, lesson } => {
                Some(SubghzLesson { ways: course.map_or(&[], Course::told), steps: lesson.map_or(&[], Lesson::told) })
            }
            _ => None,
        }
    }

    pub(crate) fn answer<C: Cut>(&self, asked: Asked) -> JobFound<'_> {
        match asked {
            Asked::Send { .. } if const { has::<C>(Group::ToSend) } => {
                JobFound::SignalSend(SignalSendResult { sent: self.sent })
            }
            Asked::Tell { .. } if const { has::<C>(Group::ToSend) } => {
                JobFound::SubghzSend(SubghzSendResult { sent: self.sent })
            }
            Asked::Keep { .. } if const { any::<C>(&[Group::ToKeep, Group::ToTake]) } => {
                JobFound::SubghzKeep(SubghzKeepResult { signal: self.signal(), report: self.report() })
            }
            Asked::Listen if const { has::<C>(Group::ToHear) } => {
                JobFound::SubghzListen(SubghzListenResult { signal: self.signal(), report: self.report() })
            }
            Asked::Facts if const { has::<C>(Group::ToRead) } => {
                JobFound::SubghzFacts(SubghzFactsResult { signal: self.signal(), report: self.report() })
            }
            Asked::Decode { .. } if const { has::<C>(Group::ToDecode) } => {
                let count = self.rows.count(Of::Recording) as u32;
                JobFound::SubghzDecode(SubghzDecodeResult { count, signal: self.signal(), report: self.report() })
            }
            Asked::Save if const { has::<C>(Group::ToSave) } => JobFound::SubghzSave,
            Asked::Record { .. } if const { has::<C>(Group::ToRecord) } => JobFound::SubghzRecord(SubghzRecordResult {
                milliseconds: self.samples.tenths.saturating_mul(100),
                is_cut: self.samples.is_cut,
            }),
            Asked::Edit if const { has::<C>(Group::ToEdit) } => {
                JobFound::SubghzEdit(SubghzEditResult { signal: self.signal() })
            }
            Asked::Frequencies(_) if const { has::<C>(Group::ToList) } => {
                let lists = self.sheet.lists();
                JobFound::SubghzFrequencies(SubghzFrequenciesResult {
                    mine: lists.map_or(&[], |lists| lists.all(List::Mine)),
                    hopping: lists.map_or(&[], |lists| lists.all(List::Hopping)),
                    has_ours: lists.is_none_or(|lists| lists.has_ours),
                })
            }
            Asked::Find if const { has::<C>(Group::ToLook) } => {
                let found = if let Sheet::Finds(finds) = &self.sheet { finds.all() } else { &[] };
                let last = found.first();
                JobFound::SubghzFind(SubghzFindResult {
                    frequency: last.map_or(0, |last| last.frequency),
                    strength: last.map_or(0, |last| last.strength),
                    found,
                })
            }
            Asked::Repeat if const { has::<C>(Group::ToLook) } => {
                JobFound::SubghzRepeat(SubghzRepeatResult { sent: self.sent })
            }
            Asked::Status if const { has::<C>(Group::ToLook) } => JobFound::SubghzStatus(self.status()),
            Asked::Kinds(None) if const { has::<C>(Group::ToTeach) } => {
                JobFound::SubghzKinds(SubghzKindsResult::Makers(SubghzMakers { makers: Brand::TOLD }))
            }
            Asked::Kinds(Some(brand)) if const { has::<C>(Group::ToTeach) } => {
                let missing = if let Sheet::Missing(missing) = &self.sheet { missing.all() } else { &[] };
                let kinds = brand.told();
                JobFound::SubghzKinds(SubghzKindsResult::OfMaker(SubghzMakerKinds { kinds, missing }))
            }
            Asked::Create { .. } if const { has::<C>(Group::ToMake) } => {
                let (path, signal, lesson) = (self.path.as_str(), self.signal(), self.told_lesson());
                JobFound::SubghzCreate(SubghzCreateResult { path, signal, lesson })
            }
            Asked::Steps { .. } if const { has::<C>(Group::ToTeach) } => {
                JobFound::SubghzSteps(SubghzStepsResult { lesson: self.told_lesson() })
            }
            Asked::Region if const { has::<C>(Group::ToLook) } => {
                let (country, bands) = match &self.sheet {
                    Sheet::Bands { country, bands } => (str::from_utf8(country).unwrap_or(""), bands.all()),
                    _ => ("", &[][..]),
                };
                JobFound::SubghzRegion(SubghzRegionResult { country, limits: self.limits(), bands })
            }
            Asked::Encrypt { .. } if const { has::<C>(Group::ToEncrypt) } => {
                JobFound::SubghzEncrypt(SubghzEncryptResult { path: self.path.as_str() })
            }
            // Another part does it.
            _ => JobFound::Unknown,
        }
    }

    fn limits(&self) -> &'static str {
        match self.radio.limits {
            Limits::Region => "region",
            Limits::Beyond => "beyond",
            Limits::Wider => "wider",
        }
    }

    fn status(&self) -> SubghzStatusResult<'_> {
        let (gps_answers, satellites, time, gps_speed) = match &self.sky {
            Some(Sky::Speaks { satellites, time, speed, .. }) => (true, satellites.unwrap_or(0), *time, *speed),
            _ => (false, 0, None, 0),
        };
        let country = match &self.sheet {
            Sheet::Region { region: Some(region), .. } => str::from_utf8(&region.country).unwrap_or(""),
            _ => "",
        };
        SubghzStatusResult {
            module: self.radio.module.key(),
            has_module: self.has_module == Some(true),
            uses_module: self.has_module == Some(true) && self.radio.module != Module::Inside,
            gps: self.radio.gps.key(),
            gps_answers,
            satellites: satellites.into(),
            place: self.here().map(as_place),
            has_time: time.is_some(),
            time: time.map_or(0, |time| {
                u32::from(time.hour) * 10_000 + u32::from(time.minute) * 100 + u32::from(time.second)
            }),
            country,
            limits: self.limits(),
            gps_speed,
            has_maker_keys: self.tables.has_makers,
            has_nice_table: self.tables.has_nice,
            has_alutech_table: self.tables.has_alutech,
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
            Kind::Code { code, means, mode } => {
                let remote = means.remote;
                let counter = remote.and_then(|remote| remote.counter);
                let (pulse, maker, seed) = match code.extra() {
                    Extra::Pace(pace) => (pace.pulse, "", None),
                    Extra::Maker(Maker { name, seed }) => (0, name.as_ref().map_or("", |name| name.as_str()), *seed),
                    Extra::Seed(seed) => (0, "", *seed),
                    _ => (0, "", None),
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
                    mode: *mode,
                    seed: seed.or_else(|| said_seed(code, means).map(|seed| seed.get())),
                    ..signal
                }
            }
            Kind::Report(report) => {
                let (bits, key) = match report {
                    Report::Weather(reading) => (reading.bits.into(), &self.key[..]),
                    Report::Tire(tire) => (tire.sensor.bits().into(), &self.key[..]),
                    Report::Page(_) => (0, &[][..]),
                };
                SubghzSignal { protocol: report.kind(), bits, key, ..signal }
            }
        })
    }

    /// What it says, when it is no remote.
    fn report(&self) -> SubghzReport<'_> {
        let Some(Opened { kind: Kind::Report(report), .. }) = &self.opened else { return SubghzReport::Unknown };
        match report {
            Report::Weather(reading) => {
                let wind = reading.wind();
                SubghzReport::Weather(SubghzWeather {
                    temperature: reading.temperature.map(as_temperature),
                    humidity: reading.humidity.map(u32::from),
                    channel: reading.channel.map(u32::from),
                    has_low_battery: reading.battery == Some(Battery::Low),
                    is_pressed: reading.is_pressed == Some(true),
                    id: reading.id,
                    wind: wind.map(|wind| wind.speed),
                    wind_from: wind.and_then(|wind| wind.direction).map(u32::from),
                    is_wrong: reading.checksum() == Some(false),
                })
            }
            Report::Tire(tire) => SubghzReport::Tire(SubghzTire {
                pressure: tire.pressure().pascals(),
                temperature: Some(as_temperature(tire.temperature())),
                id: tire.id(),
            }),
            Report::Page(Page { call, text, is_damaged }) => SubghzReport::Page(SubghzPage {
                address: call.address,
                speed: call.speed.bits_per_second(),
                function: say::function(call.function),
                text: text.as_str(),
                is_cut: call.is_cut,
                is_damaged: *is_damaged,
            }),
        }
    }

    pub(crate) fn show_asked<C: Cut>(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if const { has::<C>(Group::ToLook) } && self.screen() == Screen::Asked(Asked::Repeat) {
            return self.show_repeating(to, sight);
        }
        // Some are about a file, and the others about the radio.
        let title = match self.title() {
            title if title.as_str().is_empty() => Line::of(sight.say(words::SIGNALS)),
            title => title,
        };
        let name = Name(title.as_str());
        let found = self.finder.finds().next();
        let found = found.map(|find| Line::from_format(format_args!("{} MHz", long(find.hertz).as_str())));
        let message = |picture, heading, progress| Content::Message(Message { picture, heading, body: "", progress });
        let content = match self.screen() {
            Screen::Asked(asked) => match asked {
                Asked::Send { .. } | Asked::Tell { .. } | Asked::Repeat => {
                    message(Picture::Emitting(Icon::Radio), sight.say(words::SENDING), None)
                }
                Asked::Keep { .. } if matches!(self.sheet, Sheet::Tape(_)) => {
                    Content::Loading(sight.say(common::OPENING))
                }
                Asked::Listen | Asked::Keep { .. } => {
                    message(Picture::Receiving(Icon::Radio), sight.say(LISTENING), None)
                }
                Asked::Find => message(Picture::Receiving(Icon::Globe), sight.say(finder::PRESS_CLOSE), None),
                Asked::Record { .. } => {
                    let progress = Some(Progress::Known(self.samples.percent));
                    message(Picture::Receiving(Icon::Sound), sight.say(RECORDING), progress)
                }
                Asked::Facts
                | Asked::Decode { .. }
                | Asked::Frequencies(None)
                | Asked::Status
                | Asked::Kinds(_)
                | Asked::Steps { .. }
                | Asked::Region => Content::Loading(sight.say(common::OPENING)),
                Asked::Save
                | Asked::Edit
                | Asked::Frequencies(Some(_))
                | Asked::Create { .. }
                | Asked::Encrypt { .. } => Content::Loading(sight.say(words::SAVING)),
            },
            Screen::Done(asked) => {
                let said = match asked {
                    Asked::Send { .. } | Asked::Tell { .. } | Asked::Repeat => sight.say(words::SENT),
                    Asked::Listen => self.signal().map_or(sight.say(READ), |signal| signal.protocol),
                    Asked::Find => found.as_ref().map_or(sight.say(NOTHING_HEARD), Line::as_str),
                    Asked::Facts
                    | Asked::Decode { .. }
                    | Asked::Frequencies(None)
                    | Asked::Status
                    | Asked::Kinds(_)
                    | Asked::Steps { .. }
                    | Asked::Region => sight.say(READ),
                    Asked::Record { .. } => sight.say(RECORDED),
                    Asked::Save
                    | Asked::Keep { .. }
                    | Asked::Edit
                    | Asked::Frequencies(Some(_))
                    | Asked::Create { .. }
                    | Asked::Encrypt { .. } => sight.say(words::SAVED),
                };
                let is_nothing = asked == Asked::Find && found.is_none();
                message(Picture::Icon(if is_nothing { Icon::Info } else { Icon::Check }), said, None)
            }
            _ => return,
        };
        let is_going_on = matches!(self.screen(), Screen::Asked(_));
        let back = is_going_on.then(|| sight.say(common::STOP));
        let id = match self.screen() {
            Screen::Asked(Asked::Send { .. } | Asked::Tell { .. }) => "sending",
            Screen::Done(Asked::Send { .. } | Asked::Tell { .. } | Asked::Repeat) => "sent",
            Screen::Asked(_) => "asked",
            _ => "answered",
        };
        to.view(id, &View { back, ..View::new(name, content) });
    }
}

/// What a program wants to change, which is at least one thing.
fn changes(asked: &SubghzEdit<'_>) -> Result<Changes, Wrong> {
    let button = asked.button_code.map(u8::try_from).transpose().map_err(|_| Wrong::value("button_code"))?;
    let maker = match asked.maker {
        "" => None,
        name => Some(KeyName::new(name).ok_or(Wrong::value("maker"))?),
    };
    let frequency = match asked.frequency {
        0 => None,
        hertz => Some(Hertz::new(hertz).ok_or(Wrong::value("frequency"))?.get()),
    };
    let SubghzEdit { counter, mode, serial, seed, .. } = *asked;
    let changes = Changes { counter, mode, button, serial, seed, maker, frequency };
    if changes == Changes::default() { Err(ProblemCode::Invalid.into()) } else { Ok(changes) }
}

fn given(asked: &SubghzCreate<'_>) -> Given {
    let SubghzCreate { serial, button_code: button, counter, seed, code, .. } = *asked;
    let code = (!code.is_empty()).then(|| number(code));
    Given { code, serial, button, counter, seed }
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |number, byte| number << 8 | u64::from(*byte))
}

/// The remote that a program describes, as something that is open.
fn described(asked: &SubghzSave<'_>) -> Result<Opened, Wrong> {
    let protocol =
        Protocol::named(asked.protocol).filter(|protocol| protocol.can_be_saved()).ok_or(ProblemCode::Unsupported)?;
    let bits = u16::try_from(asked.bits).map_err(|_| Wrong::value("bits"))?;
    let key = number(asked.key);
    let extra = match protocol {
        Protocol::Princeton | Protocol::Smc5326 | Protocol::HoltekHt12x | Protocol::Legrand => {
            if asked.pulse == 0 {
                return Err(Wrong::value("pulse"));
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
        | Protocol::HormannBiSecur => return Err(ProblemCode::Unsupported.into()),
        Protocol::NiceFlorS if bits == 72 => return Err(ProblemCode::Unsupported.into()),
        _ => Extra::None,
    };
    let code = Code::new(protocol, bits, key).ok_or_else(|| {
        // Every kind has a key of nothing but zeros, when so many bits are right.
        Wrong::value(if Code::new(protocol, bits, 0).is_none() { "bits" } else { "key" })
    });
    let code = code?.with(extra);
    let frequency = Hertz::new(asked.frequency).ok_or(Wrong::value("frequency"))?.get();
    let modulation = match asked.modulation {
        "" => Modulation::Am650,
        name => Modulation::read(name).ok_or(Wrong::value("modulation"))?,
    };
    let kind = Kind::Code { code, means: Meaning::default(), mode: 0 };
    Ok(Opened { frequency, modulation: Some(modulation), place: None, kind, when: Stamp::EARLIEST })
}

fn as_temperature(temperature: Temperature) -> SubghzTemperature {
    SubghzTemperature { celsius: Celsius::of(temperature).hundredths().into() }
}

const fn as_place(place: Where) -> SubghzPlace {
    SubghzPlace {
        latitude: place.latitude.unsigned_abs(),
        is_south: place.latitude < 0,
        longitude: place.longitude.unsigned_abs(),
        is_west: place.longitude < 0,
    }
}
