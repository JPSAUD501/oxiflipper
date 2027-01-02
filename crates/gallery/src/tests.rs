// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Canvas, Color, Fit, Frame,
    theme::{Alphabet, Face, Form, Theme},
};

use super::*;

fn gallery(screen: Screen) -> Gallery {
    Gallery::new(Turn::Landscape, Language::English).show(screen)
}

fn screen(gallery: &Gallery) -> Option<&Screen> {
    gallery.shell.app().stack.last()
}

#[test]
fn a_slow_ok_opens_too() {
    let mut gallery = gallery(Screen::Files { selected: 3 });
    gallery.down(Key::Ok);
    assert!(matches!(screen(&gallery.after(600)), Some(Screen::Thing(Thing { number: Some(4), .. }))));
}

#[test]
fn everything_known_about_a_thing_can_be_reached_from_its_row() {
    for (index, thing) in FAVORITES.into_iter().enumerate() {
        let mut keys = vec![Key::Down; index];
        keys.extend(match thing.kind {
            Kind::Gate | Kind::Card => &[Key::Ok, Key::Down][..],
            Kind::Tv => &[Key::Ok, Key::Ok, Key::Ok, Key::Up, Key::Ok],
            Kind::Air => &[Key::Ok, Key::Ok, Key::Up, Key::Ok],
        });
        let gallery =
            keys.iter().fold(self::gallery(Screen::Home { tab: 1 }), |gallery, key| gallery.press(&[*key]).after(300));
        let is_there =
            matches!(screen(&gallery), Some(Screen::Facts { about: About::Thing(about), .. }) if *about == thing);
        assert!(is_there, "{thing:?}: {:?}", screen(&gallery));
        let deleting = gallery.press(&[Key::Ok, Key::Up, Key::Ok]);
        assert!(matches!(screen(&deleting), Some(Screen::Delete { .. })), "{thing:?}");
    }
}

#[test]
fn a_favorite_stays_where_it_was_put() {
    let edit = |keys: &[Key]| gallery(Screen::Edit { about: About::Thing(TV), selected: 1 }).press(keys);
    let order = |gallery: &Gallery| gallery.shell.app().favorites.clone();
    assert_eq!(order(&edit(&[Key::Ok, Key::Ok])), FAVORITES);
    let up = [Key::Down, Key::Ok, Key::Up, Key::Up];
    let moved = edit(&up).press(&[Key::Ok]);
    assert_eq!(order(&moved)[..4], [TV, GATE, BADGE, AIR]);
    assert_eq!(order(&edit(&up).press(&[Key::Back])), FAVORITES);
    // Home is on the thing that was moved, and not on the one that is now in its place.
    let selected = |gallery: Gallery| gallery.shell.app().selected[1];
    assert_eq!((selected(moved), selected(edit(&up).press(&[Key::Back]))), (0, 2));
}

#[test]
fn a_long_name_goes_by_once_for_the_same_thing() {
    let long: Thing = thing(
        "Backup_2023_old_remotes_of_the_beach_house_and_the_farm_that_nobody_uses_front_gate_left_side_copy_2.sub",
        "",
        Icon::Gate,
        Kind::Gate,
    );
    let offers = |gallery: &Gallery| gallery.draw().offers(Touch::Hold(Key::Ok));
    let read = gallery(Screen::Thing(long));
    assert!(!offers(&read));
    let mut sent = read.after(10_000);
    sent.down(Key::Ok);
    sent = sent.after(600);
    sent.up(Key::Ok);
    assert!(matches!(screen(&sent), Some(Screen::Sent(_))) && offers(&sent));
    let back = sent.after(1500);
    assert!(matches!(screen(&back), Some(Screen::Thing(_))) && offers(&back));
    // Another person may have it in the hand after the lock.
    assert!(!offers(&back.hold(Key::Back).press(&[Key::Back])));
}

#[test]
fn a_password_does_not_show_again_after_the_quick_panel() {
    let password = |keys: &[Key]| gallery(Screen::Password).press(keys);
    let hidden = password(&[Key::Ok]).after(1500);
    let back = password(&[Key::Ok]).after(1500).hold(Key::Back).press(&[Key::Back]);
    assert!(back.draw() == hidden.draw());
}

#[test]
fn a_key_of_the_remote_does_what_the_picture_says() {
    let more = || gallery(Screen::Tv { thing: TV, layer: Layer::More, next: None, pressed: None, is_sending: false });
    // Mute is still there for a moment after Power.
    let quick = more().press(&[Key::Up]).after(100).press(&[Key::Left]);
    assert!(matches!(
        screen(&quick),
        Some(Screen::Tv { layer: Layer::More, pressed: Some(Key::Left), next: Some(Layer::Volume), .. })
    ));
    assert!(matches!(screen(&more().hold(Key::Ok)), Some(Screen::Buttons { .. })));
    // Down was for the arrows until just now, and it is the volume from here on.
    let after = |pause| more().press(&[Key::Up]).after(pause);
    let sends = |mut gallery: Gallery| {
        gallery.down(Key::Down);
        gallery.shell.order(|_| Some(1)).is_some()
    };
    assert!(!sends(after(220)) && sends(after(600)));
}

/// Presses a key, and says whether the device sent something for it.
fn commands(gallery: &mut Gallery, key: Key) -> bool {
    gallery.down(key);
    let is_command = gallery.shell.order(|_| Some(1)).is_some();
    gallery.up(key);
    is_command || gallery.shell.order(|_| Some(1)).is_some()
}

#[test]
fn every_key_of_a_remote_sends_one_command() {
    let air = || Screen::Air { thing: AIR, pressed: None };
    let tv = |layer| Screen::Tv { thing: TV, layer, next: None, pressed: None, is_sending: false };
    let arrows = [Key::Up, Key::Down, Key::Left, Key::Right];
    let sends = |screen: Screen, key| {
        let mut gallery = gallery(screen);
        let is_command = commands(&mut gallery, key);
        assert!(!gallery.shell.may_send());
        (is_command, gallery.shell.order(|_| Some(1)).is_some())
    };
    for key in arrows {
        assert_eq!(sends(air(), key), (true, false));
        assert_eq!(sends(tv(Layer::Volume), key), (true, false));
    }
    let more = |selected| Screen::AirMore { thing: AIR, selected, is_sent: false };
    assert_eq!([0, 1].map(|row| sends(more(row), Key::Ok)), [(true, false); 2]);
    for key in [Key::Left, Key::Right, Key::Ok] {
        assert_eq!(sends(more(2), key), (true, false));
    }
    // It only brings up other keys, or something to read.
    for screen in [air(), more(3), tv(Layer::Volume)] {
        assert_eq!(sends(screen, Key::Ok), (false, false));
    }
    assert_eq!(sends(Screen::Home { tab: 1 }, Key::Down), (false, false));
    // Nobody took it, and then something else came.
    let late: [fn(Gallery) -> Gallery; 2] = [Gallery::asked, |gallery| gallery.after(10)];
    for then in late {
        let mut gallery = gallery(air());
        gallery.down(Key::Up);
        assert!(!then(gallery).shell.order(|_| Some(1)).is_some());
    }
}

/// The person was still looking at the panel when the second key went down.
#[test]
fn a_key_pressed_over_the_panel_sends_nothing_under_it() {
    let tv = Screen::Tv { thing: TV, layer: Layer::Volume, next: None, pressed: None, is_sending: false };
    let screens = [
        (Screen::Buttons { thing: TV, selected: 0, sent: Sent::Nothing }, Key::Ok),
        (tv, Key::Up),
        (Screen::Air { thing: AIR, pressed: None }, Key::Down),
    ];
    for (screen, key) in screens {
        let is_sending = |gallery: &mut Gallery| gallery.shell.order(|_| Some(1)).is_some() || gallery.shell.may_send();
        let mut gallery = gallery(screen).hold(Key::Back);
        gallery.down(Key::Back);
        gallery = gallery.after(60);
        gallery.down(key);
        for _ in 0..100 {
            gallery = gallery.after(10);
            assert!(!is_sending(&mut gallery), "{key:?} on {:?}", self::screen(&gallery));
        }
        gallery.up(Key::Back);
        gallery.up(key);
        assert!(!gallery.shell.is_locked() && !is_sending(&mut gallery));
    }
}

