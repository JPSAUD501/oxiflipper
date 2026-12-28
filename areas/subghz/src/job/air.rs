// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Place, Writer};
use oxiflipper_ports::codes::{
    BinRaw, BinRawFinder, Cipher, Code, Codes, Gate, Hopper, Key, Needs, Player, Preset, Press, Radio as Tuned,
    Recorder, Recording as Tape, SILENCE, Saying, Selection, Settings, SettingsReader, Signal, Strength,
};
use oxiflipper_ports::{
    Antenna, Clock, Files, Gps, Heard, Listening as Ears, Meter, Permit, Radio, Saving, Sender, Stop, Tuning, Unsent,
    Untuned, Used, ears,
};
use oxiflipper_signal::{Carrier, Encoder, Level, Pulse, Repeat, Source};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::NewNames;

use super::sky::Watcher;
use super::{AUTOSAVE, Trouble, card, log, path_of, place, read, report, secret, teach, update};
use crate::edit::can_count;
use crate::{
    Found, Hearing, Held, How, Kept, Listening, Modulation, Moment, Of, Origin, Recording, Repeats, Report, Reports,
    Sending, Setting, What, WhenFull, Where, Which, Work, heard::Rows, report::Senses, words,
};

/// How often the radio is asked how loud it is, in milliseconds.
pub const TENTH: u64 = 100;
/// The most that one press sends the same.
const LONGEST_PRESS: u32 = 200;
/// How many frequencies it goes through when it goes from one to the next.
pub const HOPS: usize = 32;
/// How many pulses of a signal that nobody knows are looked at.
pub const LONGEST_UNKNOWN: usize = 512;

/// One frequency, for as long as somebody listens there.
pub struct There<'r> {
    ears: Ears<'r>,
    meter: &'r mut dyn Meter,
    /// The last that the meter said.
    loudness: Strength,
    /// What is wrong when the radio does not answer any more.
    pub gone: Untuned,
    clock: &'r dyn Clock,
    /// When to ask how loud it is.
    next: u64,
    pub pulses: [Pulse; 32],
    /// Which of the pulses nobody looked at yet.
    left: Range<usize>,
}

pub enum News {
    /// So many, at the start of the pulses.
    Pulses(usize),
    Silence,
    Lost,
    Loud(Strength),
    /// The radio does not answer any more.
    Gone,
}

impl<'r> There<'r> {
    pub fn new(radio: &'r mut dyn Radio, clock: &'r dyn Clock, used: Used) -> Self {
        let (ear, meter) = radio.listen();
        Self {
            ears: Ears::new(ear, SILENCE),
            meter,
            loudness: Strength(i16::MIN),
            gone: if used == Used::Outside { Untuned::NoModule } else { Untuned::NoRadio },
            clock,
            // Not at once, because the radio has to settle, and one that hops would never wait for anything.
            next: clock.now().saturating_add(TENTH),
            pulses: [Pulse::low(0); 32],
            left: 0..0,
        }
    }

    pub async fn news(&mut self) -> News {
        let left = self.next.saturating_sub(self.clock.now());
        if left > 0
            && let Some(heard) = self.clock.within(left, || self.ears.hear(&mut self.pulses)).await
        {
            return match heard {
                Heard::Pulses(count) => News::Pulses(count),
                Heard::Silence => News::Silence,
                Heard::Lost => News::Lost,
            };
        }
        self.next = self.clock.now().saturating_add(TENTH);
        self.strength().map_or(News::Gone, News::Loud)
    }

    pub fn strength(&mut self) -> Option<Strength> {
        self.loudness = Strength(self.meter.strength()?);
        Some(self.loudness)
    }

    /// How loud it is, or was when somebody could still say it.
    pub fn loudness(&mut self) -> Strength {
        self.strength().unwrap_or(self.loudness)
    }
}

pub fn tune(radio: &mut dyn Radio, setting: &Setting, preset: &Preset, hertz: u32) -> Result<Used, Untuned> {
    let registers = preset.registers().bytes();
    radio.tune(&Tuning { hertz, registers, from: setting.antenna, has_sound: setting.has_sound })
}

/// The radio of one work, and which one the person was told that it is.
pub struct Tuner<'a> {
    setting: &'a Setting,
    preset: Preset,
    /// As a [`Moment`] has it.
    pub modulation: Option<Modulation>,
    tell: &'a Tell<'a, Found>,
    is_outside: bool,
}

