// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_operations::Settings;
use oxiflipper_ports::Tone;

use crate::bench::Bench;

/// What sounded, as the recordings say it.
pub fn what_sounded(bench: &Bench) -> Vec<String> {
    let say = |tone: &Option<Tone>| match tone {
        Some(Tone { pitch, .. }) => format!("sound {}.{:02}", pitch / 100, pitch % 100),
        None => "silence".into(),
    };
    bench.room.device.speaker.played().iter().map(say).collect()
}

#[test]
fn it_is_as_loud_as_the_person_chose() {
    let mut bench = Bench::new();
    let settings = Settings { volume: 40, ..Settings::default() };
    bench.room.calls.turns.know(settings);
    bench.ask("buzzer freq 440");
    let tones = [Some(Tone { pitch: 44_000, volume: 40 }), None];
    assert_eq!(bench.room.device.speaker.played(), tones);

    for (quiet, says) in [
        (Settings { is_silent: true, ..settings }, "Flipper is in stealth mode."),
        (Settings { volume: 0, ..settings }, "Sound is disabled in settings."),
    ] {
        bench.room.calls.turns.know(quiet);
        let said = bench.ask("buzzer freq 440");
        assert!(said.starts_with(says), "{said:?}");
    }
    assert_eq!(bench.room.device.speaker.played(), tones);
}