/// The arrows of a remote come back as Back goes down, and the next key was for what was there before.
#[test]
fn a_key_pressed_with_back_sends_nothing_from_the_keys_that_it_brings() {
    for layer in [Layer::More, Layer::Arrows] {
        for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
            let mut gallery = gallery(Screen::Tv { thing: TV, layer, next: None, pressed: None, is_sending: false });
            gallery.down(Key::Back);
            gallery = gallery.after(60);
            gallery.down(key);
            for _ in 0..100 {
                assert!(!gallery.shell.order(|_| Some(1)).is_some(), "{key:?}");
                gallery = gallery.after(10);
            }
            gallery.up(Key::Back);
            gallery.up(key);
            assert!(commands(&mut gallery, key), "{key:?}");
        }
    }
}

/// It says nothing about the picture that is there by the time it speaks.
#[test]
fn a_key_sends_what_it_was_pressed_for_or_nothing() {
    // Right was pressed where it does nothing, and then Down goes to the mode.
    let mut quick = gallery(Screen::AirMore { thing: AIR, selected: 1, is_sent: false });
    let mut count = 0;
    for key in [Key::Ok, Key::Right, Key::Down] {
        quick.down(key);
        count += u32::from(quick.shell.order(|_| Some(1)).is_some());
        quick = quick.after(if key == Key::Ok { 50 } else { 0 });
    }
    for _ in 0..100 {
        quick = quick.after(10);
        count += u32::from(quick.shell.order(|_| Some(1)).is_some());
    }
    assert_eq!(count, 1);
    // The key goes down while the name goes by, and the arrow comes under it.
    let names = "Ar condicionado do quarto das meninas, lado norte, perto da janela, controle novo";
    let long = thing(names, names, Icon::Air, Kind::Air);
    let mut early = gallery(Screen::Air { thing: long, pressed: None });
    early.down(Key::Down);
    for _ in 0..1000 {
        early = early.after(10);
        assert!(!early.shell.order(|_| Some(1)).is_some());
    }
    early.up(Key::Down);
    assert!(commands(&mut early, Key::Down));
}

#[test]
fn a_gate_that_did_not_move_is_sent_to_again_from_the_list() {
    // From the favorites, and from the question about one that was just heard.
    let from = || [Screen::Home { tab: 1 }, Screen::Found { about: About::Signal(0), selected: 1 }];
    for (pause, screen) in (50..2000).step_by(50).flat_map(|pause| from().map(|screen| (pause, screen))) {
        let mut gallery = gallery(screen).after(300);
        gallery.down(Key::Ok);
        gallery = gallery.after(1000);
        gallery.up(Key::Ok);
        gallery = gallery.after(pause);
        gallery.down(Key::Ok);
        assert!(gallery.after(3000).shell.may_send(), "{pause} ms later");
    }
}

#[test]
fn a_temperature_that_is_at_its_end_is_not_sent_again_and_again() {
    let mut gallery = gallery(Screen::Air { thing: AIR, pressed: None });
    gallery.down(Key::Up);
    gallery = gallery.after(5000);
    assert_eq!(gallery.shell.app().temperature, 30);
    for _ in 0..100 {
        gallery = gallery.after(10);
        assert!(!gallery.shell.order(|_| Some(1)).is_some());
    }
    gallery.up(Key::Up);
    assert!(commands(&mut gallery, Key::Up));
}

#[test]
fn nothing_goes_on_sending_after_what_came_over_it() {
    let back = gallery(Screen::Script { scroll: Scroll::default() }).after(300).hold(Key::Ok).after(1000).asked();
    let back = back.after(300).press(&[Key::Back]).after(20_000);
    assert!(matches!(screen(&back), Some(Screen::Paused { .. })) && !back.shell.may_send());
    // The person allows the login, and not what was there before it.
    for screen in [Screen::Script { scroll: Scroll::default() }, Screen::Thing(GATE), Screen::Thing(BADGE)] {
        let runs = matches!(screen, Screen::Script { .. });
        let mut gallery = gallery(screen).after(300);
        gallery.down(Key::Ok);
        if runs {
            gallery.up(Key::Ok);
        }
        gallery = gallery.after(600);
        assert!(gallery.shell.may_send());
        gallery = gallery.asked();
        gallery.up(Key::Ok);
        gallery = gallery.after(800);
        gallery.down(Key::Ok);
        gallery = gallery.after(50);
        gallery.up(Key::Ok);
        assert!(!matches!(self::screen(&gallery), Some(Screen::Login)) && !gallery.shell.may_send());
        assert!(!gallery.after(1000).shell.may_send());
    }
}

#[test]
fn on_its_own_screen_a_thing_is_sent_for_as_long_as_ok_is_down() {
    let buttons = || Screen::Buttons { thing: TV, selected: 0, sent: Sent::Nothing };
    let arrows = || Screen::Tv { thing: TV, layer: Layer::Arrows, next: None, pressed: None, is_sending: false };
    let heard = || Screen::Found { about: About::Signal(0), selected: 1 };
    for screen in [|| Screen::Thing(GATE), heard, buttons, arrows] {
        let mut gallery = gallery(screen()).after(400);
        gallery.down(Key::Ok);
        // One whole code goes out, however short the tap is.
        assert!(gallery.shell.may_send() && gallery.shell.order(|_| Some(1)).is_some(), "{:?}", screen());
        gallery = gallery.after(5000);
        assert!(gallery.shell.may_send() && !gallery.shell.order(|_| Some(1)).is_some());
        gallery.up(Key::Ok);
        assert!(!gallery.shell.may_send() && !gallery.shell.order(|_| Some(1)).is_some());
        // The panel takes it away as well.
        gallery = self::gallery(screen()).after(400);
        gallery.down(Key::Ok);
        gallery.down(Key::Back);
        gallery = gallery.after(1000);
        assert!(!gallery.shell.may_send());
    }
}

#[test]
fn a_double_tap_only_opens_what_would_send() {
    let to = |keys: &[Key]| gallery(Screen::Home { tab: 1 }).press(keys).after(400);
    let taps = |mut gallery: Gallery, pause: u32| {
        for _ in 0..2 {
            gallery.down(Key::Ok);
            gallery = gallery.after(50);
            gallery.up(Key::Ok);
            gallery = gallery.after(pause);
        }
        gallery
    };
    let script = [Key::Right, Key::Right, Key::Right, Key::Down, Key::Down, Key::Down, Key::Down];
    for keys in [&[][..], &script] {
        assert!(matches!(screen(&taps(to(keys), 100)), Some(Screen::Thing(_) | Screen::Script { .. })));
        assert!(matches!(screen(&taps(to(keys), 400)), Some(Screen::Sent(_) | Screen::Running { .. })));
    }
    // The first one closes the panel.
    for (pause, sends) in [(100, false), (400, true)] {
        let turned = taps(gallery(Screen::Thing(GATE)).hold(Key::Back).press(&[Key::Down; 3]), pause);
        assert_eq!(matches!(screen(&turned), Some(Screen::Sent(_))), sends, "{pause}");
    }
    // The second tap would type a letter, or answer the question that came.
    let edit = |selected| gallery(Screen::Edit { about: About::Thing(BADGE), selected }).after(400);
    let Some(Screen::Typing { .. }) = screen(&taps(edit(0), 100)) else { panic!("it is not renamed") };
    assert_eq!(taps(edit(0), 100).shell.app().keyboard.text(), "Badge");
    assert_eq!(taps(edit(0), 400).shell.app().keyboard.text(), "Badgea");
    let last = gallery(Screen::Edit { about: About::Thing(BADGE), selected: 0 }).press(&[Key::Up]).after(400);
    assert!(matches!(screen(&taps(last, 100)), Some(Screen::Delete { .. })));
    // The second tap would save the card under a name that nobody read.
    let read = gallery(Screen::Found { about: About::Read, selected: 0 }).after(400);
    assert!(matches!(screen(&taps(read, 100)), Some(Screen::Names { .. })));
}

