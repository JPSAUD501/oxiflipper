// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app::Needs;
use oxiflipper_area_ibutton::{Bench, End, Found as Touched, New, What, Which, Work};
use oxiflipper_console::Effect;
use oxiflipper_device::contacts::{self, ContactCommands, Contacts, KeyKind, NotWritten, Run};
use oxiflipper_ibutton::{Cyfral, Dallas, Key, Metakom, Model, Protocol, Rom};
use oxiflipper_ports::{Clock, Contact, Permit, Power, Supply};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;

use crate::{Doing, Found, Station, Takes, station::Came};

/// The contacts for keys, as the commands ask for them.
pub struct ContactsDoor<'s> {
    station: &'s Station,
    /// Done again until it did what was asked for.
    work: Option<Work>,
}

impl<'s> ContactsDoor<'s> {
    pub const fn new(station: &'s Station) -> Self {
        Self { station, work: None }
    }

    fn start(&mut self, work: Work) {
        self.station.start(work.clone());
        self.work = Some(work);
    }

    /// The next thing that is worth a word. A key that says a wrong number, or that was not there in time, ends a job and
    /// not the command, so the job begins again. What else fails would only fail again, and ends the command.
    fn look(&mut self) -> Option<Touched> {
        loop {
            match self.station.look()? {
                Came::Fact(Found::Ibutton(touched)) => return Some(touched),
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(Ending::Stopped) => return None,
                Came::Over(Ending::Done | Ending::Failed(ProblemCode::NotFound | ProblemCode::Invalid)) => {
                    self.station.start(self.work.clone()?);
                }
                Came::Over(ending) => {
                    // Without a work what there was to say was said.
                    if self.work.take().is_some() {
                        self.station.failed(ending);
                    }
                    return None;
                }
            }
        }
    }
}

const KINDS: [(KeyKind, Protocol); 8] = [
    (KeyKind::Ds1990, Protocol::Dallas(Model::Ds1990)),
    (KeyKind::Ds1992, Protocol::Dallas(Model::Ds1992)),
    (KeyKind::Ds1996, Protocol::Dallas(Model::Ds1996)),
    (KeyKind::Ds1971, Protocol::Dallas(Model::Ds1971)),
    (KeyKind::Ds1420, Protocol::Dallas(Model::Ds1420)),
    (KeyKind::Dallas, Protocol::Dallas(Model::Generic)),
    (KeyKind::Cyfral, Protocol::Cyfral),
    (KeyKind::Metakom, Protocol::Metakom),
];

/// The number is taken as it was typed, also with a check that is wrong.
fn new(contacts::Key { kind, bytes }: contacts::Key) -> What {
    let [a, b, c, d, ..] = bytes;
    let key = match KINDS.iter().find(|(other, _)| *other == kind).map(|(_, protocol)| *protocol) {
        Some(Protocol::Cyfral) => Key::Cyfral(Cyfral([a, b])),
        Some(Protocol::Metakom) => Key::Metakom(Metakom([a, b, c, d])),
        Some(Protocol::Dallas(model)) => Key::Dallas(Dallas { model, rom: Rom(bytes) }),
        None => Key::Dallas(Dallas::of(Rom(bytes))),
    };
    What::New(New::Bare(key))
}

impl Contacts for ContactsDoor<'_> {
    async fn search(&mut self, is_on: bool) {
        self.station.finish().await;
        if is_on {
            // It gives power to the header too, which is more than to listen.
            self.station.start_as(Work::Search { seconds: Some(0) }, Effect::Changes);
        }
    }

    async fn found(&mut self) -> Option<[u8; 8]> {
        loop {
            match self.station.news().await {
                Came::Fact(Found::Ibutton(Touched::Device { rom, is_there: true })) => return Some(rom.0),
                Came::Fact(_) | Came::Progress(_) => {}
                Came::Over(ending) => {
                    self.station.failed(ending);
                    return None;
                }
            }
        }
    }

    fn start_reading(&mut self) {
        self.start(Work::Read(Which::Any));
    }

    fn read(&mut self) -> Option<contacts::Key> {
        loop {
            if let Touched::Key { key, .. } = self.look()? {
                self.work = None;
                let kind = KINDS.iter().find(|(_, protocol)| *protocol == key.protocol())?.0;
                let mut bytes = [0; 8];
                bytes.iter_mut().zip(key.bytes()).for_each(|(place, byte)| *place = *byte);
                return Some(contacts::Key { kind, bytes });
            }
        }
    }

    fn start_writing(&mut self, key: contacts::Key) {
        self.start(Work::Copy { what: new(key), over: None });
    }

    fn written(&mut self) -> Option<Result<(), NotWritten>> {
        loop {
            if let Touched::Ended(end) = self.look()? {
                let written = match end {
                    End::Copied(_) | End::MemoryCopied | End::Same => Ok(()),
                    End::NoChange | End::OtherKind => Err(NotWritten),
                    // It waits for one blank alone.
                    End::NoKey | End::Other => continue,
                };
                self.work = None;
                return Some(written);
            }
        }
    }

    fn emulate(&mut self, key: contacts::Key) {
        self.station.start(Work::Use { what: new(key), seconds: 0 });
    }

    fn stop(&mut self) {
        self.work = None;
        self.station.stop();
    }
}

impl<C: Contacts> Takes for ContactCommands<C> {
    fn needs(_: &Run) -> Option<Needs> {
        Some(Needs::IBUTTON)
    }
}

/// 5 V on the header until this is dropped, unless they were there before.
struct Powered<'p>(Option<&'p mut dyn Power>);

impl<'p> Powered<'p> {
    /// A key needs none, so without them the search goes on.
    async fn turn_on(power: &'p mut dyn Power, permit: &dyn Permit) -> Self {
        let mut powered = Self(None);
        if power.supply() != Supply::On {
            let _ = powered.0.insert(power).turn_on(permit).await;
        }
        powered
    }
}

impl Drop for Powered<'_> {
    fn drop(&mut self) {
        if let Some(power) = &mut self.0 {
            power.turn_off();
        }
    }
}

impl Doing<'_, Work> {
    pub async fn run<C: Contact>(&self, mut bench: Bench<'_, C>, power: &mut dyn Power, clock: &dyn Clock) {
        /// No area counts so far, so nothing of a screen is taken for ours.
        const NO_OPENING: u32 = u32::MAX;

        self.go(clock, || async {
            let _powered = match (&self.work, self.permit()) {
                (Work::Search { .. }, Some(permit)) => Some(Powered::turn_on(power, permit).await),
                _ => None,
            };
            let permit = self.permit().filter(|_| !matches!(self.work, Work::Search { .. }));
            let (stop, tell) = (self.stop(), self.tell());
            match &self.work {
                Work::Copy { .. } => bench.run_copying(&self.work, NO_OPENING, permit, stop, &tell).await,
                _ => bench.run(&self.work, NO_OPENING, permit, stop, &tell).await,
            }
        })
        .await;
    }
}
