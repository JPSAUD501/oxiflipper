// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes};

#[derive(Deserialize)]
struct State {
    on: bool,
    every: u32,
    power: u32,
    #[serde(rename = "type")]
    network: u32,
    shows_address: bool,
    address: String,
    data: String,
    #[serde(default)]
    asked: Vec<String>,
    file: Option<String>,
}

#[derive(Deserialize)]
struct Failed {
    error: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Imported {
    Failed(Failed),
    Tag(State),
}

const HEADER: &str = "Filetype: FindMy Flipper State\nVersion: 1\n";
const APPLE: &str = "1E FF 4C 00 12 19 00 9B 3D 41 7A C2 58 0E F3 16 6D A4 2F 88 51 CB 07 E9 34 72 BD 60 1C 02 00";
/// Made up, in the form of each: the service, and numbers that change.
const SAMSUNG: &str = "02 01 04 1B 16 5A FD 13 4F 0A 2C 81 97 D5 60 3E B8 11 7C 09 42 AA 5D E3 28 F6 01 94 CC 37 02";
const TILE: &str = "02 01 06 03 03 ED FE 0D 16 ED FE 02 00 5B 1E 90 A7 D4 36 C8 0F";
const ADDRESS: &str = "20 AB 77 09 5E C1";

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    book.write("findmy/state", states(oracle));
    book.write("findmy/import", imports(oracle));
}

fn states(oracle: &mut Oracle) -> Vec<Case> {
    let file = |network: &str, data: &str| {
        format!(
            "{HEADER}beacon_active: true\nbroadcast_interval: 3\ntransmit_power: 4\n{network}show_mac: true\n\
             mac: {ADDRESS}\ndata: {data}\n"
        )
    };
    let apple = file("tag_type: 0\n", APPLE);
    let mut files = vec![
        ("apple".to_owned(), 100, apple.clone()),
        ("samsung".to_owned(), 100, file("tag_type: 1\n", SAMSUNG)),
        ("tile".to_owned(), 100, file("tag_type: 2\n", TILE)),
        ("before there were others".to_owned(), 100, file("", APPLE).replace("show_mac: true\n", "")),
        ("no file yet".to_owned(), 100, String::new()),
        ("another kind".to_owned(), 100, apple.replace("FindMy", "Found")),
        ("newer".to_owned(), 100, apple.replace("Version: 1", "Version: 2")),
        ("without an address".to_owned(), 100, apple.replace("mac: 20", "mac:")),
        ("a digit too few".to_owned(), 100, apple.replace("02 00\n", "02\n")),
        ("apple's data as samsung's".to_owned(), 100, file("tag_type: 1\n", APPLE)),
    ];
    for percent in [81, 80, 51, 50, 21, 20, 0] {
        files.push((format!("battery at {percent}"), percent, apple.clone()));
    }
    for every in [1, 10] {
        let wanted = format!("broadcast_interval: {every}");
        files.push((format!("every {every} s"), 100, apple.replace("broadcast_interval: 3", &wanted)));
    }
    for power in [0, 6] {
        files.push((format!("{power} dBm"), 100, apple.replace("power: 4", &format!("power: {power}"))));
    }

    let mut cases = Vec::new();
    for (name, percent, file) in files {
        let mut case = Case::new(name);
        case.add("percent", percent);
        case.add("read", quote(file.as_bytes()));
        if let Ok(state) = oracle.ask::<State>(&format!("findmy state {percent} {}", quote(file.as_bytes()))) {
            put_state(&mut case, &state);
            state.asked.iter().for_each(|line| case.add("asked", line));
            case.add("file", quote(&bytes(&state.file.expect("it is saved"))));
        }
        cases.push(case);
    }
    cases
}

fn put_state(case: &mut Case, state: &State) {
    case.add("on", state.on);
    case.add("every", state.every);
    case.add("power", state.power);
    case.add("network", state.network);
    case.add("shows_address", state.shows_address);
    case.add("address", &state.address);
    case.add("data", &state.data);
}

fn imports(oracle: &mut Oracle) -> Vec<Case> {
    const NAME: &str = "C1-5E-09-77-AB-20_2026-12-25 10_20_30.txt";
    let log = |data: &str| {
        let data = data.replace(' ', "");
        format!("2026-12-25 10:20:30.456, -61 dBm, 0x{data}\n2026-12-25 10:20:31.512, -58 dBm, 0x00\n")
    };
    // Bytes that hit both of the digits that other forms of Base64 write differently.
    let key = "+/v7Pz8AESIzRFVmd4iZqrvM3e7/ECAwQFBgcA==";
    // From where, the network that the person chose, the name of the file, and what is in it.
    let files = [
        ("nrf", "apple", 0, NAME, log(APPLE)),
        ("nrf", "samsung", 1, NAME, log(SAMSUNG)),
        ("nrf", "tile", 2, NAME, log(TILE)),
        ("nrf", "small letters", 2, "c1-5e-09-77-ab-20.txt", log(TILE).to_lowercase().replace("dbm", "dBm")),
        ("nrf", "end of a line of windows", 2, NAME, log(TILE).replace('\n', "\r\n")),
        ("nrf", "another network", 0, NAME, log(TILE)),
        ("nrf", "a digit is missing", 2, NAME, log(&TILE[..TILE.len() - 1])),
        ("nrf", "not a digit", 2, NAME, log(&TILE.replace("5B", "5G"))),
        ("nrf", "a name without an address", 2, "tile.txt", log(TILE)),
        ("nrf", "a name with other letters", 2, "my tile of the red bag.txt", log(TILE)),
        ("nrf", "another text", 2, NAME, "Nothing was heard\n".to_owned()),
        ("haystack", "public key", 0, "keys.keys", format!("Private key: AAAA\nPublic key: {key}\n")),
        ("haystack", "advertisement key", 0, "keys.keys", format!("Advertisement key: {key}\nPrivate key: AAAA\n")),
        ("haystack", "end of windows", 0, "keys.keys", format!("Public key: {key}\r\n")),
        ("haystack", "without its end", 0, "keys.keys", format!("Public key: {key}")),
        ("haystack", "two keys", 0, "keys.keys", format!("Public key: {key}\nPublic key: AAAA\n")),
        ("haystack", "no key", 0, "keys.keys", format!("Private key: {key}\n")),
    ];
    let mut cases = Vec::new();
    for (from, name, network, path, text) in files {
        let mut case = Case::new(format!("{from}: {name}"));
        case.add("chosen", network);
        case.add("name", path);
        case.add("text", quote(text.as_bytes()));
        let path = quote(format!("/ext/apps_data/findmy/{path}").as_bytes());
        let question = format!("findmy import {from} {network} {path} {}", quote(text.as_bytes()));
        match oracle.ask::<Imported>(&question) {
            Ok(Imported::Tag(state)) => {
                case.add("network", state.network);
                case.add("address", &state.address);
                case.add("data", &state.data);
            }
            Ok(Imported::Failed(failed)) => case.add("error", failed.error.replace('\n', " ")),
            Err(trouble) => case.add("trouble", trouble),
        }
        cases.push(case);
    }
    cases
}
