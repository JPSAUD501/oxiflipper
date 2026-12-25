//! Three jobs of infrared, written as an area writes them: over the ports, with no heap and no driver.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_files::{Header, Place, header};
use oxiflipper_infrared::{Decoder, Edit, Editor, KINDS, Message, Raw, SILENCE, Signal, SignalReader};
use oxiflipper_ports::{Ear, Files, Heard, Listening, Path, Saving, Sender, Stop, Unsent};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse, Repeat};
use oxiflipper_storage::Error;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fact {
    Learned(Message),
    /// A signal that no protocol could read, with this many lengths.
    Recorded(usize),
    /// Longer than a file can have it.
    TooLong,
    /// Some of it came too fast.
    Missed,
    Saved,
    Sent,
    Failed(Failure),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Card(Error),
    /// It is not a remote, or something in it is wrong.
    File(oxiflipper_files::Error),
    NoSuchButton,
    Late,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Card(error)
    }
}

/// A signal in the memory of the area, for the next job to save or to send.
pub struct Held {
    signal: Option<Kept>,
    lengths: [u32; Raw::MOST],
}

#[derive(Clone, Copy)]
enum Kept {
    Known(Message),
    Raw(Carrier, usize),
}

impl Held {
    pub const fn new() -> Self {
        Self { signal: None, lengths: [0; Raw::MOST] }
    }

    fn signal(&self) -> Option<Signal<'_>> {
        match self.signal? {
            Kept::Known(message) => Some(Signal::Known(message)),
            Kept::Raw(carrier, count) => Raw::new(carrier, self.lengths.get(..count)?).map(Signal::Raw),
        }
    }
}

/// Listens until it hears a signal that can be kept, or until it is stopped.
pub async fn learn(ear: &mut dyn Ear, stop: &Stop, held: &mut Held, tell: &Tell<'_, Fact>) {
    held.signal = None;
    // It can only be stopped while it waits, and then there is nothing to say.
    let _ = stop.race(|| listen(ear, held, tell)).await;
}

async fn listen(ear: &mut dyn Ear, held: &mut Held, tell: &Tell<'_, Fact>) {
    /// What nearly every remote uses. The receiver cannot tell.
    const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

    let mut listening = Listening::new(ear, SILENCE);
    let mut decoder = Decoder::default();
    let mut pulses = [Pulse::low(0); 32];
    let mut count = 0;
    let mut is_broken = false;
    loop {
        let found = match listening.hear(&mut pulses).await {
            // The rest of a signal is not a signal, so nothing counts until it is over.
            Heard::Pulses(_) | Heard::Lost if is_broken => None,
            Heard::Silence if is_broken => {
                is_broken = false;
                None
            }
            Heard::Pulses(new) => {
                let new = &pulses[..new];
                for pulse in new {
                    // A recording starts with a mark.
                    if count == 0 && pulse.level() == Level::Low {
                        continue;
                    }
                    if let Some(place) = held.lengths.get_mut(count) {
                        *place = pulse.length();
                    }
                    count += 1;
                }
                new.iter().find_map(|pulse| decoder.feed(*pulse))
            }
            Heard::Silence => {
                let found = decoder.silence();
                if found.is_none() && count > 0 {
                    if count <= Raw::MOST {
                        held.signal = Some(Kept::Raw(CARRIER, count));
                        return tell.fact(Fact::Recorded(count)).await;
                    }
                    count = 0;
                    tell.fact(Fact::TooLong).await;
                }
                found
            }
            Heard::Lost => {
                is_broken = true;
                decoder.reset();
                count = 0;
                tell.fact(Fact::Missed).await;
                None
            }
        };
        if let Some(found) = found {
            held.signal = Some(Kept::Known(found.message));
            return tell.fact(Fact::Learned(found.message)).await;
        }
    }
}

