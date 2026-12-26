// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;
use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_files::{Place, Writer};
use oxiflipper_ports::{
    Clock, Files, Heard, Listening as Ears, Meter, Permit, Radio, Sender, Stop, Tuning, Unsent, Untuned, Used,
};
use oxiflipper_signal::{Carrier, Encoder, Level, Pulse, Repeat, Source as _};
use oxiflipper_storage::{Error, File};
use oxiflipper_subghz::{
    BinRaw, BinRawFinder, Cipher, Code, Gate, Hopper, Key, Needs, Player, Press, Radio as Tuned, Recorder,
    Recording as Tape, SILENCE, Selection, Settings, SettingsReader, Signal, Strength,
};

use super::{AUTOSAVE, Trouble, card, path_of, place, read, secret, update};
use crate::{
    Found, Hearing, Held, How, Kept, Listening, Modulation, Moment, Recording, Repeats, Sending, Setting, What,
    WhenFull, Which,
};

/// How often the radio is asked how loud it is, in milliseconds.
const TENTH: u64 = 100;
/// The most that one press sends the same.
const LONGEST_PRESS: u32 = 200;
/// How many frequencies it goes through when it goes from one to the next.
const HOPS: usize = 32;
/// How many pulses of a signal that nobody knows are looked at.
const LONGEST_UNKNOWN: usize = 512;

/// One frequency, for as long as somebody listens there.
struct There<'r> {
    ears: Ears<'r>,
    meter: &'r mut dyn Meter,
    /// The last that the meter said.
    loudness: Strength,
    /// What is wrong when the radio does not answer any more.
    gone: Untuned,
    clock: &'r dyn Clock,
    /// When to ask how loud it is.
    next: u64,
    pulses: [Pulse; 32],
}

enum News {
    /// So many, at the start of the pulses.
    Pulses(usize),
    Silence,
    Lost,
    Loud(Strength),
    /// The radio does not answer any more.
    Gone,
}

impl<'r> There<'r> {
    fn new(radio: &'r mut dyn Radio, clock: &'r dyn Clock, used: Used) -> Self {
        let (ear, meter) = radio.listen();
        Self {
            ears: Ears::new(ear, SILENCE),
            meter,
            loudness: Strength(i16::MIN),
            gone: if used == Used::Outside { Untuned::NoModule } else { Untuned::NoRadio },
            clock,
            next: clock.now(),
            pulses: [Pulse::low(0); 32],
        }
    }

