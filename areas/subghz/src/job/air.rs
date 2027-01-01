// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_files::{Place, Writer};
use oxiflipper_ports::codes::{
    BinRaw, BinRawFinder, Cipher, Code, Codes, Gate, Hopper, Player, Preset, Radio as Tuned, Recorder, SILENCE,
    Selection, Settings, SettingsReader, Signal, Strength,
};
use oxiflipper_ports::{
    Clock, Files, Gps, Heard, Listening as Ears, Meter, Permit, Radio, Saving, Stop, Tuning, Untuned, Used, apart,
};
use oxiflipper_signal::{Level, Pulse, Source as _};
use oxiflipper_storage::{Error, File};
use oxiflipper_transmit::{
    Ended, OnCard, Out, Tools, Turns, What as Signals, play, press, ready, send, send_told as told,
};
use oxiflipper_ui::NewNames;

use super::settle::{join, name, settle_codes};
use super::sky::Watcher;
use super::{AUTOSAVE, Trouble, card, path_of, place, read, report};
use crate::{
    Again, Found, Goes, HeardWith, Hearing, Held, How, Kept, Listening, Modulation, Moment, Of, Recording, Remembers,
    Repeats, Report, Reports, Sending, Setting, What, WhenFull, Where, Work, heard::bars, report::Senses, words,
};

/// How often the radio is asked how loud it is, in milliseconds.
pub const TENTH: u64 = 100;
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

/// The radio of one work, and which one the person was told that it is.
pub struct Tuner<'a> {
    setting: &'a Setting,
    preset: Preset,
    /// As a [`Moment`] has it.
    pub modulation: HeardWith,
    tell: &'a Tell<'a, Found>,
    is_outside: bool,
}

impl<'a> Tuner<'a> {
    pub async fn new(
        setting: &'a Setting,
        files: &mut Files<'_>,
        codes: &dyn Codes,
        held: &mut Held,
        tell: &'a Tell<'a, Found>,
    ) -> Result<Self, Trouble> {
        let preset = card::preset_of(&setting.modulation, files, codes).await?;
        Self::with(setting, preset, held, tell).await
    }

    /// With registers that somebody has already, whatever the setting says.
    pub async fn with(
        setting: &'a Setting,
        preset: Preset,
        held: &mut Held,
        tell: &'a Tell<'a, Found>,
    ) -> Result<Self, Trouble> {
        let modulation = hold(&preset, held, tell).await?;
        Ok(Self { setting, preset, modulation, tell, is_outside: false })
    }

    pub fn tuning(&self, hertz: u32) -> Tuning<'_> {
        listening(self.setting, &self.preset, hertz)
    }

    pub async fn go(&mut self, radio: &mut dyn Radio, hertz: u32) -> Result<Used, Untuned> {
        let used = radio.tune(&self.tuning(hertz))?;
        let is_outside = used == Used::Outside;
        if is_outside != self.is_outside {
            self.is_outside = is_outside;
            self.tell.fact(if is_outside { Found::IsOutside } else { Found::IsInside }).await;
        }
        Ok(used)
    }
}

/// How the radio is set to listen there.
pub fn listening<'t>(setting: &Setting, preset: &'t Preset, hertz: u32) -> Tuning<'t> {
    let Setting { antenna: from, copies, .. } = *setting;
    Tuning { hertz, registers: preset.registers().bytes(), from, is_isolated: false, copies }
}

/// The modulation of what is heard with this from now on, for a [`Moment`].
async fn hold(preset: &Preset, held: &mut Held, tell: &Tell<'_, Found>) -> Result<HeardWith, Trouble> {
    while let Some(gone) = held.make_room(preset) {
        tell.fact(Found::Forgotten(gone)).await;
    }
    held.tune(preset).ok_or(Trouble::Gone)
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
    /// Whether the radio did not answer the last time.
    is_gone: bool,
}