impl<'a> Tuner<'a> {
    pub async fn new(
        setting: &'a Setting,
        files: &mut Files<'_>,
        held: &mut Held,
        tell: &'a Tell<'a, Found>,
    ) -> Result<Self, Trouble> {
        let preset = card::preset_of(&setting.modulation, files).await?;
        let modulation = hold(&preset, files, held, tell).await;
        Ok(Self { setting, preset, modulation, tell, is_outside: false })
    }

    pub async fn go(&mut self, radio: &mut dyn Radio, hertz: u32) -> Result<Used, Untuned> {
        let used = tune(radio, self.setting, &self.preset, hertz)?;
        let is_outside = used == Used::Outside;
        if is_outside != self.is_outside {
            self.is_outside = is_outside;
            self.tell.fact(if is_outside { Found::IsOutside } else { Found::IsInside }).await;
        }
        Ok(used)
    }
}

/// The modulation of what is heard with this from now on, for a [`Moment`].
async fn hold(preset: &Preset, files: &mut Files<'_>, held: &mut Held, tell: &Tell<'_, Found>) -> Option<Modulation> {
    while let Some(gone) = held.make_room(preset) {
        tell.fact(Found::Forgotten(gone)).await;
        let _ = log::forget(files, held, gone).await;
    }
    held.tune(preset)
}

/// What makes signals out of the pulses, and says which frequency is next.
pub struct Catcher<'p> {
    pub frequency: u32,
    /// Of the last signal that nobody knows.
    pub bits: BinRaw,
    hearing: Hearing,
    senses: Senses<'p>,
    finder: BinRawFinder<'p>,
    finds_unknown: bool,
    hops: [u32; HOPS],
    hopper: Option<Hopper>,
}

/// What came.
#[allow(clippy::large_enum_variant, reason = "it is looked at at once, and there is no heap to put a text in")]
pub enum Caught {
    Code(Code),
    Report(Report),
    /// They are in [`Catcher::bits`].
    Bits,
    /// The radio has to be tuned once more, because it is another frequency now or the one outside is gone.
    Elsewhere,
    /// Said ten times each second.
    Nothing,
}

impl<'p> Catcher<'p> {
    pub fn new(
        codes: &mut dyn Codes,
        frequency: u32,
        selection: Selection,
        senses: Senses<'p>,
        finds_unknown: bool,
        pulses: &'p mut [Pulse],
    ) -> Self {
        Self {
            frequency,
            bits: BinRaw::EMPTY,
            hearing: Hearing::new(codes, selection),
            senses,
            finder: BinRawFinder::new(pulses),
            finds_unknown,
            hops: [0; HOPS],
            hopper: None,
        }
    }

    /// Goes through the frequencies of the person, those of them that `is_for_this` takes. With less than two there is
    /// nowhere to go.
    pub async fn hop(&mut self, over: Strength, files: &mut Files<'_>, is_for_this: impl Fn(u32) -> bool) {
        let settings = read_settings(files).await;
        let all = settings.hopping().filter(|frequency| is_for_this(*frequency));
        let count = self.hops.iter_mut().zip(all).map(|(place, frequency)| *place = frequency).count();
        if count > 0 {
            self.frequency = self.hops[0];
        }
        self.hopper = (count > 1).then(|| Hopper::new(count, over));
    }

    pub fn reset(&mut self, codes: &mut dyn Codes) {
        self.hearing.reset(codes);
        self.senses.reset();
        self.finder.reset();
    }

    pub async fn next(&mut self, codes: &mut dyn Codes, there: &mut There<'_>) -> Caught {
        loop {
            for at in there.left.by_ref() {
                let (pulse, now) = (there.pulses[at], there.clock.now());
                self.finder.feed(pulse);
                let (code, report) = (self.hearing.hear(codes, pulse, now), self.senses.hear(pulse, now));
                if let Some(caught) = self.know(code, report) {
                    return caught;
                }
            }
            match there.news().await {
                News::Pulses(count) => there.left = 0..count,
                News::Silence => {
                    let now = there.clock.now();
                    let (code, report) = (self.hearing.silence(codes, now), self.senses.silence(now));
                    if let Some(caught) = self.know(code, report) {
                        return caught;
                    }
                }
                News::Lost => self.reset(codes),
                News::Gone => {
                    there.clock.sleep(TENTH).await;
                    return Caught::Elsewhere;
                }
                News::Loud(strength) => {
                    if self.finds_unknown && self.finder.hear(strength, &mut self.bits) {
                        return Caught::Bits;
                    }
                    let Some(at) = self.hopper.as_mut().and_then(|hopper| hopper.next(strength)) else {
                        return Caught::Nothing;
                    };
                    self.frequency = self.hops[at];
                    return Caught::Elsewhere;
                }
            }
        }
    }