/// Who knows the gate opens its screen and keeps OK down.
#[test]
fn a_key_that_stays_down_sends_however_soon_it_came() {
    for pause in (50..=350).step_by(50) {
        let mut gallery = gallery(Screen::Home { tab: 1 }).press(&[Key::Ok]).after(pause);
        gallery.down(Key::Ok);
        // The thumb touches the arrows around it, also before it sends.
        gallery = gallery.after(70);
        gallery.down(Key::Right);
        gallery.up(Key::Right);
        gallery = gallery.after(130);
        assert!(gallery.shell.may_send(), "{pause}");
        for key in [Key::Up, Key::Right] {
            gallery.down(key);
            gallery = gallery.after(700);
            gallery.up(key);
        }
        assert!(gallery.shell.may_send(), "{pause}");
        gallery.up(Key::Ok);
        assert!(!gallery.shell.may_send() && matches!(screen(&gallery), Some(Screen::Sent(_))), "{pause}");
    }
    // The light says so for as long, also where the screen stays the same.
    let buttons = Screen::Buttons { thing: TV, selected: 1, sent: Sent::Nothing };
    for screen in [Screen::Thing(GATE), buttons] {
        let mut gallery = gallery(screen).after(300);
        gallery.down(Key::Ok);
        gallery = gallery.after(2000);
        assert_eq!(gallery.shell.light(), Some(Color::Purple));
        gallery.up(Key::Ok);
        assert_ne!(gallery.after(1000).shell.light(), Some(Color::Purple));
    }
}

#[test]
fn in_the_dark_the_first_key_only_shows_what_is_there() {
    let typed = gallery(Screen::Typing { about: About::Read, text: line("Gate x") });
    let to_save = [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down];
    let shown = [
        gallery(Screen::Delete { about: About::Thing(BADGE), selected: 1 }),
        gallery(Screen::Update),
        gallery(Screen::Script { scroll: Scroll::default() }),
        typed.press(&to_save),
    ];
    // Down stops a badge in use.
    let badge = (gallery(Screen::Thing(BADGE)).press(&[Key::Ok]), Key::Down);
    for (shown, key) in shown.into_iter().map(|shown| (shown, Key::Ok)).chain([badge]) {
        let kind = |gallery: &Gallery| screen(gallery).map(std::mem::discriminant);
        let mut gallery = shown.after(40_000);
        let before = kind(&gallery);
        // Many people tap twice, and nobody reads that fast.
        for is_lit in [false, true] {
            assert!(kind(&gallery) == before && gallery.shell.is_lit() == is_lit, "{:?}", screen(&gallery));
            if is_lit && key != Key::Ok {
                break;
            }
            gallery.down(key);
            gallery = gallery.after(50);
            gallery.up(key);
            gallery = gallery.after(90);
        }
        assert!(kind(&gallery) == before, "{:?}", screen(&gallery));
        assert!(kind(&gallery.after(700).press(&[key])) != before, "{before:?}");
    }
}

/// Who opens the gate does not look at the display, wherever the device knows it from.
#[test]
fn a_gate_that_was_just_heard_opens_in_the_dark_as_a_saved_one() {
    for screen in [Screen::Thing(GATE), Screen::Found { about: About::Signal(0), selected: 1 }] {
        let mut gallery = gallery(screen).after(40_000);
        gallery.down(Key::Ok);
        assert!(gallery.shell.may_send() && gallery.shell.order(|_| Some(1)).is_some());
    }
}

/// Back is still down as OK goes down, and its end closes the panel.
#[test]
fn a_press_over_the_panel_deletes_nothing_under_it() {
    let mut gallery = gallery(Screen::Delete { about: About::Thing(BADGE), selected: 1 }).hold(Key::Back);
    gallery.down(Key::Back);
    gallery = gallery.after(50);
    gallery.down(Key::Ok);
    gallery = gallery.after(20);
    gallery.up(Key::Back);
    gallery.up(Key::Ok);
    assert!(matches!(screen(&gallery), Some(Screen::Delete { .. })));
    // Nor does the one right after it.
    assert!(matches!(screen(&gallery.after(100).press(&[Key::Ok])), Some(Screen::Delete { .. })));
}

#[test]
fn a_script_is_stopped_with_ok_and_goes_on_only_after_a_pause() {
    let script = || gallery(Screen::Script { scroll: Scroll::default() }).after(300);
    let running = || script().press(&[Key::Ok]).after(1000);
    assert!(running().shell.may_send());
    let stopped = running().press(&[Key::Ok]);
    assert!(matches!(screen(&stopped), Some(Screen::Script { .. })) && !stopped.shell.may_send());
    for key in [Key::Back, Key::Right] {
        let paused = running().press(&[key]);
        assert!(matches!(screen(&paused), Some(Screen::Paused { .. })) && !paused.shell.may_send());
        assert!(paused.after(400).press(&[Key::Right]).shell.may_send());
        let ended = running().press(&[key]).after(400).press(&[Key::Ok]);
        assert!(matches!(screen(&ended), Some(Screen::Script { .. })) && !ended.shell.may_send());
    }
    // Right paused it, and its second tap does not begin it again. Neither does the one that lights the display.
    let paused = running().press(&[Key::Right]);
    assert!(!paused.after(100).press(&[Key::Right]).shell.may_send());
    let dark = running().press(&[Key::Right]).after(40_000).press(&[Key::Right]);
    assert!(dark.shell.is_lit() && !dark.shell.may_send());
    assert!(dark.after(800).press(&[Key::Right]).shell.may_send());
    // Leaving it keeps the place, and a key that only lights the display does not lose it.
    let paused = || running().press(&[Key::Back]);
    let dark = paused().after(40_000).press(&[Key::Ok]);
    assert!(matches!(screen(&dark), Some(Screen::Paused { .. })));
    assert!(matches!(screen(&dark.after(800).press(&[Key::Ok])), Some(Screen::Script { .. })));
    for left in [paused().after(100).press(&[Key::Back]), paused().after(40_000).press(&[Key::Back])] {
        assert!(matches!(screen(&left), Some(Screen::Home { .. })));
        let mut to_scripts = vec![Key::Right; TABS.len() - 2];
        to_scripts.extend([Key::Down; SCRIPTS]);
        to_scripts.push(Key::Ok);
        let found = left.after(800).press(&to_scripts).after(800);
        assert!(matches!(screen(&found), Some(Screen::Paused { .. })));
        let on = found.press(&[Key::Right]);
        assert!(matches!(screen(&on), Some(Screen::Running { percent: 1.. })) && on.shell.may_send());
        // Ended, its text is there, where Right only reads.
        let ended = on.after(400).press(&[Key::Ok]).after(800).press(&[Key::Right]);
        assert!(matches!(screen(&ended), Some(Screen::Script { .. })) && !ended.shell.may_send());
    }
    // The second half of a double tap neither stops it nor begins it again.
    assert!(script().press(&[Key::Ok]).after(100).press(&[Key::Ok]).shell.may_send());
    // However slow the first one was.
    for time in [490, 510, 1200] {
        let slow = |mut gallery: Gallery| {
            gallery.down(Key::Ok);
            let mut gallery = gallery.after(time);
            gallery.up(Key::Ok);
            gallery.after(100).press(&[Key::Ok])
        };
        assert!(slow(script()).shell.may_send() && !slow(running()).shell.may_send(), "{time}");
    }
    // Neither does another key on the way, or a slow tap that did not count.
    let ended = || running().press(&[Key::Ok]).after(100);
    assert!(!ended().press(&[Key::Up]).after(50).press(&[Key::Ok]).shell.may_send());
    for time in [50, 300, 650, 800] {
        let mut again = ended();
        again.down(Key::Ok);
        let mut again = again.after(time);
        again.up(Key::Ok);
        assert!(!again.after(100).press(&[Key::Ok]).shell.may_send(), "{time}");
    }
    for key in [Key::Right, Key::Ok] {
        let mut crossed = running();
        crossed.down(Key::Up);
        let mut crossed = crossed.after(50);
        crossed.down(key);
        let mut crossed = crossed.after(50);
        crossed.up(Key::Up);
        let mut crossed = crossed.after(900);
        crossed.up(key);
        assert!(!crossed.after(100).press(&[key]).shell.may_send(), "{key:?}");
    }
    // It ends for who saw at once that it is the wrong one.
    let hit = |gallery: Gallery, _| gallery.after(150).press(&[Key::Ok]);
    assert!(!(0..3).fold(script().press(&[Key::Ok]), hit).shell.may_send());
    // Who sees the wrong thing being typed hits OK again and again.
    for (key, pause) in
        [Key::Back, Key::Ok].into_iter().flat_map(|key| [60, 120, 250, 350, 500].map(|pause| (key, pause)))
    {
        let hit = |gallery: Gallery, _| {
            let gallery = gallery.after(pause).press(&[Key::Ok]);
            assert!(!gallery.shell.may_send(), "{key:?} {pause}");
            gallery
        };
        (0..8).fold(running().press(&[key]), hit);
    }
}