/// What came.
#[allow(clippy::large_enum_variant, reason = "it is looked at at once, and there is no heap to put a text in")]
pub enum Caught {
    Code(Code),
    Report(Report),
    /// They are in [`Catcher::bits`].
    Bits,
    /// The radio has to be tuned once more, because it is another frequency now or it did not answer.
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
            is_gone: false,
        }
    }

    /// Goes through the frequencies of the person, those of them that `is_for_this` takes. With less than two there is
    /// nowhere to go.
    pub async fn hop(
        &mut self,
        over: Strength,
        files: &mut Files<'_>,
        codes: &dyn Codes,
        is_for_this: impl Fn(u32) -> bool,
    ) {
        let settings = read_settings(files, codes).await;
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

    pub async fn next(&mut self, codes: &mut dyn Codes, there: &mut There<'_>) -> Result<Caught, Untuned> {
        loop {
            for at in there.left.by_ref() {
                let (pulse, now) = (there.pulses[at], there.clock.now());
                self.finder.feed(pulse);
                let (code, report) = (self.hearing.hear(codes, pulse, now), self.senses.hear(pulse, now));
                if let Some(caught) = self.know(code, report) {
                    return Ok(caught);
                }
            }
            match there.news().await {
                News::Pulses(count) => there.left = 0..count,
                News::Silence => {
                    let now = there.clock.now();
                    let (code, report) = (self.hearing.silence(codes, now), self.senses.silence(now));
                    if let Some(caught) = self.know(code, report) {
                        return Ok(caught);
                    }
                }
                News::Lost => self.reset(codes),
                News::Gone => {
                    // Tuning it says when no radio is there. This one can be tuned, and does not listen.
                    if self.is_gone {
                        return Err(Untuned::NoRadio);
                    }
                    self.is_gone = true;
                    there.clock.sleep(TENTH).await;
                    return Ok(Caught::Elsewhere);
                }
                News::Loud(strength) => {
                    self.is_gone = false;
                    if self.finds_unknown && codes.find_bits(&mut self.finder, strength, &mut self.bits) {
                        return Ok(Caught::Bits);
                    }
                    let Some(at) = self.hopper.as_mut().and_then(|hopper| hopper.next(strength)) else {
                        return Ok(Caught::Nothing);
                    };
                    self.frequency = self.hops[at];
                    return Ok(Caught::Elsewhere);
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

/// What came of keeping one signal, until somebody tells it: what had to go, and where the signal is.
#[derive(Default)]
pub struct Untold([Option<Found>; 3]);

impl Untold {
    pub fn put(&mut self, found: Found) {
        if let Some(place) = self.0.iter_mut().find(|place| place.is_none()) {
            *place = Some(found);
        }
    }

    /// The signal as the list has it.
    pub fn heard(&self) -> Option<&crate::Heard> {
        self.0.iter().flatten().find_map(|found| if let Found::Heard(heard) = found { Some(heard) } else { None })
    }

    pub async fn tell(&mut self, tell: &Tell<'_, Found>) {
        for place in &mut self.0 {
            if let Some(found) = place.take() {
                tell.fact(found).await;
            }
        }
    }
}

/// Finds a place for a code. None when there is no room for it, and else where it is and whether it was there already.
pub fn keep(
    codes: &dyn Codes,
    code: &Code,
    moment: &Moment,
    repeats: Repeats,
    when_full: WhenFull,
    held: &mut Held,
    news: &mut Untold,
) -> Option<(u8, bool)> {
    let at = held.keep(codes, code, moment, repeats, when_full, &mut |found| news.put(found))?;
    Some((at, news.heard().is_some_and(|heard| heard.is_again)))
}

/// The same for bits that no protocol knows.
pub fn keep_bits(moment: &Moment, when_full: WhenFull, held: &mut Held, news: &mut Untold) -> Option<(u8, bool)> {
    held.keep_bits(moment, when_full, &mut |found| news.put(found));
    news.heard().map(|heard| (heard.at, false))
}

/// Says what the next signal may take away, whenever that is something else than before.
async fn warn(how: &Listening, held: &Held, said: &mut Option<Goes>, tell: &Tell<'_, Found>) {
    let goes = held.goes_next(how);
    if goes != *said {
        *said = goes;
        tell.fact(Found::GoesNext(goes)).await;
    }
}

/// What the card does not have yet and only another part can bring to it, while this one hears.
#[derive(Default)]
struct Owed {
    /// When the first of it came.
    since: Option<u64>,
    /// When the last signal came.
    last: u64,
}

impl Owed {
    /// Nobody sends any more when it was quiet for so long, in milliseconds. Another part takes about one second until this
    /// one hears again.
    const QUIET: u64 = 3_000;
    /// After so long the first quiet moment is the one. Until then what is no code is lost with the battery.
    const LONG: u64 = 300_000;

    /// Says it when that is news.
    async fn look(&mut self, saves_all: bool, held: &Held, now: u64, tell: &Tell<'_, Found>) {
        let is_owed = (held.is_on_card || saves_all) && held.next_due().is_some();
        if is_owed != self.since.is_some() {
            self.since = is_owed.then_some(now);
            tell.fact(Found::IsDue(is_owed)).await;
        }
        self.last = now;
    }

    fn is_time(&self, now: u64, saves_all: bool) -> bool {
        let Some(waited) = self.since.map(|since| now.saturating_sub(since)) else { return false };
        let is_quiet = now.saturating_sub(self.last) >= Self::QUIET;
        // Somewhere it is never quiet.
        is_quiet && (saves_all || waited >= Self::LONG) || waited >= 2 * Self::LONG
    }
}

/// Gives the place of the first one when it is over with it. With `SETTLES` it brings each code to the card as it comes, and
/// says when it is time for the rest. Without, all of it is for the part that has the list.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn listen<const SETTLES: bool>(
    how: &Listening,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    gps: &mut dyn Gps,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn Remembers,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<u8>, Trouble> {
    let again = ears.again();
    let mut owed = Owed::default();
    let begin = async {
        settle_codes(how.saves_all, files, cipher, codes, held, tell).await;
        if how.repeats == Repeats::OneRow {
            join(files, codes, held, tell).await;
            settle_codes(how.saves_all, files, cipher, codes, held, tell).await;
        }
        owed.look(how.saves_all, held, clock.now(), tell).await;
    };
    only!(SETTLES, begin);
    let mut tuner = Tuner::new(&how.setting, files, codes, held, tell).await?;
    let mut pulses = [Pulse::low(0); LONGEST_UNKNOWN];
    let senses = Senses::new(ears, &tuner.preset, how.reports);
    let mut catcher = Catcher::new(codes, how.setting.frequency, how.selection, senses, how.finds_unknown, &mut pulses);
    if let Some(over) = how.hop {
        catcher.hop(over, files, codes, |_| true).await;
    }
    let mut watcher = how.gps.map(|on| Watcher::new(gps, on, held.gps_speed, clock.now()));
    let (mut goes_next, mut shown) = (None, 0);
    loop {
        warn(how, held, &mut goes_next, tell).await;
        let used = tuner.go(radio, catcher.frequency).await?;
        let mut there = There::new(radio, clock, used);
        loop {
            let caught = catcher.next(codes, &mut there).await?;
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
            let louder = match caught {
                Caught::Nothing => Some(moment.strength),
                // Somewhere else nobody heard anything yet.
                Caught::Elsewhere => Some(Strength(i16::MIN)),
                _ => None,
            };
            if let Some(strength) = louder.filter(|strength| bars(*strength) != shown) {
                shown = bars(strength);
                tell.fact(Found::Louder { strength, tenths: 0 }).await;
            }
            let mut news = Untold::default();
            let kept = match caught {
                Caught::Nothing | Caught::Elsewhere => {
                    if const { SETTLES } && owed.is_time(now, how.saves_all) {
                        // This listening ends with it.
                        tell.fact(Found::Rests).await;
                    }
                    if let Caught::Elsewhere = caught { break } else { continue }
                }
                Caught::Bits => {
                    held.bits().clone_from(&catcher.bits);
                    keep_bits(&moment, how.when_full, held, &mut news)
                }
                Caught::Report(report) => {
                    if how.when_full == WhenFull::RemoveOld {
                        report::make_room(again, &report, how.repeats, Of::Air, held, tell).await;
                    }
                    report::keep(again, report, &moment, how.repeats, how.when_full, held, &mut news)
                }
                Caught::Code(code) => {
                    let code = only!(SETTLES, name(files, cipher, codes, code)).unwrap_or(code);
                    keep(codes, &code, &moment, how.repeats, how.when_full, held, &mut news)
                }
            };
            news.tell(tell).await;
            let Some((at, is_again)) = kept else { return Ok(None) };
            if how.ends_with_first {
                return Ok(Some(at));
            }
            held.note(at, moment.strength, is_again);
            let bring = async {
                settle_codes(how.saves_all, files, cipher, codes, held, tell).await;
                owed.look(how.saves_all, held, now, tell).await;
            };
            only!(SETTLES, bring);
            warn(how, held, &mut goes_next, tell).await;
        }
        drop(there);
        catcher.reset(codes);
    }
}

/// The frequencies of the person. A file that cannot be read is as none.
pub async fn read_settings(files: &mut Files<'_>, codes: &dyn Codes) -> Settings<HOPS, 1> {
    let mut settings = Settings::new();
    let mut reader = SettingsReader::default();
    if let Ok(path) = place(card::LISTS)
        && let Ok(mut file) = files.open(path).await
    {
        let _: Result<ControlFlow<()>, _> = files
            .read_text(&mut file, Place::START, |part| {
                // What is wrong is only about one line, and the page of the lists shows what is there.
                let _ = codes.read_settings(&mut reader, &part, &mut settings);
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
            // As long as it is in the file.
            self.length += u64::from(pulse.length().min(Recorder::LONGEST));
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
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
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
    let Ok(tuner) = stop.race(|| Tuner::new(&how.setting, files, codes, held, tell)).await else { return Ok(()) };
    let mut tuner = tuner?;
    let used = tuner.go(radio, how.setting.frequency).await?;
    let (preset, modulation) = (tuner.preset, tuner.modulation);
    if how.after.is_none() {
        held.forget(Of::Beside);
    }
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

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
async fn fill(
    draft: &mut Draft<'_>,
    how: &Recording,
    modulation: HeardWith,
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
            let moment = Moment { frequency, modulation, strength, when, place: None, of: Of::Beside };
            // The recording goes on without a place for what is in it.
            let mut news = Untold::default();
            keep(codes, &code, &moment, Repeats::OneRow, WhenFull::Stop, held, &mut news);
            news.tell(tell).await;
        }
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
    let progress = |done, total| tell.progress(done, total);
    let tape = OnCard { files, file, at: from.offset.into(), progress: &progress };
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

/// Writes the first one that is heard. The file is there once the answer is finished.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn catch_to<'f>(
    path: &str,
    how: &Listening,
    files: &'f mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    gps: &mut dyn Gps,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn Remembers,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>, Trouble> {
    // Nobody presses a key again because of a name.
    let to = card::is_free(path, files).await?;
    let again = ears.again();
    let heard = apart(|| listen::<false>(how, files, clock, radio, gps, cipher, codes, ears, held, tell)).await?;
    let at = heard.ok_or(Trouble::Gone)?;
    apart(|| card::open_heard(at, files, cipher, codes, again, held, tell)).await?;
    let (kept, tuned, _) = held.get(at, again).ok_or(Trouble::Gone)?;
    Ok(card::write(files, to, &kept, &tuned).await?)
}

/// The same for one of those that are in a recording.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn keep_from<'f>(
    path: &str,
    from: &str,
    which: u8,
    files: &'f mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn Remembers,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Saving<'f>, Trouble> {
    let to = card::is_free(path, files).await?;
    let again = ears.again();
    let what = What::File(Line::whole(from).ok_or(Error::BadName)?);
    let at = decode_and_open(&what, Some(which), files, cipher, codes, ears, held, tell).await?;
    let (kept, tuned, _) = at.and_then(|at| held.get(at, again)).ok_or(Trouble::Gone)?;
    Ok(card::write(files, to, &kept, &tuned).await?)
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn decode_and_open(
    what: &What,
    which: Option<u8>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    ears: &mut dyn Remembers,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<u8>, Trouble> {
    let again = ears.again();
    let at = decode(what, which, files, codes, ears, held, tell).await?;
    if let Some(at) = at {
        card::open_heard(at, files, cipher, codes, again, held, tell).await?;
    }
    Ok(at)
}

/// Finds the remotes and sensors that are in a recording, and gives the place of the one that is wanted.
pub async fn decode(
    what: &What,
    which: Option<u8>,
    files: &mut Files<'_>,
    codes: &mut dyn Codes,
    ears: &mut dyn Remembers,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<Option<u8>, Trouble> {
    held.forget(Of::Recording);
    let Some(path) = path_of(what) else { return Err(Trouble::Gone) };
    let when = files.stat(place(path)?).await?.modified;
    let mut bits = BinRaw::EMPTY;
    let (saved, mut file) = read(files, codes, place(path)?, &mut bits).await?;
    let Signal::Raw(from) = saved.signal else { return Err(Trouble::Gone) };
    let moment = Moment {
        frequency: saved.radio.frequency,
        modulation: hold(&saved.radio.preset, held, tell).await?,
        // A file does not say it.
        strength: Strength(0),
        when,
        place: saved.radio.position.and_then(Where::of_file),
        of: Of::Recording,
    };
    let mut hearing = Hearing::new(codes, Selection::ALL);
    let again = ears.again();
    let mut senses = Senses::new(ears, &saved.radio.preset, Reports::ALL);
    let mut numbered = Numbered { next: 0, wanted: which, at: None };
    let mut keep = async |codes: &dyn Codes, code: Option<Code>, report: Option<Report>| {
        let mut news = Untold::default();
        let kept = match (code, report) {
            (Some(code), _) => keep(codes, &code, &moment, Repeats::OneRow, WhenFull::Stop, held, &mut news),
            (None, Some(report)) => {
                report::keep(again, report, &moment, Repeats::OneRow, WhenFull::Stop, held, &mut news)
            }
            (None, None) => return ControlFlow::Continue(()),
        };
        news.tell(tell).await;
        numbered.count(kept);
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
    Ok(numbered.at)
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

/// The key goes up and down while it is sent.
fn manner(change: &dyn Fn() -> Option<Work>) -> Option<How> {
    match change()? {
        Work::Send(next) => Some(next.how),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, as in `send_file`")]
pub async fn send_heard(
    how: &Sending,
    at: u8,
    change: &dyn Fn() -> Option<Work>,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    again: Again,
    permit: Option<&impl Permit>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    if permit.is_none() {
        return Err(Trouble::Unasked);
    }
    let its = how.without_what();
    // None for a code, which the codes are ready to say.
    let mut bits = None;
    let prepare = async || {
        let (kept, tuned, _) = held.get(at, again).ok_or(Trouble::Gone)?;
        ready(&its, &tuned, radio)?;
        match kept {
            Kept::Bits(heard) => bits = Some(heard.clone()),
            Kept::Code(code) => {
                if let Some(kept) = press(&its, code, 0, files, cipher, codes).await? {
                    held.move_on(at, &kept);
                    tell.fact(Found::IsDue(true)).await;
                }
            }
            // None of them is ever sent.
            Kept::Report { .. } => return Err(Trouble::Gone),
        }
        Ok::<_, Trouble>(tuned)
    };
    let Ok(prepared) = stop.race(prepare).await else { return Ok(()) };
    let tuned = prepared?;
    let out = bits.as_ref().map_or(Out::Code, Out::Bits);
    let change = || manner(change);
    let turns = Turns::new(how.how, 1, &change, stop);
    let tools = Tools { files, radio, cipher, codes };
    let Ended { times, end } =
        play(out, &its, &tuned, &turns, tools, permit, &|done, total| tell.progress(done, total)).await?;
    tell.fact(Found::Sent(times)).await;
    Ok(end?)
}

/// What a program told, or the carrier alone. Nothing of it is in a file.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, because the signal is read while it is sent")]
pub async fn send_told(
    how: &Sending,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    permit: Option<&impl Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let (tuned, code) = match &how.what {
        What::Told { frequency, modulation, code } => (at(*frequency, *modulation), Some(*code)),
        What::Wave(frequency) => (at(*frequency, Modulation::Am650), None),
        _ => return Err(Trouble::Gone),
    };
    let tools = Tools { files, radio, cipher, codes };
    let progress = |done, total| tell.progress(done, total);
    let sent = told(&tuned, code, &how.without_what(), &|| None, tools, permit, stop, &progress).await?;
    let Some(Ended { times, end }) = sent else { return Ok(()) };
    tell.fact(Found::Sent(times)).await;
    Ok(end?)
}

fn at(frequency: u32, modulation: Modulation) -> Tuned {
    Tuned { frequency, preset: modulation.preset(), position: None }
}

/// What a file has, or a program told.
#[allow(clippy::too_many_arguments, reason = "each is lent for itself, because the signal is read while it is sent")]
pub async fn send_file(
    how: &Sending,
    change: &dyn Fn() -> Option<Work>,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    codes: &mut dyn Codes,
    permit: Option<&impl Permit>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let what = match &how.what {
        What::Told { frequency, modulation, code } => Signals::Code(at(*frequency, *modulation), *code),
        What::Wave(frequency) => Signals::Wave(at(*frequency, Modulation::Am650)),
        what => Signals::File(path_of(what).ok_or(Trouble::Gone)?),
    };
    let tools = Tools { files, radio, cipher, codes };
    let (its, change) = (how.without_what(), || manner(change));
    let progress = |done, total| tell.progress(done, total);
    let sent = send(&what, &its, &change, tools, permit, stop, &progress).await?;
    let Some(Ended { times, end }) = sent else { return Ok(()) };
    tell.fact(Found::Sent(times)).await;
    Ok(end?)
}
