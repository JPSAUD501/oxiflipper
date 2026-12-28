// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_infrared::{Decoder, Message, Protocol, SILENCE, Signal};
use oxiflipper_pretend::Play;
use oxiflipper_signal::{Decoder as _, Encoder as _, Level, Pulse};
use oxiflipper_storage::Fault;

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

#[test]
fn a_file_that_the_card_does_not_take_whole_says_where_it_ended_and_why() {
    let mut bench = Bench::new();
    let data = PULSES.map(|length| length.to_string()).join(" ");
    let lights = (0..30).map(|number| {
        format!("#\nname: Light_{number}\ntype: raw\nfrequency: 38000\nduty_cycle: 0.330000\ndata: {data}\n")
    });
    let file = "Filetype: IR signals file\nVersion: 1\n".to_owned() + &lights.collect::<String>();
    let (mut unsaved, mut unwritten) = (0, 0);
    for writes in 0.. {
        bench.put("lights.ir", file.as_bytes());
        bench.room.device.card.fail_after(writes, Fault::Damaged);
        let said = bench.ask("ir decode /ext/lights.ir /ext/out.ir");
        bench.room.device.card.heal();
        if said.contains("File successfully decoded.") {
            break;
        }
        assert!(said.contains("It did not work: "), "{said}");
        if let Some((_, light)) = said.split_once("Failed to save signal: \"Light_") {
            let (name, rest) = light.split_once('"').expect("it ends");
            assert!(rest.starts_with(&format!(" index: {name}\r\n")), "{said}");
            unsaved += 1;
        }
        unwritten += usize::from(said.contains("Failed to write to the output file: \"/ext/out.ir\"\r\n"));
    }
    assert!(unsaved > 0 && unwritten > 0, "{unsaved} {unwritten}");
}