/// Someone goes through a list when the computer asks.
#[test]
fn a_login_is_not_accepted_by_a_press_for_something_else() {
    for (pause, is_allowed) in [(50, false), (600, false), (800, true)] {
        let asked = || gallery(Screen::Home { tab: 1 }).asked();
        // The mark of OK says whether there was time to read it.
        assert_eq!(asked().after(pause).shell.draw() == asked().after(2000).shell.draw(), is_allowed, "{pause}");
        let gallery = asked().after(pause).press(&[Key::Ok]);
        assert_eq!(matches!(screen(&gallery), Some(Screen::Allowed { is_login: true })), is_allowed, "{pause}");
    }
}

#[test]
fn a_held_key_that_lights_the_display_allows_nothing() {
    let dark = gallery(Screen::Prompt).after(31_000);
    assert!(!dark.shell.is_lit());
    let lit = dark.hold(Key::Ok);
    assert!(lit.shell.is_lit() && matches!(screen(&lit), Some(Screen::Prompt)));
    assert!(matches!(screen(&lit.after(800).hold(Key::Ok)), Some(Screen::Allowed { .. })));
}

#[test]
fn a_login_that_was_asked_for_twice_expires_once() {
    for turn in Turn::ALL {
        let mut home = gallery(Screen::Home { tab: 1 });
        home.shell.settings.turn = turn;
        let over = home.asked().after(500).asked().expired().after(3200);
        assert!(matches!(screen(&over), Some(Screen::Home { .. })) && over.shell.light().is_none(), "{turn:?}");
    }
}

#[test]
fn how_a_login_ended_does_not_come_back_after_the_next_one() {
    let allowed = || gallery(Screen::Home { tab: 1 }).asked().after(1000).press(&[Key::Ok]).after(500);
    assert!(matches!(screen(&allowed()), Some(Screen::Allowed { .. })));
    let refused = allowed().asked().after(1000).press(&[Key::Back]);
    assert!(matches!(screen(&refused), Some(Screen::Home { .. })));
    let expired = allowed().asked().after(1000).expired().after(500);
    assert!(matches!(screen(&expired), Some(Screen::Expired)));
    let over = expired.asked().after(1000).expired().after(2500);
    assert!(matches!(screen(&over), Some(Screen::Home { .. })));
}

#[test]
fn a_thumb_that_touches_an_arrow_does_not_end_a_hold() {
    const ARROWS: [Key; 4] = [Key::Up, Key::Down, Key::Left, Key::Right];
    let brushed = |screen, turn, brush, time: u32| {
        let mut gallery = gallery(screen);
        gallery.shell.settings.turn = turn;
        gallery = gallery.after(1000);
        gallery.down(Key::Ok);
        gallery = gallery.after(time);
        gallery.down(brush);
        gallery = gallery.after(50);
        gallery.up(brush);
        gallery.after(HOLD - time)
    };
    for (turn, brush) in Turn::ALL.into_iter().flat_map(|turn| ARROWS.map(|brush| (turn, brush))) {
        for time in [20, 200, 440] {
            let gate = brushed(Screen::Home { tab: 1 }, turn, brush, time);
            assert!(gate.shell.may_send(), "{turn:?} {brush:?} {time}");
            let allowed = brushed(Screen::Prompt, turn, brush, time);
            assert!(matches!(screen(&allowed), Some(Screen::Allowed { .. })), "{turn:?} {brush:?} {time}");
        }
    }
}

/// The way out only helps who knows that nothing is done yet.
#[test]
fn the_finger_is_seen_on_what_is_done_as_it_comes_up() {
    let name = || Screen::Typing { about: About::Read, text: line("Gate x") };
    let asking = [Screen::Login, Screen::Update, Screen::Script { scroll: Scroll::default() }]
        .map(|asking| gallery(asking).after(2000))
        .into_iter()
        .chain([gallery(Screen::Delete { about: About::Thing(GATE), selected: 1 }).after(2000)])
        .chain([gallery(name())
            .after(400)
            .press(&[Key::Left, Key::Down, Key::Down, Key::Down, Key::Down])
            .after(1000)]);
    for mut asking in asking {
        let (before, what) = (asking.draw(), screen(&asking).map(discriminant));
        asking.down(Key::Ok);
        assert!(asking.draw() != before, "{:?}", screen(&asking));
        asking = asking.after(2000);
        assert_eq!(screen(&asking).map(discriminant), what);
        asking.up(Key::Ok);
        assert!(screen(&asking).map(discriminant) != what);
    }
}

/// The person goes by the marks, so the display has them as soon as they are true.
#[test]
fn the_marks_on_the_display_are_never_late() {
    let mut login = gallery(Screen::Login);
    let mut shown = login.shell.picture().cloned();
    for step in 0..200 {
        match step {
            100 => login.down(Key::Ok),
            150 => login.down(Key::Down),
            _ => {}
        }
        shown = login.shell.picture().cloned().or(shown);
        assert!(shown.as_ref() == Some(&login.draw()), "{step}");
        login.now += 10;
        login.shell.tick(login.now);
    }
}

#[test]
fn right_goes_on_with_a_script_as_it_comes_up() {
    let mut paused = gallery(Screen::Paused { percent: 40 }).after(1000);
    paused.down(Key::Right);
    paused = paused.after(1000);
    assert!(matches!(screen(&paused), Some(Screen::Paused { .. })));
    paused.up(Key::Right);
    assert!(matches!(screen(&paused), Some(Screen::Running { .. })) && paused.shell.may_send());
}

/// Two thumbs type faster than one, and the one on OK is often the last to come up.
#[test]
fn an_arrow_under_a_short_ok_counts_and_under_a_long_one_does_not() {
    for turn in Turn::ALL {
        let start = || {
            let mut typing = gallery(Screen::Typing { about: About::Read, text: line("Port") });
            typing.shell.settings.turn = turn;
            typing.after(1000)
        };
        let typed = |time| {
            let mut typing = start();
            typing.down(Key::Ok);
            typing = typing.after(40);
            typing.down(turn.pressed(Key::Right));
            typing = typing.after(60);
            typing.up(turn.pressed(Key::Right));
            typing = typing.after(time);
            typing.up(Key::Ok);
            typing.after(100).draw()
        };
        let is_same = |one: Frame, other: Gallery| one.strips().eq(other.after(100).draw().strips());
        assert!(is_same(typed(40), start().press(&[Key::Ok, Key::Right])));
        assert!(is_same(typed(HOLD), start().hold(Key::Ok)));
    }
}

