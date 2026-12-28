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
fn a_card_that_fails_says_why_and_which_signal_it_was() {
    let mut bench = Bench::new();
    let lengths = " 100 200".repeat(500);
    let signal = |name: &str| {
        format!("name: {name}\ntype: raw\nfrequency: 38000\nduty_cycle: 0.330000\ndata:{lengths} 100\n#\n")
    };
    let many: String = (1..=12).map(|number| signal(&format!("Key {number}"))).collect();
    bench.put("many.ir", format!("Filetype: IR signals file\nVersion: 1\n#\n{many}").as_bytes());
    bench.put("one.ir", format!("Filetype: IR signals file\nVersion: 1\n#\n{}", signal("Key")).as_bytes());
    let card = bench.room.device.card.clone();

    let whole = ["one", "many"].map(|name| {
        let said = bench.ask(&format!("ir decode /ext/{name}.ir /ext/new.ir"));
        assert!(said.ends_with("File successfully decoded.\r\n\r\n>: "), "{said}");
        card.file("new.ir").expect("it was made")
    });

    // However late it fails, there is a sentence for it, and a file that is whole: the one from before, or the new one
    // when only the last of the work is still to be done.
    let mut sentences = [false; 2];
    let mut decode = |bench: &mut Bench, name: &str, why: &str| {
        let said = bench.ask(&format!("ir decode /ext/{name}.ir /ext/new.ir"));
        if said.contains("successfully") {
            return true;
        }
        let has = [
            said.contains("Failed to save signal: \"Key") && said.contains(" of the file\r\n"),
            said.contains("Failed to write to the output file: \"/ext/new.ir\"\r\n"),
        ];
        assert!(said.ends_with(&format!("\r\nIt did not work: {why}\r\n\r\n>: ")), "{said}");
        assert_eq!(has.iter().filter(|has| **has).count(), 1, "{said}");
        assert!(bench.room.device.card.file("new.ir").is_some_and(|file| whole.contains(&file)));
        sentences.iter_mut().zip(has).for_each(|(all, has)| *all |= has);
        false
    };
    for name in ["many", "one"] {
        for (fault, why) in [(Fault::Gone, "there is no SD card"), (Fault::Damaged, "the card cannot be read")] {
            let is_well = (1..600).any(|writes| {
                card.fail_after(writes, fault);
                let is_well = decode(&mut bench, name, why);
                card.heal();
                // The person puts it in again.
                bench.put("new.ir", &whole[1]);
                is_well
            });
            assert!(is_well);
        }
        let is_well = (0..64).any(|left| {
            bench.put("much", &vec![0; (card.free() - left * 4_096) as usize]);
            let is_well = decode(&mut bench, name, "the card is full");
            bench.put("much", b"");
            bench.put("new.ir", &whole[1]);
            is_well
        });
        assert!(is_well);
    }
    assert_eq!(sentences, [true; 2]);
}