    async fn news(&mut self) -> News {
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

    fn strength(&mut self) -> Option<Strength> {
        self.loudness = Strength(self.meter.strength()?);
        Some(self.loudness)
    }

    /// How loud it is, or was when the radio still said it.
    fn loudness(&mut self) -> Strength {
        self.strength().unwrap_or(self.loudness)
    }
}

fn tune(radio: &mut dyn Radio, setting: &Setting, hertz: u32) -> Result<Used, Untuned> {
    let preset = setting.modulation.preset();
    let registers = preset.registers().bytes();
    radio.tune(&Tuning { hertz, registers, from: setting.antenna, has_sound: setting.has_sound })
}

/// Finds a place for a code and tells it. None when there is no room for it, and else where it is and whether it was
/// there already.
async fn keep(
    code: &Code,
    moment: &Moment,
    repeats: Repeats,
    when_full: WhenFull,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Option<(u8, bool)> {
    let mut news = [None, None];
    let mut places = news.iter_mut();
    let at = held.keep(code, moment, repeats, when_full, &mut |found| {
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

pub async fn listen(
    how: &Listening,
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let mut hops = [0; HOPS];
    let count = if how.hop.is_some() { read_hops(files, &mut hops).await } else { 0 };
    let mut hopper = how.hop.filter(|_| count > 1).map(|threshold| Hopper::new(count, threshold));
    let mut frequency = if hopper.is_some() { hops[0] } else { how.setting.frequency };

    let mut hearing = Hearing::new(how.selection);
    let mut pulses = [Pulse::low(0); LONGEST_UNKNOWN];
    let mut finder = BinRawFinder::new(&mut pulses);
    let mut bits = BinRaw::EMPTY;
    let mut was_told = false;
    loop {
        let used = tune(radio, &how.setting, frequency)?;
        if used == Used::Outside && !was_told {
            was_told = true;
            tell.fact(Found::IsOutside).await;
        }
        let mut there = There::new(radio, clock, used);
        let next = loop {
            let count = match there.news().await {
                News::Pulses(count) => count,
                // One more round, for the code that ends with the silence.
                News::Silence => 0,
                News::Lost => {
                    hearing.reset();
                    finder.reset();
                    continue;
                }
                News::Gone => return Err(there.gone.into()),
                News::Loud(strength) => {
                    if how.finds_unknown && finder.hear(strength, &mut bits) {
                        *held.bits() = bits.clone();
                        let moment = moment(how, frequency, strength, clock);
                        if !keep_bits(&moment, how, files, held, tell).await? {
                            return Ok(());
                        }
                    }
                    match hopper.as_mut().and_then(|hopper| hopper.next(strength)) {
                        Some(at) => break hops[at],
                        None => continue,
                    }
                }
            };
            for at in 0..count.max(1) {
                let now = clock.now();
                let code = if count == 0 {
                    hearing.silence(now)
                } else {
                    let pulse = there.pulses[at];
                    finder.feed(pulse);
                    hearing.hear(pulse, now)
                };
                let Some(mut code) = code else { continue };
                // It is known, so its bits say nothing new.
                finder.reset();
                if code.protocol().needs() == Needs::Maker {
                    code = secret(files, cipher, code).await.0;
                }
                let moment = moment(how, frequency, there.loudness(), clock);
                match keep(&code, &moment, how.repeats, how.when_full, held, tell).await {
                    None => return Ok(()),
                    Some((at, _)) if how.ends_with_first => {
                        return card::open(&What::Heard(at), files, cipher, held, tell).await;
                    }
                    Some((at, false)) if how.saves_all => autosave(at, files, held).await?,
                    Some(_) => {}
                }
            }
        };
        drop(there);
        hearing.reset();
        finder.reset();
        frequency = next;
    }
}

fn moment(how: &Listening, frequency: u32, strength: Strength, clock: &dyn Clock) -> Moment {
    let modulation = how.setting.modulation;
    Moment { frequency, modulation, strength, when: clock.date(), is_recorded: false }
}

/// The same as [`keep`], for bits that no protocol knows. It says whether there is room to go on.
async fn keep_bits(
    moment: &Moment,
    how: &Listening,
    files: &mut Files<'_>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<bool, Trouble> {
    let mut news = [None, None, None];
    let mut places = news.iter_mut();
    held.keep_bits(moment, how.when_full, &mut |found| {
        if let Some(place) = places.next() {
            *place = Some(found);
        }
    });
    let mut at = None;
    for found in news.into_iter().flatten() {
        if let Found::Heard(heard) = &found {
            at = Some(heard.at);
        }
        tell.fact(found).await;
    }
    if let Some(at) = at.filter(|_| how.saves_all) {
        autosave(at, files, held).await?;
    }
    Ok(at.is_some())
}

/// Saves what was heard under a name that says when.
async fn autosave(at: u8, files: &mut Files<'_>, held: &Held) -> Result<(), Trouble> {
    let Some((kept, radio, when)) = held.get(at) else { return Ok(()) };
    let name = card::free(files, AUTOSAVE, card::moment(when).as_str()).await?;
    let file = card::file_of(name.as_str());
    let saving = card::write(files, AUTOSAVE.path(file.as_str())?, &kept, &radio).await?;
    Ok(saving.finish().await?)
}

/// The frequencies to go through, and how many. A file that cannot be read is as none.
async fn read_hops(files: &mut Files<'_>, into: &mut [u32; HOPS]) -> usize {
    let mut settings = Settings::<HOPS, 0>::new();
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
    into.iter_mut().zip(settings.hopping()).map(|(place, frequency)| *place = frequency).count()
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
}

impl<'p> Draft<'p> {
    async fn begin(
        path: &'p str,
        seconds: Option<u32>,
        setting: &Setting,
        files: &mut Files<'_>,
    ) -> Result<Self, Trouble> {
        // One that nobody gave a name is not lost.
        if path == crate::DRAFT
            && let Ok(old) = files.stat(place(path)?).await
        {
            files.make_folder(AUTOSAVE.itself()).await.or_else(|error| match error {
                Error::Exists => Ok(()),
                error => Err(error),
            })?;
            let name = card::free(files, AUTOSAVE, card::moment(old.modified).as_str()).await?;
            files.rename(place(path)?, AUTOSAVE.path(card::file_of(name.as_str()).as_str())?).await?;
        }
        let new = card::is_free(path, files).await?;
        let file = files.create(new).await?;
        let recorder = Recorder::default();
        let mut draft = Self { path, seconds, file, size: 0, text: [0; 512], filled: 0, recorder, length: 0 };
        let radio = Tuned { frequency: setting.frequency, preset: setting.modulation.preset(), position: None };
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
        if self.recorder.count() == 0 {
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
    files: &mut Files<'_>,
    clock: &dyn Clock,
    radio: &mut dyn Radio,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let used = tune(radio, &how.setting, how.setting.frequency)?;
    if used == Used::Outside {
        tell.fact(Found::IsOutside).await;
    }
    let Ok(draft) = stop.race(|| Draft::begin(path, seconds, &how.setting, files)).await else { return Ok(()) };
    let mut draft = draft?;
    let recorded = stop.race(|| fill(&mut draft, how, files, There::new(radio, clock, used), held, tell)).await;
    let ended = draft.end(files).await;
    recorded.unwrap_or(Ok(()))?;
    Ok(ended?)
}

async fn fill(
    draft: &mut Draft<'_>,
    how: &Recording,
    files: &mut Files<'_>,
    mut there: There<'_>,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let clock = there.clock;
    let mut hearing = Hearing::new(Selection::ALL);
    let mut gate = Gate::new(how.above);
    let mut is_open = false;
    let began = clock.now();
    loop {
        let code = match there.news().await {
            News::Pulses(count) => {
                let mut known = None;
                for pulse in &there.pulses[..count] {
                    if is_open {
                        draft.feed(*pulse, files).await?;
                    }
                    known = known.or(hearing.hear(*pulse, clock.now()));
                }
                known
            }
            News::Silence => hearing.silence(clock.now()),
            News::Lost => {
                hearing.reset();
                // What comes next does not follow what is there.
                let text = draft.recorder.pause();
                draft.write(&text, files).await?;
                tell.fact(Found::Lost).await;
                None
            }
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
            let Setting { frequency, modulation, .. } = how.setting;
            let strength = there.loudness();
            let moment = Moment { frequency, modulation, strength, when: clock.date(), is_recorded: false };
            // The recording goes on without a place for what is in it.
            keep(&code, &moment, Repeats::OneRow, WhenFull::Stop, held, tell).await;
        }
    }
}

/// A recording on the card, which says how far it was read.
struct OnCard<'f, 'p> {
    files: &'f mut Files<'p>,
    file: &'f mut File,
    at: u64,
    tell: &'f Tell<'f, Found>,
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

/// Finds the remotes that are in a recording.
pub async fn decode(
    what: &What,
    opens: Option<u8>,
    files: &mut Files<'_>,
    cipher: &mut dyn Cipher,
    held: &mut Held,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    held.forget_recorded();
    let Some(path) = path_of(what) else { return Err(Trouble::Gone) };
    let when = files.stat(place(path)?).await?.modified;
    let mut bits = BinRaw::EMPTY;
    let (saved, mut file) = read(files, path, &mut bits).await?;
    let Signal::Raw(from) = saved.signal else { return Err(Trouble::Gone) };
    let moment = Moment {
        frequency: saved.radio.frequency,
        modulation: Modulation::of(&saved.radio.preset).unwrap_or(Modulation::Am650),
        // A file does not say it.
        strength: Strength(0),
        when,
        is_recorded: true,
    };
    let mut hearing = Hearing::new(Selection::ALL);
    let mut is_full = false;
    let mut news = Numbered { next: 0, wanted: opens, at: None };
    let end = go_through(files, &mut file, from, tell, async |pulse, at| {
        let Some(code) = hearing.hear(pulse, at / 1_000) else { return ControlFlow::Continue(()) };
        let kept = keep(&code, &moment, Repeats::OneRow, WhenFull::Stop, held, tell).await;
        is_full = kept.is_none();
        news.count(kept);
        if is_full { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    })
    .await?;
    if let Some(code) = hearing.silence(end / 1_000).filter(|_| !is_full) {
        news.count(keep(&code, &moment, Repeats::OneRow, WhenFull::Stop, held, tell).await);
    }
    match news.at {
        Some(at) => card::open(&What::Heard(at), files, cipher, held, tell).await,
        None => Ok(()),
    }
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
    Code(oxiflipper_subghz::Sender),
    /// They are beside it.
    Bits,
    Recording(File, Place),
}

#[allow(clippy::too_many_arguments, reason = "each is lent for itself, because the signal is read while it is sent")]
pub async fn send(
    how: &Sending,
    files: &mut Files<'_>,
    radio: &mut dyn Radio,
    cipher: &mut dyn Cipher,
    permit: Option<&impl Permit>,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), Trouble> {
    let permit = permit.ok_or(Trouble::Unasked)?;
    let mut bits = BinRaw::EMPTY;
    let ready = stop.race(|| prepare(how, files, radio, cipher, held, &mut bits)).await;
    let Ok(ready) = ready else { return Ok(()) };
    let Ready { radio: tuned, signal, least } = ready?;

    let carrier = Carrier { frequency: tuned.frequency, duty: 1_000_000 };
    let mut sender = Sender::new(radio.emitter(), permit, stop);
    let sent = Cell::new(0);
    // Asked when a whole one went out.
    let goes_on = || {
        sent.set(sent.get() + 1);
        match how.how {
            How::Held => stop.is_wanted() && sent.get() < LONGEST_PRESS,
            How::Times(times) => sent.get() < times,
        }
    };
    let least = if how.how == How::Held { least } else { 1 };
    let end = match signal {
        Out::Code(code) => whole(&mut sender, carrier, code, least, goes_on).await,
        Out::Bits => whole(&mut sender, carrier, bits.play(), least, goes_on).await,
        Out::Recording(mut file, from) => loop {
            let tape = OnCard { files, file: &mut file, at: from.offset.into(), tell };
            if let Err(error) = sender.play(carrier, &mut Player::new(tape, from)).await {
                break Err(error);
            }
            // The key of a recording is only touched, so it does not go on when it is let go.
            if !goes_on() || how.how == How::Held {
                break Ok(());
            }
        },
    };
    tell.fact(Found::Sent(sent.get())).await;
    match end {
        Ok(()) | Err(Unsent::Stopped) => Ok(()),
        Err(Unsent::Late) => Err(Trouble::Late),
        Err(Unsent::Source(trouble)) => Err(trouble),
    }
}

async fn whole<E: Encoder>(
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
            };
            (tuned, (signal, None), 0, None)
        }
        What::File(_) | What::Draft => {
            let (saved, file) = read(files, path_of(&how.what).unwrap_or_default(), bits).await?;
            (saved.radio, (saved.signal, Some(file)), saved.mode, saved.repeats)
        }
    };
    radio.may_send(tuned.frequency, how.limits)?;
    let registers = tuned.preset.registers().bytes();
    radio.tune(&Tuning { hertz: tuned.frequency, registers, from: how.antenna, has_sound: false })?;

    let signal = match signal {
        (Signal::BinRaw, _) => Out::Bits,
        (Signal::Raw(from), Some(file)) => Out::Recording(file, from),
        (Signal::Raw(_), None) => return Err(Trouble::Gone),
        (Signal::Code(code), _) => {
            let (code, secret) = secret(files, cipher, code).await;
            let key = match how.which {
                Which::Key(key) => key,
                Which::Button(button) => [Key::Ok, Key::Up, Key::Down, Key::Left, Key::Right]
                    .into_iter()
                    .find(|key| code.button(*key, &secret) == Some(button))
                    .ok_or(oxiflipper_subghz::Refused::NoSuchButton)?,
            };
            let press = code.press(&Press { key, step: how.moves, mode }, &secret)?;
            if press.kept != code {
                match &how.what {
                    What::Heard(at) => held.change(*at, &press.kept),
                    what => {
                        let path = path_of(what).unwrap_or_default();
                        update(files, path, &press.kept).await?.finish().await?;
                    }
                }
            }
            Out::Code(press.sender)
        }
    };
    Ok(Ready { radio: tuned, signal, least: repeats.unwrap_or(1).clamp(1, LONGEST_PRESS) })
}
