// SPDX-License-Identifier: GPL-3.0-only

//! Against Momentum's app, the vectors of BIP39 and BIP32, and bip-utils. `tools/codes/flipbip.py` says who said what.

use oxiflipper_flipbip::{
    keys::{HARD, Known, Multiply, Node, Stretch},
    phrase::Phrase,
    vault::{Lack, load, save, save_codes},
    wallet::{ADDRESSES, Coin, Key, Wallet, Work},
};
use oxiflipper_golden::{Case, Golden, open};
use oxiflipper_kit::Card;
use oxiflipper_stage::Slot;

/// The cases that begin with this name, of which there are this many.
fn cases<'a>(golden: &'a Golden, name: &'a str, count: usize) -> impl Iterator<Item = &'a Case> {
    let cases = move || golden.cases().iter().filter(move |case| case.name().starts_with(name));
    assert_eq!(cases().count(), count, "{name}");
    cases()
}

fn phrase(case: &Case) -> Phrase {
    Phrase::read(case.get("phrase")).expect("a phrase of BIP39")
}

fn passphrase(case: &Case) -> String {
    String::from_utf8(case.quoted("passphrase")).expect("a text")
}

fn whole<T>(mut go_on: impl FnMut() -> Option<T>) -> T {
    (0..1_000).find_map(|_| go_on()).expect("an end")
}

fn wallet(case: &Case) -> Wallet {
    let coin = Coin::ALL.into_iter().find(|coin| coin.sign() == case.get("coin")).expect("a coin");
    let mut work = Work::new(coin, &phrase(case), &passphrase(case));
    whole(|| work.go_on())
}

#[test]
fn a_wallet_has_the_keys_and_addresses_that_momentum_gives() {
    for case in cases(&open("apps/flipbip"), "wallet ", 36) {
        let wallet = wallet(case);
        assert_eq!(wallet.seed.as_slice(), case.hex("seed"), "{}", case.name());
        for (key, name) in Key::ALL.into_iter().zip([
            "root private",
            "account private",
            "account public",
            "branch private",
            "branch public",
        ]) {
            let text = wallet.key(key);
            assert_eq!(text.as_str(), case.get(name), "{}", case.name());
            assert!(text.as_str().starts_with(wallet.coin.beginning(key)), "{}", case.name());
        }
        let shown: Vec<String> = (0..ADDRESSES).map(|at| wallet.address(at).as_str().to_owned()).collect();
        assert_eq!(shown, case.all("shown").collect::<Vec<_>>(), "{}", case.name());
    }
}

/// Any other coin goes on from the seed of the first one.
#[test]
fn another_coin_from_the_same_seed_is_the_same_as_from_the_phrase() {
    let golden = open("apps/flipbip");
    let known: Vec<Wallet> = cases(&golden, "wallet ", 36).skip(24).take(4).map(wallet).collect();
    for other in &known {
        let mut work = Work::with_seed(other.coin, known[0].seed.clone());
        assert_eq!(whole(|| work.go_on()).key(Key::BranchPublic).as_str(), other.key(Key::BranchPublic).as_str());
    }
}

#[test]
fn a_saved_code_is_the_file_that_momentum_writes() {
    for case in cases(&open("apps/flipbip"), "wallet ", 36) {
        let (wallet, mut slot) = (wallet(case), Slot::default());
        save_codes(&mut slot, &wallet).expect("a card with room");
        for (at, theirs) in case.all("code").enumerate() {
            let ours = slot.text(&format!("{}{at:02}.qrcode", case.get("coin"))).expect("a code for each address");
            let theirs = String::from_utf8(oxiflipper_golden::unquote(theirs)).expect("a text");
            // Its addresses of Ethereum are in small letters.
            let is_same = if wallet.coin == Coin::Ethereum { str::eq_ignore_ascii_case } else { str::eq };
            assert!(is_same(ours, &theirs), "{}: {ours}", case.name());
        }
        assert_eq!(slot.names().count(), ADDRESSES);
    }
}

