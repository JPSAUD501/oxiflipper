// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_apps::{Visit, each};
use oxiflipper_design::{Drawing, Icon};
use oxiflipper_kit::App;

/// Of 81 dots. With fewer that differ, two pictures are one at the size of the display.
const APART: usize = 12;

#[derive(Default)]
struct Apps(Vec<(&'static str, Drawing<'static>)>);

impl Visit for Apps {
    fn visit<A: App>(&mut self) {
        self.0.extend(A::ICON.map(|icon| (A::ABOUT.id, icon)));
    }
}

#[test]
fn no_app_looks_like_another_or_like_an_icon_of_the_firmware() {
    let mut apps = Apps::default();
    each(&mut apps);
    let ours: Vec<_> = Icon::ALL.iter().map(|icon| (format!("{icon:?}"), *icon.drawing())).collect();
    for (at, (id, icon)) in apps.0.iter().enumerate() {
        let others = apps.0[at + 1..].iter().map(|(id, icon)| (String::from(*id), *icon));
        for (other, drawing) in others.chain(ours.iter().cloned()) {
            let places = (0..Icon::SIZE).flat_map(|y| (0..Icon::SIZE).map(move |x| (x, y)));
            let apart = places.filter(|(x, y)| icon.is_dark(*x, *y) != drawing.is_dark(*x, *y)).count();
            assert!(apart >= APART, "{id} and {other} differ in {apart} dots");
        }
    }
}
