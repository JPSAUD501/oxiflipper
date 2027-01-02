// SPDX-License-Identifier: GPL-3.0-only

//! Each screen with made-up things in it.

use oxiflipper_design::{Scroll, Text};
use oxiflipper_packages::Version;
use oxiflipper_ports::parts::{Part, State};
use oxiflipper_update::Reason;
use oxiflipper_updating::Reader;

use crate::{Offer, Page, Parts};

const AREAS: [&str; 4] = ["infrared", "subghz", "nfc", "rfid"];

fn on(page: Page, wants: &str, states: [State; 4], offer: Offer) -> Parts {
    let mut parts = Parts { page, wants: Text::of(wants), here: Text::of("1.3.0"), offer, ..Parts::default() };
    for (area, state) in AREAS.into_iter().zip(states) {
        parts.stands.push(Part { area: Text::of(area), state }, parts.here.as_str());
    }
    (parts.is_whole, parts.why) = (parts.stands.is_whole(), parts.stands.why(parts.here.as_str()));
    parts
}

fn package(other: Option<Version>) -> Offer {
    let [major, minor, patch] = other.unwrap_or([1, 3, 0]);
    let version = Text::<16>::from_format(format_args!("{major}.{minor}.{patch}"));
    let version = version.as_str();
    Offer::Package {
        place: Text::from_format(format_args!("update/oxiflipper-{version}/update.fuf")),
        name: Text::from_format(format_args!("Oxiflipper {version}")),
        other,
        needs: 0,
    }
}

pub fn scenes(give: &mut dyn FnMut(&'static str, Parts)) {
    use State::{Damaged, Here, Missing, Other};
    let none = [Missing; 4];
    let found = |wants, states, offer| on(Page::Found, wants, states, offer);
    let nfc = |page| on(page, "nfc", none, package(None));

    give("", nfc(Page::Look { is_after: false }));
    give("", nfc(Page::Look { is_after: true }));
    give("missing", found("nfc", none, package(None)));
    give("older", found("nfc", [Other(Some([1, 2, 0])); 4], package(None)));
    give("newer", found("nfc", [Other(Some([1, 4, 0])); 4], package(None)));
    give("other", found("nfc", [Other(None); 4], package(None)));
    give("damaged", found("", [Here, Damaged, Here, Here], package(None)));
    give("none", found("infrared.learn", none, Offer::Nothing));
    give("older-none", found("nfc", [Other(Some([1, 2, 0])); 4], Offer::Nothing));
    give("another", found("nfc", none, package(Some([1, 4, 0]))));
    give("half", found("nfc", none, Offer::Broken(Reason::NotWhole)));
    give("broken", found("", none, Offer::Broken(Reason::Damaged)));
    // When not even this area is on the card.
    give("bare", nfc(Page::Seek { is_after: false }));
    give("bare", nfc(Page::Seek { is_after: true }));
    give("bare-missing", on(Page::Lacks, "nfc", none, package(None)));
    give("bare-older", on(Page::Lacks, "nfc", [Other(Some([1, 2, 0])); 4], package(None)));
    give("bare-none", on(Page::Lacks, "infrared.learn", none, Offer::Nothing));
    give("bare-half", on(Page::Lacks, "nfc", none, Offer::Broken(Reason::NotWhole)));
    give("", nfc(Page::How { scroll: Scroll::default() }));
    give("", nfc(Page::Ask { selected: 0 }));
    give("another", on(Page::Ask { selected: 0 }, "nfc", none, package(Some([1, 4, 0]))));
    let putting = |restarts| Page::PutBack { place: None, may_be_unsigned: true, reader: Reader::default(), restarts };
    give("", nfc(putting(false)));
    give("", nfc(putting(true)));
    give("", nfc(Page::Battery));
    give("", nfc(Page::InUse));
    give("", on(Page::AllHere { refused: None }, "nfc", [Here; 4], Offer::Nothing));
    give("alone", on(Page::AllHere { refused: None }, "", [Here; 4], Offer::Nothing));
    give("again", on(Page::NotBack(None), "nfc", [Here, Here, Damaged, Here], package(None)));
    give("package", nfc(Page::NotBack(Some(Reason::Damaged))));
    give("card", nfc(Page::NotBack(Some(Reason::CardWrite))));
    give("", nfc(Page::NotRestarted));
}