    /// What is known, so its bits say nothing new. Something that is both is the remote, because more tells that one from
    /// noise.
    fn know(&mut self, code: Option<Code>, report: Option<Report>) -> Option<Caught> {
        let caught = code.map(Caught::Code).or(report.map(Caught::Report))?;
        self.finder.reset();
        Some(caught)
    }
}

/// Finds a place for a code and tells it. None when there is no room for it, and else where it is and whether it was
/// there already.
pub async fn keep(
    codes: &dyn Codes,
    code: &Code,
    moment: &Moment,
    repeats: Repeats,
    when_full: WhenFull,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Option<(u8, bool)> {
    let mut news = [None, None];
    let mut places = news.iter_mut();
    let at = held.keep(codes, code, moment, repeats, when_full, &mut |found| {
        if let Some(place) = places.next() {
            *place = Some(found);
        }
    });
    let mut is_again = false;
    for found in news.into_iter().flatten() {
        if let Found::Heard(heard) = &found {
            is_again = heard.is_again;
        }
        tell.fact(found).await;
    }
    Some((at?, is_again))
}

/// Gives the place of the first one when it is over with it.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
pub async fn listen(
    how: &Listening,
    names: NewNames,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    gps: &mut dyn Gps,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn ears::Ears,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<u8>, Trouble> {
    if how.repeats == Repeats::OneRow {
        for into in 0..Rows::MOST as u8 {
            while let Some(gone) = held.join(codes, into) {
                tell.fact(Found::Joined { into, gone, times: held.times(into) }).await;
                let _ = log::join(files, held, into, gone).await;
            }
        }
    }
    let mut tuner = Tuner::new(&how.setting, files, held, tell).await?;
    let mut pulses = [Pulse::low(0); LONGEST_UNKNOWN];
    let senses = Senses::new(ears, &tuner.preset, how.reports);
    let mut catcher = Catcher::new(codes, how.setting.frequency, how.selection, senses, how.finds_unknown, &mut pulses);
    if let Some(over) = how.hop {
        catcher.hop(over, files, |_| true).await;
    }
    let mut watcher = how.gps.map(|on| Watcher::new(gps, on, held.gps_speed, clock.now()));
    loop {
        let used = tuner.go(radio, catcher.frequency).await?;
        let mut there = There::new(radio, clock, used);
        loop {
            let caught = catcher.next(codes, &mut there).await;
            let now = clock.now();
            if let Some(watcher) = &mut watcher
                && let Some(sky) = watcher.look(now)
            {
                held.gps_speed = watcher.speed(now).or(held.gps_speed);
                tell.fact(Found::Sky(sky)).await;
            }
            let moment = Moment {
                frequency: catcher.frequency,
                modulation: tuner.modulation,
                strength: there.loudness(),
                when: clock.date(),
                place: watcher.as_ref().and_then(|watcher| watcher.place(now)),
                of: Of::Air,
            };
            let (at, is_again) = match caught {
                Caught::Nothing => continue,
                Caught::Elsewhere => break,
                Caught::Bits => {
                    held.bits().clone_from(&catcher.bits);
                    match keep_bits(codes, &moment, how.when_full, files, held, tell).await {
                        Some(at) => (at, false),
                        None => return Ok(None),
                    }
                }
                Caught::Report(report) => {
                    if how.when_full == WhenFull::RemoveOld {
                        report::make_room(&report, how.repeats, Of::Air, files, held, tell).await;
                    }
                    match report::keep(codes, report, &moment, how.repeats, how.when_full, held, tell).await {
                        Some(kept) => kept,
                        None => return Ok(None),
                    }
                }
                Caught::Code(mut code) => {
                    if code.protocol().needs() == Needs::Maker {
                        code = secret(files, cipher, codes, code).await.0;
                    }
                    match keep(codes, &code, &moment, how.repeats, how.when_full, held, tell).await {
                        Some(kept) => kept,
                        None => return Ok(None),
                    }
                }
            };
            if how.ends_with_first {
                card::open(&What::Heard(at), files, cipher, codes, held, tell).await?;
                return Ok(Some(at));
            }
            let name =
                if how.saves_all && !is_again { Some(autosave(at, names, files, clock, held).await?) } else { None };
            let name = name.as_ref().map(Line::as_str);
            // Without a card the list is still here, and only lost with the area.
            let _ = log::keep(files, held, at, Some(moment.strength), name).await;
            if is_again || held.is_saved(at) {
                continue;
            }
            let known = match held.get(at) {
                Some((Kept::Code(code), ..)) => card::known(&code, files, codes).await,
                _ => None,
            };
            if let Some(name) = known {
                held.saved(at);
                let _ = log::keep(files, held, at, None, Some(name.as_str())).await;
                tell.fact(Found::Named { at, name }).await;
            }
        }
        drop(there);
        catcher.reset(codes);
    }
}

/// The same as [`keep`], for bits that no protocol knows.
pub async fn keep_bits(
    codes: &dyn Codes,
    moment: &Moment,
    when_full: WhenFull,
    files: &mut Files<'_>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Option<u8> {
    let mut news = [None, None, None];
    let mut places = news.iter_mut();
    held.keep_bits(codes, moment, when_full, &mut |found| {
        if let Some(place) = places.next() {
            *place = Some(found);
        }
    });
    let mut at = None;
    for found in news.into_iter().flatten() {
        match &found {
            Found::Heard(heard) => at = Some(heard.at),
            Found::Forgotten(at) => {
                let _ = log::forget(files, held, *at).await;
            }
            _ => {}
        }
        tell.fact(found).await;
    }
    at
}

/// Saves what was heard, and gives the name that it got. Nobody looked at it, so the name says which protocol it is.
async fn autosave(
    at: u8,
    names: NewNames,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    held: &mut Held,
) -> Result<Line, Trouble> {
    let (kept, radio, when) = held.get(at).ok_or(Trouble::Gone)?;
    let word = match &kept {
        Kept::Code(code) => code.protocol().name(),
        Kept::Bits(_) => "BinRAW",
        Kept::Report { report, .. } => report.kind(),
    };
    let name = card::free(files, AUTOSAVE, names.name(word, when, clock.now()).as_str()).await?;
    let file = card::file_of(name.as_str());
    let saving = card::write(files, AUTOSAVE.path(file.as_str())?, &kept, &radio).await?;
    saving.finish().await?;
    held.saved(at);
    Ok(name)
}

/// The frequencies of the person. A file that cannot be read is as none.
pub async fn read_settings(files: &mut Files<'_>) -> Settings<HOPS, 0> {
    let mut settings = Settings::new();
    let mut reader = SettingsReader::default();
    if let Ok(path) = place(card::LISTS)
        && let Ok(mut file) = files.open(path).await
    {
        let _: Result<ControlFlow<()>, _> = files
            .read_text(&mut file, Place::START, |part| {
                // What is wrong is only about one line, and the page of the lists shows what is there.
                let _ = reader.read(&part, &mut settings);
                ControlFlow::Continue(())
            })
            .await;
    }
    settings
}

/// A recording on its way to the card.
struct Draft<'p> {
    path: &'p str,
    /// How long it goes on, when nobody is there to stop it.
    seconds: Option<u32>,
    file: File,
    size: u64,
    /// What did not go to the card yet.
    text: [u8; 512],
    filled: usize,
    recorder: Recorder,
    /// How long all of it is, in microseconds.
    length: u64,
    is_new: bool,
}

impl<'p> Draft<'p> {
    /// The one that is there, to go on with it. None when it is not there any more.
    async fn go_on(path: &'p str, tenths: u32, files: &mut Files<'_>) -> Result<Option<Self>, Trouble> {
        let file = match files.open(place(path)?).await {
            Ok(file) => file,
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        Ok(Some(Self {
            path,
            seconds: None,
            size: file.size(),
            file,
            text: [0; 512],
            filled: 0,
            recorder: Recorder::default(),
            length: u64::from(tenths) * 100_000,
            is_new: false,
        }))
    }

    async fn begin(
        path: &'p str,
        seconds: Option<u32>,
        radio: &Tuned,
        names: NewNames,
        files: &mut Files<'_>,
        clock: &dyn Clock,
    ) -> Result<Self, Trouble> {
        // One that nobody gave a name is not lost.
        if path == crate::DRAFT
            && let Ok(old) = files.stat(place(path)?).await
        {
            files.make_folder(AUTOSAVE.itself()).await.or_else(|error| match error {
                Error::Exists => Ok(()),
                error => Err(error),
            })?;
            let name = names.name(words::RECORDING.of(names.language()), old.modified, clock.now());
            let name = card::free(files, AUTOSAVE, name.as_str()).await?;
            files.rename(place(path)?, AUTOSAVE.path(card::file_of(name.as_str()).as_str())?).await?;
        }
        let new = card::is_free(path, files).await?;
        let file = files.create(new).await?;
        let recorder = Recorder::default();
        let mut draft =
            Self { path, seconds, file, size: 0, text: [0; 512], filled: 0, recorder, length: 0, is_new: true };
        let mut writer = Writer::new(radio.recording_lines());
        loop {
            draft.filled = writer.fill(&mut draft.text);
            let is_over = draft.filled < draft.text.len();
            draft.flush(files).await?;
            if is_over {
                return Ok(draft);
            }
        }
    }

    /// In tenths of a second, and at least one of them when there is anything.
    fn tenths(&self) -> u32 {
        let tenths = u32::try_from(self.length / 100_000).unwrap_or(u32::MAX);
        tenths.max(u32::from(self.recorder.count() > 0))
    }

    async fn feed(&mut self, pulse: Pulse, files: &mut Files<'_>) -> Result<(), Error> {
        if self.length > 0 || pulse.level() == Level::High {
            self.length += u64::from(pulse.length());
        }
        let text = self.recorder.feed(pulse);
        self.write(&text, files).await
    }

    async fn write(&mut self, text: &[u8], files: &mut Files<'_>) -> Result<(), Error> {
        if self.filled + text.len() > self.text.len() {
            self.flush(files).await?;
        }
        if let Some(room) = self.text.get_mut(self.filled..self.filled + text.len()) {
            room.copy_from_slice(text);
            self.filled += text.len();
        }
        Ok(())
    }

    /// When this is dropped halfway, the next one writes the same again in the same place.
    async fn flush(&mut self, files: &mut Files<'_>) -> Result<(), Error> {
        files.write(&mut self.file, self.size, &self.text[..self.filled]).await?;
        self.size += self.filled as u64;
        self.filled = 0;
        Ok(())
    }

    /// Nothing is left of a recording that has nothing in it.
    async fn end(mut self, files: &mut Files<'_>) -> Result<(), Error> {
        let text = self.recorder.pause();
        self.write(&text, files).await?;
        let text = self.recorder.finish();
        self.write(&text, files).await?;
        if self.is_new && self.recorder.count() == 0 {
            return files.delete(place(self.path)?).await;
        }
        self.flush(files).await
    }
}

/// Records until it is stopped, or for so many seconds. What came until then is whole.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
pub async fn record(
    how: &Recording,
    path: &str,
    seconds: Option<u32>,
    names: NewNames,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    codes: &mut dyn Codes,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let Ok(tuner) = stop.race(|| Tuner::new(&how.setting, files, held, tell)).await else { return Ok(()) };
    let mut tuner = tuner?;
    let used = tuner.go(radio, how.setting.frequency).await?;
    let (preset, modulation) = (tuner.preset, tuner.modulation);
    let begin = async || {
        if let Some(tenths) = how.after
            && let Some(draft) = Draft::go_on(path, tenths, files).await?
        {
            return Ok(draft);
        }
        let radio = Tuned { frequency: how.setting.frequency, preset, position: None };
        Draft::begin(path, seconds, &radio, names, files, clock).await
    };
    let Ok(draft) = stop.race(begin).await else { return Ok(()) };
    let mut draft: Draft<'_> = draft?;
    let recorded =
        stop.race(|| fill(&mut draft, how, modulation, files, There::new(radio, clock, used), codes, held, tell)).await;
    let ended = draft.end(files).await;
    recorded.unwrap_or(Ok(()))?;
    Ok(ended?)
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
async fn fill(
    draft: &mut Draft<'_>,
    how: &Recording,
    modulation: Option<Modulation>,
    files: &mut Files<'_>,
    mut there: There<'_>,
    codes: &mut dyn Codes,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let clock = there.clock;
    let mut hearing = Hearing::new(codes, Selection::ALL);
    let mut gate = Gate::new(how.above);
    // Without a threshold it takes what comes before anybody asks how loud that is.
    let mut is_open = how.above.is_none();
    let began = clock.now();
    loop {
        let code = match there.news().await {
            News::Pulses(count) => {
                let mut known = None;
                for pulse in &there.pulses[..count] {
                    if is_open {
                        draft.feed(*pulse, files).await?;
                    }
                    known = known.or(hearing.hear(codes, *pulse, clock.now()));
                }
                known
            }
            News::Silence => hearing.silence(codes, clock.now()),
            News::Lost => {
                hearing.reset(codes);
                // What comes next does not follow what is there.
                let text = draft.recorder.pause();
                draft.write(&text, files).await?;
                tell.fact(Found::Lost).await;
                None
            }
            // What it heard until then stays.
            News::Gone => return Err(there.gone.into()),
            News::Loud(strength) => {
                let was_open = is_open;
                is_open = gate.is_open(strength);
                if was_open && !is_open {
                    let text = draft.recorder.pause();
                    draft.write(&text, files).await?;
                }
                tell.fact(Found::Louder { strength, tenths: draft.tenths() }).await;
                if let Some(seconds) = draft.seconds {
                    let (gone, all) = (clock.now().saturating_sub(began), u64::from(seconds) * 1_000);
                    if gone >= all {
                        return Ok(());
                    }
                    tell.progress(gone as u32, all as u32);
                }
                None
            }
        };
        if let Some(code) = code {
            let frequency = how.setting.frequency;
            let (strength, when) = (there.loudness(), clock.date());
            let moment = Moment { frequency, modulation, strength, when, place: None, of: Of::Air };
            // The recording goes on without a place for what is in it.
            keep(codes, &code, &moment, Repeats::OneRow, WhenFull::Stop, held, tell).await;
        }
    }
}

/// A recording on the card, which says how far it was read.
pub(super) struct OnCard<'f, 'p> {
    pub files: &'f mut Files<'p>,
    pub file: &'f mut File,
    pub at: u64,
    pub tell: &'f Tell<'f, Found>,
}

impl Tape for OnCard<'_, '_> {
    type Error = Trouble;

    async fn read(&mut self, out: &mut [u8]) -> Result<usize, Trouble> {
        self.tell.progress(self.at as u32, self.file.size() as u32);
        let count = self.files.read(self.file, self.at, out).await?;
        self.at += count as u64;
        Ok(count)
    }
}

/// The carrier with nothing in it, until it is stopped.
struct Wave;

impl Source for Wave {
    type Error = Trouble;

    async fn fill(&mut self, out: &mut [Pulse]) -> Result<usize, Trouble> {
        out.fill(Pulse::high(1_000_000));
        Ok(out.len())
    }
}

/// What nobody wants any more ends where it is.
struct WhileWanted<'s, S>(S, &'s Stop);

impl<S: Source> Source for WhileWanted<'_, S> {
    type Error = S::Error;

    async fn fill(&mut self, out: &mut [Pulse]) -> Result<usize, S::Error> {
        if self.1.is_wanted() { self.0.fill(out).await } else { Ok(0) }
    }
}

/// Gives each pulse of a recording and when it begins, in microseconds, until `each` breaks.
pub async fn go_through(
    files: &mut Files<'_>,
    file: &mut File,
    from: Place,
    tell: &Tell<'_, Found>,
    mut each: impl AsyncFnMut(Pulse, u64) -> ControlFlow<()>,
) -> Result<u64, Trouble> {
    let tape = OnCard { files, file, at: from.offset.into(), tell };
    let mut player = Player::new(tape, from);
    let mut pulses = [Pulse::low(0); 32];
    let mut at = 0;
    loop {
        let count = player.fill(&mut pulses).await?;
        if count == 0 {
            return Ok(at);
        }
        for pulse in &pulses[..count] {
            if each(*pulse, at).await.is_break() {
                return Ok(at);
            }
            at += u64::from(pulse.length());
        }
    }
}

/// The file is there once the answer is finished.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
pub async fn keep_to<'f>(
    path: &str,
    from: &Origin,
    names: NewNames,
    files: &'f mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    gps: &mut dyn Gps,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn ears::Ears,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>, Trouble> {
    // Nobody presses a key again because of a name.
    let to = card::is_free(path, files).await?;
    let at = match from {
        Origin::Air(how) => listen(how, names, files, clock, radio, gps, cipher, codes, ears, held, tell).await?,
        Origin::Recording { path, which } => {
            decode(&What::File(path.clone()), Some(*which), files, cipher, codes, ears, held, tell).await?
        }
    };
    let (kept, tuned, _) = at.and_then(|at| held.get(at)).ok_or(Trouble::Gone)?;
    Ok(card::write(files, to, &kept, &tuned).await?)
}