/// Who knows the way by heart does not wait for the last key to come up.
#[test]
fn a_quick_thumb_gets_from_a_gate_to_its_details() {
    for (start, turn) in [Screen::Home { tab: 1 }, Screen::Thing(GATE)]
        .into_iter()
        .flat_map(|at| Turn::ALL.map(|turn| (at.clone(), turn)))
    {
        let mut gate = gallery(start);
        gate.shell.settings.turn = turn;
        gate = gate.after(1000);
        gate.down(Key::Ok);
        gate = gate.after(60);
        gate.down(turn.pressed(Key::Down));
        gate = gate.after(40);
        gate.up(Key::Ok);
        gate.up(turn.pressed(Key::Down));
        gate = gate.after(50);
        assert!(matches!(screen(&gate), Some(Screen::Facts { .. })), "{turn:?} {:?}", screen(&gate));
    }
}

#[test]
fn a_key_that_comes_up_in_the_dark_gives_the_time_to_read_too() {
    let mut dark = gallery(Screen::Home { tab: 1 });
    dark.shell.settings.lock.after = LockAfter::Never;
    dark.down(Key::Up);
    dark = dark.asked().after(60_000);
    while dark.shell.is_lit() {
        dark = dark.after(1000);
    }
    dark.up(Key::Up);
    assert!(dark.shell.is_lit());
    assert!(matches!(screen(&dark.after(10).press(&[Key::Ok])), Some(Screen::Login)));
}

/// Right may still be too soon to go on with it, and it is the way out all the same.
#[test]
fn a_key_that_does_nothing_yet_still_takes_ok_back() {
    for turn in Turn::ALL {
        let mut paused = gallery(Screen::Paused { percent: 40 });
        paused.shell.settings.turn = turn;
        let [right, ok] = [Key::Right, Key::Ok].map(|key| turn.pressed(key));
        paused = paused.after(1000).press(&[Key::Right]).after(1000);
        assert!(matches!(screen(&paused), Some(Screen::Running { .. })), "{turn:?}");
        paused.down(right);
        paused = paused.after(400);
        paused.up(right);
        paused = paused.after(50);
        paused.down(ok);
        paused = paused.after(60);
        paused.down(right);
        paused.up(right);
        paused.up(ok);
        assert!(matches!(screen(&paused.after(1000)), Some(Screen::Paused { .. })), "{turn:?}");
    }
}

/// A thumb on OK touches Right. The script that the person wanted to end does not go on because of it.
#[test]
fn the_way_out_of_what_cannot_be_taken_back_is_not_the_way_into_more_of_it() {
    for (turn, keys) in Turn::ALL.into_iter().flat_map(|turn| {
        [[Key::Ok, Key::Right], [Key::Right, Key::Ok]].map(|keys| (turn, keys.map(|key| turn.pressed(key))))
    }) {
        for (gap, last) in [20, 200].into_iter().flat_map(|gap| [0, 1].map(|last| (gap, last))) {
            let mut paused = gallery(Screen::Paused { percent: 40 });
            paused.shell.settings.turn = turn;
            paused = paused.after(1000);
            paused.down(keys[0]);
            paused = paused.after(gap);
            paused.down(keys[1]);
            paused = paused.after(gap);
            paused.up(keys[1 - last]);
            paused.up(keys[last]);
            paused = paused.after(1000);
            assert!(matches!(screen(&paused), Some(Screen::Paused { .. })), "{turn:?} {keys:?} {gap} {last}");
            assert!(matches!(screen(&paused.press(&[Key::Ok])), Some(Screen::Script { .. })));
        }
    }
}

#[test]
fn what_came_back_under_the_finger_has_to_be_asked_for_again() {
    let mut deleting = gallery(Screen::Delete { about: About::Thing(BADGE), selected: 1 }).after(1000);
    deleting.down(Key::Ok);
    for thing in [GATE, BADGE] {
        deleting = deleting.after(50).happened(|flows| {
            let Some(Screen::Delete { about, .. }) = flows.stack.last_mut() else { return Change::Stay };
            *about = About::Thing(thing);
            Change::Moved
        });
    }
    deleting = deleting.after(50);
    deleting.up(Key::Ok);
    assert!(matches!(screen(&deleting), Some(Screen::Delete { .. })));
    assert!(matches!(screen(&deleting.after(500).press(&[Key::Ok])), Some(Screen::Deleted { .. })));
}

/// Who corrects a name goes on before the last OK is up.
#[test]
fn a_quick_thumb_erases_a_letter_and_goes_on() {
    let typing = gallery(Screen::Typing { about: About::Read, text: line("Gate x") }).after(400);
    let mut typing = typing.press(&[Key::Left, Key::Down]).after(400);
    let (before, picture) = (typing.shell.app().keyboard.text().chars().count(), typing.draw());
    typing.down(Key::Ok);
    typing = typing.after(60);
    typing.down(Key::Up);
    typing.up(Key::Ok);
    typing = typing.after(20);
    assert_eq!(typing.shell.app().keyboard.text().chars().count(), before - 1);
    assert!(typing.draw().takes() != picture.takes());
}

#[test]
fn back_is_the_way_out_while_ok_is_still_down() {
    for (asking, turn) in [Screen::Login, Screen::Delete { about: About::Thing(GATE), selected: 1 }]
        .into_iter()
        .flat_map(|asking| Turn::ALL.map(|turn| (asking.clone(), turn)))
    {
        let mut gallery = gallery(Screen::Home { tab: 1 }).after(100);
        gallery.shell.settings.turn = turn;
        gallery = gallery.happened(|flows| {
            flows.open(asking.clone());
            Change::Opened
        });
        gallery = gallery.after(1000);
        gallery.down(Key::Ok);
        gallery = gallery.after(100);
        gallery.down(Key::Back);
        gallery = gallery.after(100);
        gallery.up(Key::Ok);
        assert_eq!(screen(&gallery).map(discriminant), Some(discriminant(&asking)), "{turn:?} {asking:?}");
        gallery.up(Key::Back);
        assert!(matches!(screen(&gallery), Some(Screen::Home { .. })), "{turn:?} {asking:?}");
    }
}

/// Whoever sends goes by the shell alone.
#[test]
fn nothing_is_sent_from_the_moment_that_back_goes_down() {
    let script = || gallery(Screen::Script { scroll: Scroll::default() }).after(1000);
    let badge = || gallery(Screen::Home { tab: 1 }).press(&[Key::Down]).after(400);
    for sending in [script(), badge()] {
        let mut sending = sending.press(&[Key::Ok]).after(1000);
        assert!(sending.shell.may_send() && sending.shell.light() == Some(Color::Purple));
        sending.down(Key::Back);
        for _ in 0..80 {
            assert!(!sending.shell.may_send() && sending.shell.light() != Some(Color::Purple));
            sending = sending.after(10);
        }
    }
}

#[test]
fn a_held_key_that_lights_the_display_loses_nothing() {
    let typed = |gallery: &Gallery| gallery.shell.app().keyboard.text().to_owned();
    for turn in Turn::ALL {
        let mut typing = gallery(Screen::Typing { about: About::Read, text: Line::default() });
        typing.shell.settings.turn = turn;
        let mut typing = typing.after(300).press(&[Key::Ok, Key::Ok, Key::Ok]);
        let text = typed(&typing);
        // Wherever it is in this orientation: beside the letters, or under them.
        typing = match turn {
            Turn::Portrait => typing.press(&[Key::Up, Key::Up, Key::Up, Key::Up, Key::Right]),
            _ => typing.press(&[Key::Left, Key::Down]),
        };
        let dark = typing.after(35_000);
        assert!(!dark.shell.is_lit());
        let lit = dark.hold(Key::Ok);
        assert!(lit.shell.is_lit() && typed(&lit) == text, "{turn:?}");
        // Taps take their letters away at once.
        assert_eq!(typed(&lit.press(&[Key::Ok, Key::Ok])).len(), 1, "{turn:?}");
    }
    let panel = || gallery(Screen::Home { tab: 1 }).hold(Key::Back).press(&[Key::Up]);
    for (time, is_off) in [(35_000, false), (800, true)] {
        assert_eq!(panel().after(time).hold(Key::Ok).after(1000).shell.is_off(), is_off, "{time}");
    }
}