#[test]
fn a_phrase_is_what_bip39_makes_of_chance() {
    for case in cases(&open("apps/flipbip"), "words ", 24) {
        let phrase = Phrase::of_entropy(&case.hex("entropy")).expect("one of the sizes");
        assert_eq!(phrase.text().as_str(), case.get("phrase"));
        assert_eq!(Phrase::read(case.get("phrase")).expect("the same").words(), phrase.words());
    }
}

#[test]
fn words_are_taken_when_momentum_takes_them() {
    for case in cases(&open("apps/flipbip"), "check ", 15) {
        let text = case.quoted("text");
        let ours = Phrase::read(str::from_utf8(&text).expect("a text")).is_some();
        assert_eq!(ours, case.get("is taken") == "yes", "{}", case.name());
    }
}

/// Each is a letter of the keyboard, or words with more than one of them.
#[test]
fn an_accent_in_a_passphrase_is_what_other_wallets_make_of_it() {
    for case in cases(&open("apps/flipbip"), "accents ", 50) {
        assert!(oxiflipper_flipbip::passphrase::can_be(&passphrase(case)));
        let mut stretch = Stretch::new(&phrase(case), &passphrase(case));
        assert_eq!(whole(|| stretch.go_on()).as_slice(), case.hex("seed"), "{}", passphrase(case));
    }
}

fn slot(case: &Case, names: [&str; 2]) -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    names.into_iter().zip(["key", "data"]).for_each(|(name, field)| slot.put(name, &case.quoted(field)));
    slot
}

#[test]
fn the_files_of_momentum_open() {
    for case in cases(&open("apps/flipbip"), "files ", 11) {
        for names in [[".flipbip.key", ".flipbip.dat"], [".flipbip.key.bak", ".flipbip.dat.bak"]] {
            let opened = load(&mut slot(case, names));
            match case.get("phrase") {
                // Momentum takes the last letter from a key without the end of its line, so its own app loses the
                // wallet when a computer saved the file. All of it is there.
                "refused" if case.name() == "files with no last line" => assert!(opened.is_ok()),
                "refused" => assert_eq!(opened.err(), Some(Lack::Broken), "{}", case.name()),
                phrase => {
                    let opened = opened.map(|opened| opened.text().as_str().to_owned());
                    assert_eq!(opened.as_deref(), Ok(phrase), "{}", case.name());
                }
            }
        }
    }
}

/// Momentum's app was given these keys and wrote these files, so it opens them.
#[test]
fn the_files_we_write_are_those_of_momentum() {
    for case in cases(&open("apps/flipbip"), "our files ", 3) {
        let mut slot = Slot::new(Card::In(&[]));
        save(&mut slot, &phrase(case)).expect("a card with room");
        for (name, field) in [(".flipbip.key", "key"), (".flipbip.dat", "data")] {
            assert_eq!(slot.text(name).map(str::as_bytes), Some(&*case.quoted(field)), "{}", case.name());
            assert_eq!(slot.text(&format!("{name}.bak")), slot.text(name), "{}", case.name());
        }
        assert_eq!(slot.names().count(), 4);
    }
}

fn known(node: Node) -> Known {
    let mut point = Multiply::new(node.secret());
    Known { public: whole(|| point.go_on()).short, node }
}

#[test]
fn the_tree_is_the_one_of_bip32() {
    for case in cases(&open("apps/flipbip"), "path ", 17) {
        let mut here = known(Node::root(&case.hex("seed")));
        for number in case.get("indexes").split(' ').filter(|number| *number != "-") {
            let number: u32 = number.parse().expect("a number");
            let child = here.child(number);
            if number >= HARD {
                assert_eq!(here.node.hard_child(number).secret(), child.secret(), "{}", case.name());
            }
            here = known(child);
        }
        assert_eq!(here.node.text(0x0488_ade4).as_str(), case.get("private"), "{}", case.name());
        assert_eq!(here.text(0x0488_b21e).as_str(), case.get("public"), "{}", case.name());
    }
}
