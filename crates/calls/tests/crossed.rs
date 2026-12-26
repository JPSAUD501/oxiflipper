// SPDX-License-Identifier: GPL-3.0-only

//! Every screen of every app is the same when all that the app hears and says crosses as bytes.

mod common;

use common::Crossed;
use oxiflipper_design::Turn;
use oxiflipper_kit::{App, Language};
use oxiflipper_stage::Stage;

#[test]
fn every_screen_of_every_app_crosses_as_it_is() {
    struct Compare(usize);
    impl oxiflipper_apps::Visit for Compare {
        fn visit<A: App>(&mut self) {
            for scene in A::SCENES {
                for language in [Language::English, Language::Portuguese] {
                    for turn in [Turn::Landscape, Turn::LeftHanded, Turn::Portrait] {
                        let here = Stage::<A>::play(scene, language, turn);
                        let crossed = Stage::<Crossed<A>>::play(scene, language, turn);
                        let is_same = here.draw().strips().eq(crossed.draw().strips());
                        assert!(is_same, "{}, {}, {language:?}, {turn:?}", A::ABOUT.id, scene.name);
                        assert_eq!(here.app().wakes(), crossed.app().wakes());
                        assert_eq!(here.app().keeps_light(), crossed.app().keeps_light());
                        assert!(here.slot().names().eq(crossed.slot().names()));
                        self.0 += 1;
                    }
                }
            }
        }
    }
    let mut compare = Compare(0);
    oxiflipper_apps::each(&mut compare);
    assert!(compare.0 > 0);
}
