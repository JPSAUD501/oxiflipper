// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_infrared::{Decoder, Message, Protocol, SILENCE, Signal};
use oxiflipper_pretend::Play;
use oxiflipper_signal::{Decoder as _, Encoder as _, Level, Pulse};

use crate::bench::Bench;

/// What no protocol knows.
const PULSES: [u32; 7] = [9_000, 4_500, 560, 1_690, 560, 40_000, 560];

/// A button that is held for a moment, and then light that is no remote, for whoever listens now.
pub fn hears_a_remote(bench: &mut Bench, line: &str) {
    let ear = bench.room.device.ear.clone();
    if !ear.is_listening() {
        return;
    }
    if line != "ir rx raw\r" {
        let nec = Message::new(Protocol::Nec, 4, 8).expect("it fits");
        let mut code = Signal::Known(nec).play(false);
        ear.give(code.by_ref());
        code.again();
        ear.give(code);
        ear.give_silence();
        bench.wait(1);
    }
    let levels = [Level::High, Level::Low].into_iter().cycle();
    ear.give([Pulse::low(SILENCE + 1)]);
    ear.give(PULSES.into_iter().zip(levels).map(|(length, level)| Pulse::new(level, length)));
    ear.give_silence();
    bench.wait(1);
}

fn what(play: &Play) -> String {
    let mut decoder = Decoder::default();
    let known = play.pulses.iter().find_map(|pulse| decoder.feed(*pulse)).or_else(|| decoder.silence());
    if let Some(found) = known {
        let message = found.message;
        return format!("send {} {:#x} {:#x}", message.protocol().name(), message.address(), message.command());
    }
    let light: Vec<_> = play.pulses.iter().skip_while(|pulse| pulse.level() == Level::Low).collect();
    let sum: u32 = light.iter().map(|pulse| pulse.length()).sum();
    format!("send light {} {} {} {sum}", play.carrier.frequency, play.carrier.duty / 10_000, light.len())
}

/// Everything that the diode did, as the recordings say it.
pub fn what_went_out(bench: &Bench) -> Vec<String> {
    bench.room.device.emitter.plays().iter().map(what).collect()
}