/// Finds the remotes and sensors that are in a recording, and gives the place of the one that it opens.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send`")]
pub async fn decode(
    what: &What,
    opens: Option<u8>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn ears::Ears,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<u8>, Trouble> {
    held.forget(Of::Recording);
    let Some(path) = path_of(what) else { return Err(Trouble::Gone) };
    let when = files.stat(place(path)?).await?.modified;
    let mut bits = BinRaw::EMPTY;
    let (saved, mut file) = read(files, path, &mut bits).await?;
    let Signal::Raw(from) = saved.signal else { return Err(Trouble::Gone) };
    let moment = Moment {
        frequency: saved.radio.frequency,
        modulation: hold(&saved.radio.preset, files, held, tell).await,
        // A file does not say it.
        strength: Strength(0),
        when,
        place: saved.radio.position.and_then(Where::of_file),
        of: Of::Recording,
    };
    let mut hearing = Hearing::new(codes, Selection::ALL);
    let mut senses = Senses::new(ears, &saved.radio.preset, Reports::ALL);
    let mut news = Numbered { next: 0, wanted: opens, at: None };
    let mut keep = async |codes: &dyn Codes, code: Option<Code>, report: Option<Report>| {
        let kept = match (code, report) {
            (Some(code), _) => keep(codes, &code, &moment, Repeats::OneRow, WhenFull::Stop, held, tell).await,
            (None, Some(report)) => {
                report::keep(codes, report, &moment, Repeats::OneRow, WhenFull::Stop, held, tell).await
            }
            (None, None) => return ControlFlow::Continue(()),
        };
        news.count(kept);
        // There is no more room.
        if kept.is_none() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    };
    let mut is_full = false;
    let end = go_through(files, &mut file, from, tell, async |pulse, at| {
        let now = at / 1_000;
        let code = hearing.hear(codes, pulse, now);
        let flow = keep(codes, code, senses.hear(pulse, now)).await;
        is_full = flow.is_break();
        flow
    })
    .await?;
    if !is_full {
        let now = end / 1_000;
        let code = hearing.silence(codes, now);
        let _: ControlFlow<()> = keep(codes, code, senses.silence(now)).await;
    }
    if let Some(at) = news.at {
        card::open(&What::Heard(at), files, cipher, codes, held, tell).await?;
    }
    Ok(news.at)
}

/// Counts the remotes in the order in which they came, to find the one that somebody wants.
struct Numbered {
    next: u8,
    wanted: Option<u8>,
    at: Option<u8>,
}

impl Numbered {
    fn count(&mut self, kept: Option<(u8, bool)>) {
        if let Some((at, false)) = kept {
            if self.wanted == Some(self.next) {
                self.at = Some(at);
            }
            self.next = self.next.saturating_add(1);
        }
    }
}

/// All that is known before the first pulse goes out.
struct Ready {
    radio: Tuned,
    signal: Out,
    /// How often one press sends it at least.
    least: u32,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put a file in")]
enum Out {
    /// The codes are ready to say it.
    Code,
    /// They are beside it.
    Bits,
    Recording(File, Place),
    Wave,
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, because the signal is read while it is sent")]
pub async fn send(
    how: &Sending,
    change: &dyn Fn() -> Option<Work>,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    permit: Option<&impl Permit>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let mut bits = BinRaw::EMPTY;
    let ready = stop.race(|| prepare(how, files, radio, cipher, codes, held, &mut bits)).await;
    let Ok(ready) = ready else { return Ok(()) };
    let Ready { radio: tuned, signal, least } = ready?;
    // Nothing is in the way any more, for whoever waits to know that it is being sent.
    tell.progress(0, 0);

    let carrier = Carrier { frequency: tuned.frequency, duty: 1_000_000 };
    let mut sender = Sender::new(radio.emitter(), permit, stop);
    let (sent, now) = (Cell::new(0), Cell::new(how.how));
    // Asked when a whole one went out.
    let goes_on = || {
        sent.set(sent.get() + 1);
        if let Some(Work::Send(next)) = change() {
            now.set(next.how);
        }
        match now.get() {
            How::Held => stop.is_wanted() && sent.get() < LONGEST_PRESS,
            How::Times(times) => sent.get() < times,
        }
    };
    tell.progress(0, 1);
    let least = if how.how == How::Held { least } else { 1 };
    let end = match signal {
        Out::Code => whole(&mut sender, carrier, Saying(codes), least, goes_on).await,
        Out::Wave => sender.play(carrier, &mut Wave).await,
        Out::Bits => whole(&mut sender, carrier, bits.play(), least, goes_on).await,
        Out::Recording(mut file, from) => loop {
            let tape = OnCard { files, file: &mut file, at: from.offset.into(), tell };
            if let Err(error) = sender.play(carrier, &mut WhileWanted(Player::new(tape, from), stop)).await {
                break Err(error);
            }
            if !goes_on() {
                break Ok(());
            }
        },
    };
    tell.fact(Found::Sent(sent.get())).await;
    match end {
        Ok(()) | Err(Unsent::Stopped) => Ok(()),
        Err(Unsent::Late) => Err(late(how.antenna, radio)),
        Err(Unsent::Source(trouble)) => Err(trouble),
    }
}

/// A radio outside that was pulled out ends a signal as a slow card does.
pub fn late(antenna: Antenna, radio: &mut dyn Radio) -> Trouble {
    if antenna == Antenna::Outside && !radio.has_module() { Untuned::NoModule.into() } else { Trouble::Late }
}

pub async fn whole<E: Encoder>(
    sender: &mut Sender<'_>,
    carrier: Carrier,
    code: E,
    least: u32,
    goes_on: impl FnMut() -> bool,
) -> Result<(), Unsent<Trouble>> {
    let played = sender.play(carrier, &mut Repeat::new(code, least, goes_on)).await;
    played.map_err(|error| match error {
        Unsent::Stopped => Unsent::Stopped,
        Unsent::Late => Unsent::Late,
        Unsent::Source(never) => match never {},
    })
}

/// Everything up to the first pulse. The counter of a remote is in its file before that one goes out, so that no empty
/// battery leaves the file behind the receiver.
async fn prepare(
    how: &Sending,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    held: &mut Held,
    bits: &mut BinRaw,
) -> Result<Ready, Trouble> {
    let (tuned, signal, mode, repeats) = match &how.what {
        What::Heard(at) => {
            let (kept, tuned, _) = held.get(*at).ok_or(Trouble::Gone)?;
            let signal = match kept {
                Kept::Code(code) => Signal::Code(code),
                Kept::Bits(heard) => {
                    *bits = heard.clone();
                    Signal::BinRaw
                }
                // It is no remote.
                Kept::Report { .. } => return Err(Trouble::Gone),
            };
            (tuned, (Some(signal), None), 0, None)
        }
        What::File(_) | What::Draft => {
            let (saved, file) = read(files, path_of(&how.what).unwrap_or_default(), bits).await?;
            (saved.radio, (Some(saved.signal), Some(file)), saved.mode, saved.repeats)
        }
        What::Told { frequency, modulation, code } => {
            let tuned = Tuned { frequency: *frequency, preset: modulation.preset(), position: None };
            (tuned, (Some(Signal::Code(*code)), None), 0, None)
        }
        What::Wave(frequency) => {
            let tuned = Tuned { frequency: *frequency, preset: Modulation::Am650.preset(), position: None };
            (tuned, (None, None), 0, None)
        }
        // Its counter has to be on the card before it is sent.
        What::New { .. } => return Err(Trouble::Gone),
    };
    radio.may_send(tuned.frequency, how.limits)?;
    let registers = tuned.preset.registers().bytes();
    radio.tune(&Tuning { hertz: tuned.frequency, registers, from: how.antenna, has_sound: false })?;

    let signal = match signal {
        (None, _) => Out::Wave,
        (Some(Signal::BinRaw), _) => Out::Bits,
        (Some(Signal::Raw(from)), Some(file)) => Out::Recording(file, from),
        (Some(Signal::Raw(_)), None) => return Err(Trouble::Gone),
        (Some(Signal::Code(code)), _) => {
            if !can_count(code.protocol(), mode) {
                return Err(Trouble::Invalid);
            }
            let (saved, secret) = secret(files, cipher, codes, code).await;
            let code = match how.seed {
                Some(seed) => teach::with_seed(codes, &saved, seed, &secret)?,
                None => saved,
            };
            let key = match how.which {
                Which::Key(key) => key,
                Which::Button(button) => [Key::Ok, Key::Up, Key::Down, Key::Left, Key::Right]
                    .into_iter()
                    .find(|key| codes.button(&code, *key, &secret) == Some(button))
                    .ok_or(oxiflipper_ports::codes::Refused::NoSuchButton)?,
            };
            let press = codes.press(&code, &Press { key, step: how.moves, mode }, &secret)?;
            if press.kept != saved {
                match &how.what {
                    What::Heard(at) => {
                        held.change(*at, &press.kept);
                        let _ = log::keep(files, held, *at, None, None).await;
                    }
                    what => {
                        if let Some(path) = path_of(what) {
                            update(files, path, press.kept.update()).await?.finish().await?;
                        }
                    }
                }
            }
            Out::Code
        }
    };
    Ok(Ready { radio: tuned, signal, least: repeats.unwrap_or(1).clamp(1, LONGEST_PRESS) })
}
