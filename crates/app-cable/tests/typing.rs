// SPDX-License-Identifier: GPL-3.0-only

//! A text on its way to a computer that is not there, stroke by stroke.

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::RefCell,
    future::poll_fn,
    task::{Context, Poll, Waker},
};

use oxiflipper_app_cable::{Allowed, NoTyping, Step, Typing};
use oxiflipper_badusb::Layout;
use oxiflipper_design::Text;
use oxiflipper_hid::{Key, Keyboard as Keys, Lamps, Modifiers, Name, Report, UsbIdentity};
use oxiflipper_kit::{End, Right, Rights, STROKES, Stroke, Typed};
use oxiflipper_ports::{Gone, Keyboard, Me, NotReady, Permit};
use oxiflipper_pretend::{Device, Tasks};

struct Yes;
impl Permit for Yes {}

/// What the computer saw, and whether it is there.
#[derive(Default)]
struct Computer {
    since: Option<u64>,
    saw: Vec<Report>,
    is_resting: bool,
    is_used: bool,
    waiting: Vec<Waker>,
}

struct Wire<'c>(&'c RefCell<Computer>);

impl Keyboard for Wire<'_> {
    fn begin(&mut self, _: &Me, takes_over: bool) -> Result<(), NotReady> {
        if self.0.borrow().is_used && !takes_over { Err(NotReady::InUse(Text::of("oxi"))) } else { Ok(()) }
    }

    fn poll_computer(&mut self, cx: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>> {
        let mut computer = self.0.borrow_mut();
        if computer.since != known {
            return Poll::Ready(computer.since);
        }
        computer.waiting.push(cx.waker().clone());
        Poll::Pending
    }

    fn poll_send(&mut self, _: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>> {
        self.0.borrow_mut().saw.push(*report);
        Poll::Ready(Ok(()))
    }

    fn called(&self) -> Name<19> {
        Name::EMPTY
    }

    fn lamps(&self) -> Option<Lamps> {
        None
    }

    fn rest(&mut self) {
        self.0.borrow_mut().is_resting = true;
    }
}

fn is_there(computer: &RefCell<Computer>, since: Option<u64>) {
    let mut computer = computer.borrow_mut();
    computer.since = since;
    computer.waiting.drain(..).for_each(Waker::wake);
}

fn allowed(has_key: bool) -> Allowed {
    let rights = Rights::NONE.with(Right::Keyboard);
    let mut allowed = Allowed::new(rights, rights);
    allowed.set_key(has_key);
    allowed
}

/// As whoever runs the app does it.
async fn types(
    computer: &RefCell<Computer>,
    device: &Device,
    strokes: &[Stroke],
    count: u32,
) -> Result<Typed, NoTyping> {
    let mut wire = Wire(computer);
    let me = Me::Cable(UsbIdentity::default());
    let mut typing = Typing::begin(&mut wire, &Yes, &allowed(true), &me, false, &device.clock, &Layout::US, count)?;
    let mut last = 0;
    loop {
        match poll_fn(|cx| typing.poll(cx)).await {
            Step::Percent(percent) => {
                assert!(percent >= last);
                last = percent;
            }
            Step::Hungry { from, most } => {
                let left = &strokes[from as usize..];
                let given = most.min(left.len());
                typing.room()[..given].copy_from_slice(&left[..given]);
                typing.fed(given);
            }
            Step::Over(typed) => return Ok(typed),
        }
    }
}

fn press(modifiers: Modifiers, key: Key) -> Report {
    let mut keys = Keys { modifiers, ..Keys::default() };
    keys.keys.press(key);
    Report::Keyboard(keys)
}

fn pressed(computer: &RefCell<Computer>) -> Vec<Report> {
    let saw = std::mem::take(&mut computer.borrow_mut().saw);
    // One key at a time, and up again before the next.
    let (pairs, []) = saw.as_chunks::<2>() else { panic!("a key stayed down") };
    let one = |[down, up]: &[Report; 2]| {
        assert_eq!(*up, Report::Keyboard(Keys::default()));
        *down
    };
    pairs.iter().map(one).collect()
}

#[test]
fn a_text_is_typed_whole_in_the_order_of_the_app() {
    let (device, computer) = (Device::new(), RefCell::default());
    let mut strokes = vec![Stroke::Letter('a'); STROKES];
    strokes.extend([Stroke::Letter('A'), Stroke::Letter('é'), Stroke::Rest(1000), Stroke::Letter('\n')]);
    let result = RefCell::new(None);
    let count = strokes.len() as u32;
    let mut tasks = Tasks::new();
    tasks.add(async { *result.borrow_mut() = Some(types(&computer, &device, &strokes, count).await) });
    tasks.run_for(&device.clock, 1000);
    is_there(&computer, Some(1000));
    tasks.run_for(&device.clock, 499);
    assert!(computer.borrow().saw.is_empty(), "it only just found the keyboard");
    tasks.run_for(&device.clock, 1);
    let mut wanted = vec![press(Modifiers::NONE, Key::A); STROKES];
    wanted.push(press(Modifiers::LEFT_SHIFT, Key::A));
    assert_eq!(pressed(&computer), wanted);
    tasks.run_for(&device.clock, 1000);
    assert_eq!(pressed(&computer), [press(Modifiers::NONE, Key::ENTER)]);
    drop(tasks);
    assert_eq!(result.take(), Some(Ok(Typed { end: End::Whole, count, left_out: 1 })));
    assert!(computer.borrow().is_resting);
}

#[test]
fn a_text_does_not_go_on_at_another_computer() {
    let strokes = [Stroke::Letter('a'), Stroke::Rest(1000), Stroke::Letter('b')];
    for (comes, leaves, wanted) in [
        (Some(0), Some(None), Typed { end: End::Lost, count: 2, left_out: 0 }),
        (Some(0), Some(Some(700)), Typed { end: End::Lost, count: 2, left_out: 0 }),
        (None, None, Typed { end: End::Lost, count: 0, left_out: 0 }),
    ] {
        let (device, computer) = (Device::new(), RefCell::default());
        let result = RefCell::new(None);
        let mut tasks = Tasks::new();
        tasks.add(async { *result.borrow_mut() = Some(types(&computer, &device, &strokes, 3).await) });
        is_there(&computer, comes);
        tasks.run_for(&device.clock, 700);
        if let Some(since) = leaves {
            is_there(&computer, since);
        }
        tasks.run_for(&device.clock, 120_000);
        drop(tasks);
        assert_eq!(result.take(), Some(Ok(wanted)));
    }
}

#[test]
fn nothing_is_typed_by_itself_or_in_the_place_of_another() {
    let (device, computer) = (Device::new(), RefCell::new(Computer { is_used: true, ..Computer::default() }));
    let mut wire = Wire(&computer);
    let me = Me::Cable(UsbIdentity::default());
    let mut begin = |has_key, takes_over| {
        Typing::begin(&mut wire, &Yes, &allowed(has_key), &me, takes_over, &device.clock, &Layout::US, 1).err()
    };
    assert_eq!(begin(false, true), Some(NoTyping::NotAllowed));
    assert_eq!(begin(true, false), Some(NoTyping::NotReady(NotReady::InUse(Text::of("oxi")))));
    assert_eq!(begin(true, true), None);
}