#[test]
fn a_name_that_was_begun_is_there_again_after_another_one() {
    let typing = |gallery: Gallery, thing: Thing| {
        let text = gallery.shell.app().name_of(About::Thing(thing), Language::English);
        gallery.happened(|flows| {
            flows.open(Screen::Typing { about: About::Thing(thing), text });
            Change::Opened
        })
    };
    let begun = typing(gallery(Screen::Home { tab: 1 }), GATE).after(300).press(&[Key::Ok]);
    let text = begun.shell.app().keyboard.text().to_owned();
    let other = typing(begun.press(&[Key::Back]), BADGE).after(300).press(&[Key::Back]);
    assert_eq!(typing(other, GATE).shell.app().keyboard.text(), text);
}

#[test]
fn no_key_that_lights_the_display_leads_to_a_login() {
    for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok] {
        let lit = || gallery(Screen::Home { tab: 1 }).asked().after(40_000).press(&[key]);
        for (pause, is_allowed) in [(100, false), (800, true)] {
            let gallery = lit().after(pause).press(&[Key::Ok]);
            let is_login = matches!(screen(&gallery), Some(Screen::Allowed { is_login: true }));
            assert_eq!(is_login, is_allowed, "{key:?} {pause}");
        }
    }
}

#[test]
fn a_badge_shows_its_details_only_after_it_stopped() {
    let used = gallery(Screen::Home { tab: 1 }).press(&[Key::Down, Key::Ok]);
    assert!(used.shell.may_send());
    assert!(matches!(screen(&used.press(&[Key::Back])), Some(Screen::Home { .. })));
    let facts = gallery(Screen::Home { tab: 1 }).press(&[Key::Down, Key::Ok, Key::Down]);
    assert!(matches!(screen(&facts), Some(Screen::Facts { .. })) && !facts.shell.may_send());
    assert!(matches!(screen(&facts.press(&[Key::Back])), Some(Screen::Thing(BADGE))));
}

#[test]
fn nothing_stops_an_update_halfway() {
    let mut gallery = gallery(Screen::Updating { percent: COPIED }).asked();
    for key in [Key::Ok, Key::Back, Key::Down] {
        gallery.down(key);
        gallery = gallery.after(700);
        gallery.up(key);
    }
    gallery.shell.lock();
    assert!(matches!(screen(&gallery), Some(Screen::Updating { .. })) && !gallery.shell.is_locked());
    // It starts again with the new version, and is as locked as after any start.
    let updated = gallery.after(6000);
    assert!(matches!(screen(&updated), Some(Screen::Updated)) && updated.shell.is_locked());
    // It does not begin without the battery to end it.
    for (battery, is_charging, begins) in [(20, false, false), (20, true, true), (80, false, true)] {
        let update = self::gallery(Screen::Update).happened(|flows| {
            (flows.battery, flows.is_charging) = (battery, is_charging);
            Change::Moved
        });
        let update = update.after(400).press(&[Key::Ok]);
        assert_eq!(matches!(screen(&update), Some(Screen::Updating { .. })), begins, "{battery}");
    }
    // Until then it can be stopped, also when the time for it is over while the key is down.
    for (time, held) in [5500, 5800, 5940, 5990].into_iter().flat_map(|time| [100, 600].map(|held| (time, held))) {
        let mut copying = self::gallery(Screen::Updating { percent: 0 }).after(time);
        assert!(matches!(screen(&copying), Some(Screen::Updating { percent: 0..COPIED })), "{time}");
        copying.down(Key::Back);
        let mut copying = copying.after(held);
        copying.up(Key::Back);
        assert!(!matches!(screen(&copying), Some(Screen::Updating { .. })), "{time} {held}");
    }
    // Another key ended that of Back, which is still down over what the question was over.
    let mut under = self::gallery(Screen::Updating { percent: 50 }).asked().after(800);
    under.down(Key::Back);
    under.down(Key::Right);
    under.up(Key::Right);
    let mut under = under.after(10_000);
    assert!(matches!(screen(&under), Some(Screen::Updating { percent: 50..COPIED })));
    under.up(Key::Back);
    assert!(matches!(screen(&under.after(3000)), Some(Screen::Updating { percent: COPIED.. })));
    // Who asks to log in just then is not in the way, and is heard right after.
    let mut copying = self::gallery(Screen::Updating { percent: 0 }).after(1000);
    copying.down(Key::Back);
    let mut copying = copying.asked().after(100);
    assert!(matches!(screen(&copying), Some(Screen::Updating { .. })));
    copying.up(Key::Back);
    let asked = copying.after(100);
    assert!(matches!(screen(&asked), Some(Screen::Login)));
    assert!(!matches!(screen(&asked.after(800).press(&[Key::Ok]).after(3000)), Some(Screen::Updating { .. })));
}

#[test]
fn turning_it_off_and_on_again_does_not_open_it() {
    let mut gallery = gallery(Screen::Home { tab: 1 }).hold(Key::Back).press(&[Key::Up]);
    assert!(!gallery.shell.is_off());
    gallery = gallery.press(&[Key::Ok]).after(2000);
    assert!(!gallery.shell.is_off(), "a press is not enough");
    let still = gallery.draw();
    gallery = gallery.press(&[Key::Ok]);
    assert!(gallery.draw() != still, "the mark says that it has to be held");
    gallery = gallery.after(1000);
    gallery = gallery.hold(Key::Ok).after(1000);
    assert!(gallery.shell.is_off());
    gallery.down(Key::Back);
    gallery.up(Key::Back);
    gallery = gallery.after(100);
    let start = gallery.draw();
    gallery.down(Key::Down);
    gallery.up(Key::Down);
    assert!(gallery.shell.is_locked() && gallery.draw() != start, "a key goes on from the start");
    // Back goes on to the passcode as well.
    let lock = gallery.draw();
    gallery.start_up();
    gallery.down(Key::Back);
    gallery.up(Key::Back);
    assert!(gallery.shell.is_locked() && gallery.draw() != lock);
}

#[test]
fn who_skips_the_start_goes_on_at_once() {
    for (is_skipped, wait) in [(true, 200), (false, 1530)] {
        let mut gallery = gallery(Screen::Home { tab: 1 });
        gallery.shell.settings.code = None;
        gallery.start_up();
        gallery = gallery.after(wait);
        for key in [Key::Back, Key::Ok].into_iter().skip(usize::from(!is_skipped)) {
            gallery.down(key);
            gallery = gallery.after(50);
            gallery.up(key);
            gallery = gallery.after(50);
        }
        assert_eq!(matches!(screen(&gallery), Some(Screen::Thing(GATE))), is_skipped);
    }
}

/// A no is silent, because the person chose it.
#[test]
fn a_question_that_is_over_says_how() {
    let home = || gallery(Screen::Home { tab: 1 });
    let answers = [
        home().asked().after(800).press(&[Key::Ok]),
        home().asked().expired(),
        home().asked().after(400).press(&[Key::Back]),
    ];
    let [yes, late, no] = answers.each_ref().map(Gallery::draw);
    assert!(yes != late && yes != no && late != no);
    assert!(answers.into_iter().all(|gallery| gallery.after(3000).draw() == home().after(3000).draw()));
    // It came and went in a pocket, and nothing waits there.
    let pocket = home().locked().asked().expired();
    assert!(pocket.draw() == home().locked().draw());
}

#[test]
fn a_key_that_turns_the_tv_off_does_it_once() {
    for (layer, key, is_again) in
        [(Layer::More, Key::Up, false), (Layer::Volume, Key::Up, true), (Layer::Arrows, Key::Down, true)]
    {
        let mut tv = gallery(Screen::Tv { thing: TV, layer, next: None, pressed: None, is_sending: false });
        tv.down(key);
        let mut count = u32::from(tv.shell.order(|_| Some(1)).is_some());
        for _ in 0..200 {
            tv = tv.after(10);
            count += u32::from(tv.shell.order(|_| Some(1)).is_some());
        }
        assert!(count > 0 && (count > 1) == is_again, "{layer:?} {key:?}: {count}");
    }
}

