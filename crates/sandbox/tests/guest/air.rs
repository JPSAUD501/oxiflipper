// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card may do with the infrared light and the radio.

use oxiflipper_calls::{OnAir, Request, Rest, Row};
use oxiflipper_kit::{
    Ban, Lasts, Part, Pin, Radio, Refusal, Right, Rights,
    signal::{Carrier, Pulse},
};

use super::{
    driver::{Asked, asked, play},
    *,
};

const RADIO: Rights = Rights::NONE.with(Right::Radio);
const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };
const NO_KEY: Result<(), Refusal> = Err(Refusal::NotAllowed(Ban::Key));
const MAKE: OnAir<'static> = OnAir::MakeInfrared { carrier: CARRIER, lasts: Lasts::UntilStopped };
const MIRROR: OnAir<'static> = OnAir::Mirror(Some(Pin::C3));

fn air(ask: OnAir<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::OnAir(Rest::FOLLOWS), ask, answer)
}

fn file(file: &str) -> OnAir<'_> {
    OnAir::SendFile { file, radio: Radio::Chosen, lasts: Lasts::Once }
}

fn no(right: Right) -> Result<(), Refusal> {
    Err(Refusal::NotAllowed(Ban::Right(right)))
}

#[test]
fn a_radio_takes_a_right_and_a_key_whatever_the_app_says() {
    let mut keep = [0; 8];
    let length = write(&mut keep, |to| to.put(Request::KeepSending(Part::Infrared)));
    let keep = |answer| (keep[..length].to_vec(), answer);
    let casa = file("/ext/nfc/Casa.nfc");
    let events = vec![
        // Without a key it only listens.
        (
            Event::Wake,
            vec![
                air(OnAir::ListenInfrared, Ok(())),
                air(MAKE, NO_KEY),
                air(casa, NO_KEY),
                air(MIRROR, no(Right::Pins)),
                keep(NO_KEY),
            ],
        ),
        // With one it sends one signal, but no file that it could not read.
        (
            OK,
            vec![
                air(file("/ext/apps_data/other/secret.txt"), Err(Refusal::File(Trouble::NotAllowed))),
                air(file("old.txt"), Ok(())),
                air(casa, NO_KEY),
                keep(NO_KEY),
            ],
        ),
        // It is still the same key as it comes up.
        (Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true }, vec![air(casa, NO_KEY)]),
        (
            OK,
            vec![
                keep(Ok(())),
                air(casa, NO_KEY),
                air(OnAir::MaySend { frequency: 1 }, Err(Refusal::NotPossible)),
                air(OnAir::MaySend { frequency: 433_920_000 }, Err(Refusal::Broken)),
            ],
        ),
        // From now on infrared goes out without one, and nothing else does.
        (Event::Wake, vec![air(MAKE, Ok(())), air(casa, NO_KEY)]),
    ];
    let done = play(&Room::new(), RADIO, RADIO, Action::press("Send").sends(), events);
    let sent = [
        format!("{:?}", OnAir::ListenInfrared),
        format!("{:?}", file("apps_data/mine/old.txt")),
        format!("{:?}", Part::Infrared),
        format!("{:?}", OnAir::MaySend { frequency: 433_920_000 }),
        format!("{MAKE:?}"),
    ];
    assert_eq!(done, sent);

    // The package names the right, and the person did not give it: it hears nothing, and a key still sends.
    let asks = vec![air(OnAir::ListenInfrared, no(Right::Radio)), air(MAKE, Ok(())), air(MIRROR, no(Right::Pins))];
    let done = play(&Room::new(), RADIO, Rights::NONE, Action::press("Send").sends(), vec![(OK, asks)]);
    assert_eq!(done, [format!("{MAKE:?}")]);
}

#[test]
fn an_app_gives_pulses_and_nothing_else_for_them() {
    let given = |count: usize, more: &'static [u8]| -> Step {
        Box::new(move |desk, _| {
            let pulses = vec![Pulse::high(350); count];
            let length = write(desk, |to| {
                to.put(Row::new(&pulses).expect("it is short"));
                to.raw(more);
            });
            left(Call::Next, length)
        })
    };
    let room = Room::new();
    let screen = Screen::new();
    let play = |step| {
        let window = &Window::shut();
        let mut guest = Guest::new(script(vec![step]), room.home(), &room.served, Mute, Mute, &screen, window);
        let mut into = [Pulse::low(0); 8];
        let (end, pulses) = room.run(comes(&mut guest, window.pulses(Part::SubGhz, &mut into)));
        end.map(|_| pulses.map(<[Pulse]>::to_vec))
    };
    assert_eq!(play(given(8, &[])), Ok(Some(vec![Pulse::high(350); 8])));
    assert_eq!(play(given(0, &[])), Ok(Some(vec![])));
    assert_eq!(play(given(9, &[])), Err(End::Nonsense));
    assert_eq!(play(given(3, &[1])), Err(End::Nonsense));
}

/// A key sends one signal, and one that is long comes in pieces.
#[test]
fn a_signal_in_pieces_takes_one_key() {
    let lengths = [300; 4];
    let piece = |goes_on, answer| {
        let lengths = Row::new(&lengths).expect("four are few");
        air(OnAir::SendRaw { carrier: CARRIER, lengths, lasts: Lasts::Once, goes_on }, answer)
    };
    let events = vec![
        (Event::Wake, vec![piece(true, NO_KEY)]),
        (OK, vec![piece(true, Ok(())), piece(true, Ok(())), piece(false, Ok(())), piece(true, NO_KEY)]),
    ];
    assert_eq!(play(&Room::new(), RADIO, RADIO, Action::press("Send").sends(), events).len(), 3);
}
