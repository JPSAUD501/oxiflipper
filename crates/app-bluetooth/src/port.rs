// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, convert::Infallible, future::poll_fn};

use embassy_futures::select::{Either3, select3};
use oxiflipper_calls::{OnBluetooth, REQUEST, Writer, answer_bluetooth, put_no_news};
use oxiflipper_kit::{Part, Refusal};
use oxiflipper_sandbox::{Act, Can, Drivers, Window, serve};

use crate::{AppBluetooth, Radio};

/// The side of the app.
struct Port<'b, 'a, R: Radio>(&'b RefCell<AppBluetooth<'a, R>>);

impl<R: Radio> Drivers for Port<'_, '_, R> {
    const CAN: Can = Can::BLUETOOTH;

    async fn stop(&mut self, part: Part) {
        self.0.borrow_mut().stop(part);
    }

    async fn bluetooth(&mut self, ask: OnBluetooth<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let bluetooth = &mut *self.0.borrow_mut();
        // The window only lets through what has the key that it takes.
        bluetooth.set_key(true);
        answer_bluetooth(bluetooth, ask, to)
    }
}

impl<R: Radio> AppBluetooth<'_, R> {
    /// Does what the app behind this window asks for, and tells it what comes of it, for as long as the app is open.
    pub async fn serve(bluetooth: &RefCell<Self>, window: &Window) -> Infallible {
        let mut person = |act| match act {
            Act::Locks(is_locked) => bluetooth.borrow_mut().set_locked(is_locked),
            Act::Leaves(how) => bluetooth.borrow_mut().leave(how),
            Act::Key(_) => {}
        };
        let news = async {
            loop {
                let next = poll_fn(|cx| bluetooth.borrow_mut().next(cx));
                if let Some(told) = window.idle(next).await {
                    window.tell(&bluetooth.borrow().news(told), put_no_news);
                }
            }
        };
        let (mut port, mut room) = (Port(bluetooth), [0; REQUEST]);
        match select3(window.watch(&mut person), serve(window, &mut port, &mut room), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }
}
