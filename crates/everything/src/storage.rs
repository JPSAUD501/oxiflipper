// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_storage::{
    Entry, Fault, File, Name, Place, Save, Storage,
    sd::{Card, Identity, Line, Pace, Slot},
};

use crate::{future, wait};

pub type Files = Storage<Card<Bus>>;

pub fn call() {
    // The card is there for as long as the device is on.
    resident![Files];
    keep![Card::<Bus>::new, Files::new, Files::card, Files::set_now, Files::system, Card::<Bus>::identity];
    keep![mount, unmount, rest, stat, list, make_folder, delete, rename, replace, space, label, set_label, format];
    keep![open, create, read, write, shorten, File::size, save, save_more, save_read, Save::<Card<Bus>>::size, finish];
    keep![Place::number, Place::at, letters, Name::text, Name::is, <Name<'_> as core::fmt::Display>::fmt];
    keep![Identity::maker, Identity::brand, Identity::product, Identity::revision, Identity::serial, Identity::made];
}

pub struct Bus;

impl Slot for Bus {
    type Line<'a> = Bus;

    async fn select(&mut self, pace: Pace) -> Bus {
        wait(pace).await;
        Bus
    }

    async fn wake(&mut self) {
        wait(()).await;
    }

    async fn power_cycle(&mut self) {
        wait(()).await;
    }

    async fn wait(&mut self, micros: u32) {
        wait(micros).await;
    }
}

impl Line for Bus {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Fault> {
        wait(bytes).await;
        wait(Ok(())).await
    }

    async fn read(&mut self, into: &mut [u8]) -> Result<(), Fault> {
        wait(into).await;
        wait(Ok(())).await
    }

    async fn wait(&mut self, micros: u32) {
        wait(micros).await;
    }

    async fn step_aside(&mut self, micros: u32) {
        wait(micros).await;
    }
}

fn mount(files: &mut Files) {
    future(files.mount());
}

fn unmount(files: &mut Files) {
    future(files.unmount());
}

fn rest(files: &mut Files) {
    future(files.rest());
}

fn stat(files: &mut Files, path: &str) {
    future(files.stat(path));
}

fn list(files: &mut Files, path: &str, from: Place, each: &mut dyn FnMut(Entry<'_>) -> ControlFlow<()>) {
    future(files.list(path, from, each));
}

fn make_folder(files: &mut Files, path: &str) {
    future(files.make_folder(path));
}

fn delete(files: &mut Files, path: &str) {
    future(files.delete(path));
}

fn rename(files: &mut Files, from: &str, to: &str) {
    future(files.rename(from, to));
}

fn replace(files: &mut Files, from: &str, to: &str) {
    future(files.replace(from, to));
}

fn space(files: &mut Files) {
    future(files.space());
}

fn label(files: &mut Files) {
    future(files.label());
}

fn set_label(files: &mut Files, label: &str) {
    future(files.set_label(label));
}

fn format(files: &mut Files, label: &str, serial: u32, progress: &mut dyn FnMut(u8)) {
    future(files.format(label, serial, progress));
}

fn open(files: &mut Files, path: &str) {
    future(files.open(path));
}

fn create(files: &mut Files, path: &str) {
    future(files.create(path));
}

fn read(files: &mut Files, file: &mut File, at: u64, into: &mut [u8]) {
    future(files.read(file, at, into));
}

fn write(files: &mut Files, file: &mut File, at: u64, bytes: &[u8]) {
    future(files.write(file, at, bytes));
}

fn shorten(files: &mut Files, file: &mut File, size: u64) {
    future(files.shorten(file, size));
}

fn save(files: &mut Files, path: &str) {
    future(files.save(path));
}

fn save_more(save: &mut Save<'_, Card<Bus>>, bytes: &[u8]) {
    future(save.write(bytes));
}

fn save_read(save: &mut Save<'_, Card<Bus>>, file: &mut File, at: u64, into: &mut [u8]) {
    future(save.read(file, at, into));
}

fn finish(save: Save<'_, Card<Bus>>) {
    future(save.finish());
}

fn letters(name: &Name<'_>) {
    crate::iterator(name.letters());
}