#[test]
fn a_hold_that_began_on_the_panel_does_not_clear_a_name() {
    let mut gallery = gallery(Screen::Typing { about: About::Thing(GATE), text: line("Portão 2") })
        .press(&[Key::Left, Key::Down])
        .hold(Key::Back);
    gallery.down(Key::Back);
    gallery = gallery.after(60);
    gallery.down(Key::Ok);
    gallery.up(Key::Back);
    assert_eq!(gallery.after(1000).shell.app().keyboard.text(), "Portão 2");
    let clears = self::gallery(Screen::Typing { about: About::Thing(GATE), text: line("Portão 2") })
        .press(&[Key::Left, Key::Down])
        .after(300)
        .hold(Key::Ok);
    assert_eq!(clears.shell.app().keyboard.text(), "");
}

/// A pose has one row selected, and another one may have longer words.
#[test]
fn the_words_of_every_row_fit_when_it_is_selected() {
    const MOST: usize = 9;
    for turn in Turn::ALL {
        for language in Language::ALL {
            for (name, pose) in poses::SCREENS {
                let mut gallery = pose(Gallery::new(turn, language));
                for row in 0..MOST {
                    assert!(gallery.draw().fit() < Fit::Broken, "{name} {turn:?} {language:?}, {row} rows down");
                    gallery = gallery.press(&[Key::Down]).after(300);
                }
            }
        }
    }
}

/// Nothing that was found is lost by leaving, and nobody has to look for where they were.
#[test]
fn a_thing_goes_from_found_to_deleted() {
    let home = |gallery: &Gallery| matches!(screen(gallery), Some(Screen::Home { .. }));
    let kept = [Key::Left, Key::Up, Key::Ok];
    let live = || gallery(Screen::Live { selected: 0, count: 2, is_on: true }).press(&[Key::Back]);

    // What was left before its end goes on from there.
    let stopped = gallery(Screen::Reading { parts: 15 }).press(&[Key::Back, Key::Back]);
    assert!(home(&stopped));
    assert!(matches!(screen(&stopped.press(&kept)), Some(Screen::Stopped { parts: 15 })));

    let card = gallery(Screen::Found { about: About::Read, selected: 0 }).press(&[Key::Back]).after(3000);
    assert!(home(&card));
    let card = card.press(&kept);
    assert!(card.shell.light().is_none(), "it is no news");
    // It is saved as the first name there is, and home is on it.
    let card = card.after(400).press_slowly(&[Key::Ok, Key::Ok]);
    assert!(matches!(screen(&card), Some(Screen::Saved { is_new: true, .. })));
    let card = card.after(2000);
    let flows = card.shell.app();
    assert!(matches!(screen(&card), Some(Screen::Home { tab: 3 })) && flows.selected[3] == CARDS.len());
    assert!(flows.kept.is_empty());
    // One that was left halfway does not take the place of one that is whole.
    let whole = gallery(Screen::Found { about: About::Read, selected: 0 });
    let whole = whole.press(&[Key::Back, Key::Left, Key::Ok]).after(3000);
    let halfway = whole.press(&[Key::Back, Key::Back]);
    assert!(matches!(halfway.shell.app().kept[..], [Kept::Card, Kept::Parts(_)]));

    let spectrum = gallery(Screen::Spectrum { is_on: true, is_used: false }).press(&[Key::Back, Key::Back]);
    assert!(home(&spectrum));
    let spectrum = spectrum.press(&kept);
    assert!(matches!(screen(&spectrum), Some(Screen::Spectrum { is_on: false, .. })));
    // Once someone listened on it, it does not wait any more.
    assert!(spectrum.press(&[Key::Ok, Key::Back, Key::Back]).shell.app().kept.is_empty());

    // There are more signals to save, and those that were are marked.
    assert!(matches!(screen(&live().press(&[Key::Back]).press(&kept)), Some(Screen::Live { count: 2, .. })));
    let first = live().press_slowly(&[Key::Ok; 3]).after(2000);
    assert!(matches!(screen(&first), Some(Screen::Live { .. })) && first.shell.app().saved_as(0).is_some());
    // Its row is the thing now, which nobody can save twice.
    let again = live().press_slowly(&[Key::Ok; 3]).after(2000).press(&[Key::Ok]);
    assert!(matches!(screen(&again), Some(Screen::Thing(Thing { heard: Some(0), .. }))));
    let both = first.press_slowly(&[Key::Down, Key::Ok, Key::Ok, Key::Ok]).after(2000).press(&[Key::Back]);
    assert!(home(&both) && both.shell.app().kept.is_empty());
    // The first name there is was accepted twice, and the person has to tell them apart.
    let flows = both.shell.app();
    let names = flows.remotes[REMOTES.len()..].iter();
    let names: Vec<_> = names.map(|thing| flows.name_of(About::Thing(*thing), Language::English)).collect();
    assert_eq!(names, ["Garage", "Garage 2"].map(line));
    // What is heard another time has nothing to do with what waits from before.
    let again = live().press(&[Key::Back, Key::Left, Key::Down, Key::Down, Key::Ok]).after(2200);
    let again = again.press_slowly(&[Key::Ok; 3]).after(1400).press(&[Key::Back, Key::Back]);
    assert!(again.shell.app().kept.is_empty(), "{:?}", screen(&again));
    // Remotes come from more than one place, and the empty tab brings the person to them.
    let mut empty = gallery(Screen::Home { tab: 2 });
    empty = empty.happened(|flows| {
        flows.remotes.clear();
        Change::Moved
    });
    let reading = empty.after(300).press(&[Key::Ok]);
    assert!(matches!(screen(&reading), Some(Screen::Home { tab: 0 })) && reading.shell.app().selected[0] == 1);
    // The panel comes over "Saved", and there is nothing going on under it.
    let covered = gallery(Screen::Live { selected: 0, count: 1, is_on: true }).press_slowly(&[Key::Ok; 3]);
    let covered = covered.hold(Key::Back);
    assert!(covered.shell.light().is_none() && matches!(screen(&covered), Some(Screen::Live { is_on: false, .. })));
    // The first one there can be sent as it is.
    let mut sending = live().press(&[Key::Ok, Key::Down]);
    sending.down(Key::Ok);
    assert!(sending.after(600).shell.may_send());

    // From the row of the thing, through its details, to what can be done with it.
    let to_edit = [Key::Ok, Key::Down, Key::Ok];
    let deleted = card.press(&to_edit).press(&[Key::Up, Key::Ok, Key::Down]).after(300).hold(Key::Ok);
    assert!(matches!(screen(&deleted), Some(Screen::Deleted { .. })) && deleted.shell.light().is_some());
    let deleted = deleted.after(2000);
    assert!(matches!(screen(&deleted), Some(Screen::Home { tab: 3 })));
    assert_eq!(deleted.shell.app().cards, CARDS);
}

#[test]
fn files_that_are_deleted_leave_the_person_where_they_were() {
    let to_edit = [Key::Ok, Key::Down, Key::Ok];
    let mut files = gallery(Screen::Files { selected: 141 });
    for count in 1..=3 {
        files = files.press(&to_edit).press(&[Key::Up, Key::Ok, Key::Down]).after(300).hold(Key::Ok).after(2000);
        assert!(matches!(screen(&files), Some(Screen::Files { selected: 141 })));
        assert_eq!(files.shell.app().files[141].number, Some(142 + count));
    }
    // The keyboard begins with the name, and one letter more goes at its end.
    let save = [Key::Ok, Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];
    let renamed = files.press(&to_edit).press(&[Key::Ok]).after(400).press(&save);
    assert!(matches!(screen(&renamed), Some(Screen::Saved { is_new: false, .. })));
    let renamed = renamed.after(2000);
    let Some(Screen::Facts { about, .. }) = screen(&renamed) else { panic!("it is not where it was") };
    assert_eq!(renamed.shell.app().name_of(*about, Language::English).as_str(), "Remote 145a");
}

