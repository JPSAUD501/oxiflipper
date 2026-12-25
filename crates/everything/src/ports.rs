// SPDX-License-Identifier: GPL-3.0-only

use core::ops::{ControlFlow, Range};

use oxiflipper_files::{Data, Field, Line, Part, Piece, Place as TextPlace};
use oxiflipper_ports::{
    Card, Clock, Desk, Emitter, Files, Folder, Listed, Listening, Path, Permit, Saving, Sender, Settings, Slot, Stop,
    Stored, WakerSlot, serve,
};
use oxiflipper_signal::{Carrier, Pulse, Source};
use oxiflipper_storage::{File, Place};

use crate::{future, wait};

pub fn call() {
    // One for the job in front and one for the link. An area that needs another has it while it is open.
    resident![[Desk; 2]];
    keep![Desk::new, Desk::default, Desk::poll_ask, Desk::give_up, answer];
    keep![Folder::new, Folder::itself, Folder::path, Path::folder, Path::rest];
    keep![Files::new, open, create, stat, list, read, read_text, write, shorten, make_folder, delete, rename, replace];
    keep![save, save_more, save_text, save_copy, save_pieces, save_read, finish, drop::<Saving<'_>>];
    keep![Slot::new, mount, unmount, space];
    keep![until, sleep, within];
    keep![Listening::new, hear, drop::<Listening<'_>>];
    keep![sender, play];
    keep![Settings::new, Settings::load::<Kept>, Settings::keep::<Kept>];
    keep![Stop::new, Stop::let_go, Stop::stop, Stop::is_wanted, Stop::is_stopped, race];
    keep![WakerSlot::new, WakerSlot::register, WakerSlot::wake];
}

fn answer(storage: &mut crate::storage::Files, desks: &[&Desk], clock: &dyn Clock) {
    future(serve(storage, desks, clock));
}

fn open(files: &mut Files<'_>, path: Path<'_>) {
    future(files.open(path));
}

fn create(files: &mut Files<'_>, path: Path<'_>) {
    future(files.create(path));
}

fn stat(files: &mut Files<'_>, path: Path<'_>) {
    future(files.stat(path));
}

fn list(files: &mut Files<'_>, folder: Path<'_>, from: Place, each: fn(Listed<'_>) -> ControlFlow<()>) {
    future(files.list(folder, from, each));
}

fn read(files: &mut Files<'_>, file: &mut File, at: u64, into: &mut [u8]) {
    future(files.read(file, at, into));
}

fn read_text(files: &mut Files<'_>, file: &mut File, from: TextPlace, each: fn(Part<'_>) -> ControlFlow<u8>) {
    future(files.read_text(file, from, each));
}

fn write(files: &mut Files<'_>, file: &mut File, at: u64, bytes: &[u8]) {
    future(files.write(file, at, bytes));
}

fn shorten(files: &mut Files<'_>, file: &mut File, size: u64) {
    future(files.shorten(file, size));
}

fn make_folder(files: &mut Files<'_>, path: Path<'_>) {
    future(files.make_folder(path));
}

fn delete(files: &mut Files<'_>, path: Path<'_>) {
    future(files.delete(path));
}

fn rename(files: &mut Files<'_>, from: Path<'_>, to: Path<'_>) {
    future(files.rename(from, to));
}

fn replace(files: &mut Files<'_>, from: Path<'_>, to: Path<'_>) {
    future(files.replace(from, to));
}

fn save(files: &mut Files<'_>, path: Path<'_>) {
    future(files.save(path));
}

fn save_more(saving: &mut Saving<'_>, bytes: &[u8]) {
    future(saving.write(bytes));
}

fn save_text(saving: &mut Saving<'_>, lines: &[Line<'_>]) {
    future(saving.write_text(lines.iter().copied()));
}

fn save_copy(saving: &mut Saving<'_>, file: &mut File, range: Range<u64>) {
    future(saving.copy(file, range));
}

fn save_pieces(saving: &mut Saving<'_>, old: &mut File, mut pieces: &mut dyn Iterator<Item = Piece<'_>>) {
    future(saving.write_pieces(old, &mut pieces));
}

fn save_read(saving: &mut Saving<'_>, file: &mut File, at: u64, into: &mut [u8]) {
    future(saving.read(file, at, into));
}

fn finish(saving: Saving<'_>) {
    future(saving.finish());
}

fn mount(slot: &mut Slot<'_>) {
    future(slot.mount());
}

fn unmount(slot: &mut Slot<'_>) {
    future(slot.unmount());
}

fn space(slot: &mut Slot<'_>) {
    future(slot.space());
}

fn until(clock: &dyn Clock, moment: u64) {
    future(clock.until(moment));
}

fn sleep(clock: &dyn Clock, milliseconds: u64) {
    future(clock.sleep(milliseconds));
}

fn within(clock: &dyn Clock, milliseconds: u64) {
    future(clock.within(milliseconds, || wait(())));
}

fn hear(listening: &mut Listening<'_>, into: &mut [Pulse]) {
    future(listening.hear(into));
}

fn sender(emitter: &mut dyn Emitter, permit: &Allowed, stop: &Stop) {
    core::hint::black_box(Sender::new(emitter, permit, stop));
}

fn play(sender: &mut Sender<'_>, carrier: Carrier, signal: &mut Signal) {
    future(sender.play(carrier, signal));
}

fn race(stop: &Stop) {
    future(stop.race(|| wait(())));
}

struct Allowed;

impl Permit for Allowed {}

struct Signal;

impl Source for Signal {
    type Error = u8;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, u8> {
        wait(pulses).await;
        wait(Ok(1)).await
    }
}

/// The least that an area can keep. What it does with its fields is in its own crate.
#[derive(Default)]
struct Kept(u32);

impl Stored for Kept {
    const NAME: &str = "kept";

    fn read(&mut self, field: Field<'_>) {
        self.0 = field.value.numbers().one().unwrap_or(self.0);
    }

    fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        core::iter::once(Line::Field("Number", Data::Number(self.0)))
    }
}