/// Adds a button to the end of a remote, or makes a remote with it.
pub async fn save(mut files: Files<'_>, path: Path<'_>, name: &str, held: &Held, stop: &Stop, tell: &Tell<'_, Fact>) {
    let Some(signal) = held.signal() else { return };
    let Ok(added) = stop.race(|| add(&mut files, path, name, signal)).await else { return };
    // From here on the file can be there, so this gets to its end, and the person hears which it is.
    let result = match added {
        Ok(saving) => saving.finish().await.map_err(Failure::Card),
        Err(failure) => Err(failure),
    };
    tell.fact(result.map_or_else(Fact::Failed, |()| Fact::Saved)).await;
}

/// Writes the remote again, with the button. It is not there until it is finished.
async fn add<'f>(
    files: &'f mut Files<'_>,
    path: Path<'_>,
    name: &str,
    signal: Signal<'_>,
) -> Result<Saving<'f>, Failure> {
    let mut file = match files.open(path).await {
        Ok(file) => file,
        Err(Error::NotFound) => {
            let mut saving = files.save(path).await?;
            saving.write_text(header(KINDS[0].name, 1).into_iter().chain(signal.lines(name))).await?;
            return Ok(saving);
        }
        Err(error) => return Err(error.into()),
    };

    let mut header = Header::new(KINDS);
    let mut editor = Editor::new(Edit::Insert { at: usize::MAX, name, signal });
    let flow = files.read_text(&mut file, Place::START, |part| {
        editor.scan(&part);
        header.read(&part).map_or_else(ControlFlow::Break, |_| ControlFlow::Continue(()))
    });
    if let ControlFlow::Break(error) = flow.await? {
        return Err(Failure::File(error));
    }
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut editor.pieces().into_iter().flatten()).await?;
    Ok(saving)
}

/// Sends a button of a remote for as long as its key is held.
pub async fn send(
    files: Files<'_>,
    mut sender: Sender<'_>,
    path: Path<'_>,
    button: usize,
    held: &mut Held,
    stop: &Stop,
    tell: &Tell<'_, Fact>,
) {
    held.signal = None;
    let fact = match stop.race(|| find(files, path, button, held)).await {
        Err(_) => return,
        Ok(Err(failure)) => Fact::Failed(failure),
        Ok(Ok(())) => {
            let Some(signal) = held.signal() else { return };
            let mut codes = Repeat::new(signal.play(false), signal.least_sends(), || stop.is_wanted());
            match sender.play(signal.carrier(), &mut codes).await {
                Ok(()) => Fact::Sent,
                Err(Unsent::Late) => Fact::Failed(Failure::Late),
                Err(Unsent::Stopped) => return,
                Err(Unsent::Source(never)) => match never {},
            }
        }
    };
    tell.fact(fact).await;
}

/// Reads a button into the memory of the area.
async fn find(mut files: Files<'_>, path: Path<'_>, button: usize, held: &mut Held) -> Result<(), Failure> {
    let mut file = files.open(path).await?;
    let mut left = button;
    let mut reader = SignalReader::new(&mut held.lengths);
    let flow = files.read_text(&mut file, Place::START, |part| match reader.read(&part) {
        Ok(Some(_)) if left > 0 => {
            left -= 1;
            ControlFlow::Continue(())
        }
        Ok(Some(Signal::Known(message))) => ControlFlow::Break(Ok(Kept::Known(message))),
        Ok(Some(Signal::Raw(raw))) => ControlFlow::Break(Ok(Kept::Raw(raw.carrier(), raw.lengths().len()))),
        Ok(None) => ControlFlow::Continue(()),
        Err(error) => ControlFlow::Break(Err(error)),
    });
    match flow.await? {
        ControlFlow::Break(Ok(kept)) => {
            held.signal = Some(kept);
            Ok(())
        }
        ControlFlow::Break(Err(error)) => Err(Failure::File(error)),
        ControlFlow::Continue(()) => Err(Failure::NoSuchButton),
    }
}