#[test]
fn a_new_name_is_free_in_both_languages() {
    let gallery = gallery(Screen::Home { tab: 1 });
    let flows = gallery.shell.app();
    assert_eq!(flows.free_name("água da piscina", About::Read), line("água da piscina 2"));
    assert_eq!(flows.free_name("Pool cover", About::Thing(WATER)), line("Pool cover"));
    let long = "Portão da garagem do outro lad";
    assert_eq!(flows.free_name("Controle 142", About::Read), line("Controle 142 2"));
    assert_eq!(flows.free_name("princeton 3f02", About::Read), line("princeton 3f02 2"));
    assert_eq!(flows.free_name("Princeton 3F02", About::Signal(1)), line("Princeton 3F02"));
    let mut renamed = gallery;
    renamed = renamed.happened(|flows| {
        flows.rename(About::Thing(GATE), line(long));
        Change::Moved
    });
    assert_eq!(renamed.shell.app().free_name(long, About::Read), line("Portão da garagem do outro lad 2"));
}

#[test]
fn the_person_sees_the_number_of_a_typed_name_before_it_is_saved() {
    let save = [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok];
    let typed = gallery(Screen::Typing { about: About::Read, text: line("Gate") }).after(300).press(&save);
    assert!(matches!(screen(&typed), Some(Screen::Typing { .. })));
    assert_eq!(typed.shell.app().keyboard.text(), "Gate 2");
    // "Name in use" is there until the next key.
    assert!(
        typed.draw() != gallery(Screen::Typing { about: About::Read, text: line("Gate 2") }).press(&save[..5]).draw()
    );
    // Nobody has read it when the second half of a double tap begins, however late that one ends.
    let mut typed = typed.after(200);
    typed.down(Key::Ok);
    let mut typed = typed.after(200);
    typed.up(Key::Ok);
    assert!(matches!(screen(&typed), Some(Screen::Typing { .. })));
    let saved = typed.after(300).press(&[Key::Ok]);
    let Some(Screen::Saved { about, .. }) = screen(&saved) else { panic!("it is not saved") };
    assert_eq!(saved.shell.app().name_of(*about, Language::English), line("Gate 2"));
}

#[test]
fn the_row_that_takes_the_place_of_the_last_one_opens() {
    let delete = [Key::Ok, Key::Down, Key::Ok, Key::Up, Key::Ok, Key::Down];
    let files = gallery(Screen::Files { selected: FILES - 1 }).press(&delete).after(300).hold(Key::Ok).after(2000);
    let opened = files.press(&[Key::Ok]);
    assert!(matches!(screen(&opened), Some(Screen::Thing(file)) if file.number == Some(FILES - 1)));
}

/// The person cannot tell yet which one it is, so nothing answers as if it had been sent.
#[test]
fn a_remote_does_not_answer_while_its_name_goes_by() {
    let name = "Television of the living room, upstairs, beside the window";
    let long = thing(name, name, Icon::Tv, Kind::Tv);
    for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok] {
        let remote = Screen::Tv { thing: long, layer: Layer::Arrows, next: None, pressed: None, is_sending: false };
        let mut early = gallery(remote);
        let is_command = commands(&mut early, key);
        // Nor does it begin again with the name, however slow the press is.
        let all = Screen::Buttons { thing: long, selected: 0, sent: Sent::Nothing };
        let slow = (0..8).fold(gallery(all).hold(Key::Ok), |slow, _| slow.after(500).hold(Key::Ok));
        assert!(matches!(screen(&slow), Some(Screen::Buttons { sent: Sent::Done, .. })));
        assert!(!is_command && matches!(screen(&early), Some(Screen::Tv { pressed: None, .. })));
        assert!(commands(&mut early.after(20_000), key), "{key:?}");
    }
}

#[test]
fn no_way_through_it_leads_to_words_that_cannot_be_read() {
    let mut child = Child::new(1);
    for turn in Turn::ALL {
        for language in Language::ALL {
            let mut shell = Gallery::new(turn, language).shell;
            // Nobody finds a passcode like this.
            shell.settings.code = None;
            child.play(shell, "home");
        }
    }
}

#[test]
fn the_quick_panel_changes_what_it_shows() {
    let panel = |down: usize| gallery(Screen::Thing(GATE)).hold(Key::Back).press(&[Key::Down; 6][..down]);
    let louder = panel(2).press(&[Key::Left; 3]);
    assert_eq!(louder.shell.settings.speaker.volume.get(), 85);
    // Whoever changes it wants to hear it.
    let mut silent = panel(2);
    silent.shell.settings.sound = Some(false);
    let heard = silent.press(&[Key::Left]);
    assert_eq!(heard.shell.settings.sound, Some(true));
    let dark = panel(4).press(&[Key::Left; 30]);
    assert_eq!(dark.shell.settings.display.light.get(), 5, "the way back can be seen");
    assert!(panel(6).press(&[Key::Ok]).shell.settings.connection.bluetooth);
    let settings = panel(5).press(&[Key::Ok]).after(400);
    assert!(matches!(screen(&settings), Some(Screen::Settings { .. })));
    assert!(matches!(screen(&settings.press(&[Key::Back])), Some(Screen::Thing(GATE))));
}

/// Letters of all widths that there can be, each as high as they may be, and icons that are all dark.
fn odd_theme() -> Theme<'static> {
    let icons = vec![0xFF; Icon::ALL.len() * Theme::ICON].leak();
    Face::ALL.into_iter().fold(Theme::new(u64::MAX, icons), |theme, face| {
        let rows = (1 << (face.foot() + 1)) - 1;
        let (form, first, last) = (Form::of(rows), Alphabet::FIRST, u8::MAX);
        let widths = (0..=usize::from(last - first)).map(|at| 1 + at * 7 % Alphabet::WIDEST);
        let (mut bytes, mut columns) = (Alphabet::start(rows, first, last).to_vec(), Vec::new());
        let place = |columns: &Vec<u8>| Alphabet::place((Alphabet::head(first, last) + columns.len()) as u16, form);
        for width in widths {
            bytes.extend(place(&columns));
            columns.extend(form.column(rows)[..form.bytes()].repeat(width));
        }
        bytes.extend(place(&columns));
        bytes.extend(columns);
        theme.with(face, Alphabet::of(bytes.leak()).expect("it has its head"))
    })
}

#[test]
fn a_theme_changes_how_a_picture_looks_and_nothing_else() {
    let theme = odd_theme();
    let mut changed = 0;
    let mut compare = |name: &str, ours: Frame, theirs: Frame| {
        assert_eq!(ours.fit(), theirs.fit(), "{name}");
        assert!(ours.held() == theirs.held(), "{name}");
        for key in [Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok, Key::Back] {
            assert!(ours.meaning(key) == theirs.meaning(key), "{name}, {key:?}");
            assert_eq!(ours.commits(key), theirs.commits(key), "{name}, {key:?}");
            for touch in [Touch::Press(key), Touch::Hold(key)] {
                assert_eq!(ours.offers(touch), theirs.offers(touch), "{name}, {touch:?}");
                assert_eq!(ours.sends(touch), theirs.sends(touch), "{name}, {touch:?}");
            }
        }
        changed += usize::from(!ours.strips().eq(theirs.strips()));
    };
    for turn in [Turn::Landscape, Turn::Portrait] {
        for language in [Language::English, Language::Portuguese] {
            for (name, pose) in SCREENS {
                let mut gallery = pose(Gallery::new(turn, language));
                let ours = gallery.draw();
                gallery.shell.wear(Some(theme));
                compare(name, ours, gallery.draw());
            }
            for (name, moment, draw) in EXTREMES.iter().chain(PIECES) {
                let [ours, theirs] = [None, Some(&theme)].map(|theme| {
                    let mut frame = Frame::new();
                    draw(&mut Canvas::new(&mut frame, turn, *moment).in_theme(theme), language);
                    frame
                });
                compare(name, ours, theirs);
            }
        }
    }
    assert!(changed > 100, "only {changed} pictures are in the letters of the theme");
}
