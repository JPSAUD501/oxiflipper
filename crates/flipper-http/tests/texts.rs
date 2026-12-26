// SPDX-License-Identifier: GPL-3.0-only

//! The answers of servers, and the files as Momentum's apps write them.

use oxiflipper_files::{Decimal, Error, Fault};
use oxiflipper_flipper_http::files::{
    Networks, Piece, Pieces, Values, networks_file, read_value, settings_file, value_file, values_file,
};
use oxiflipper_flipper_http::{Json, Network, Reader, Secret, Value, Word};

/// What a reader finds, whatever the size of the pieces.
fn read<const PATHS: usize>(paths: [&str; PATHS], text: &str) -> (Vec<String>, bool) {
    let read = |size| {
        let mut reader = Reader::<PATHS, 12>::new(paths);
        let mut all = Vec::new();
        for mut piece in text.as_bytes().chunks(size) {
            while let Some(found) = reader.next(&mut piece) {
                let value = match found.value {
                    Value::Text(text) => format!("{:?}{}", text.text(), if text.is_cut { " cut" } else { "" }),
                    Value::Number(digits) => digits.to_string(),
                    other => format!("{other:?}"),
                };
                all.push(format!("{}.{} {value}", found.path, found.at));
            }
        }
        (all, reader.is_whole())
    };
    let whole = read(text.len());
    (1..text.len()).for_each(|size| assert_eq!(read(size), whole, "in pieces of {size}"));
    whole
}

#[test]
fn wanted_fields_are_found() {
    let feed = r#"{"feed":[{"id":1,"user":{"message":"no"},"message":"a \"b\" é😀"},
        {"id":-2.5e3, "messages":"no"},{"message":"","flipped":true}],"message":"no"} "#;
    let (found, is_whole) = read(["feed/*/message", "feed/*/id", "feed/*/flipped"], feed);
    assert_eq!(found, ["1.0 1", "0.0 Some(\"a \\\"b\\\" é😀\")", "1.1 -2.5e3", "0.2 Some(\"\")", "2.2 Switch(true)"]);
    assert!(is_whole);

    // Keys with a point and a space, a place in a list, a list of lists, and a text that does not fit.
    let (found, _) = read(["Global Quote/05. price"], r#"{"Global Quote":{"04. low":"1","05. price":"231.59"}}"#);
    assert_eq!(found, ["0.0 Some(\"231.59\")"]);
    assert_eq!(read(["1/0"], r#"[[1],[2,3],4]"#).0, ["0.0 2"]);
    assert_eq!(read(["*"], r#"["12345678901é",null]"#).0, ["0.0 Some(\"12345678901\") cut", "0.1 Null"]);
}

#[test]
fn what_is_no_json_or_is_cut_is_not_whole() {
    for text in ["<!DOCTYPE html>", r#"{"a":1]"#, r#"{"a" 1}"#, "[1,2", r#"["\x"]"#, "[tru]", "{}{}"] {
        assert!(!read(["b"], text).1, "{text}");
    }
}

#[test]
fn what_is_sent_is_one_line_of_json() {
    let number = Json::Decimal(Decimal(-127_450_000), 1);
    let fields = [("t", Json::Text(&"a\"\\\n\u{1}é")), ("d", number), ("l", Json::List(&[Json::Switch(true)]))];
    assert_eq!(Json::Object(&fields).to_string(), r#"{"t":"a\"\\\n\u0001é","d":-127.5,"l":[true]}"#);
    assert_eq!(Json::Decimal(Decimal(700_000), 0).to_string(), "1");
}

fn network(name: &str, password: &str) -> Network {
    let word = |text| Word::new(text).expect("it is short");
    Network { name: word(name), password: Secret::new(word(password)) }
}

/// In pieces that end anywhere.
fn bytes<'a>(mut file: Pieces<'a, impl Iterator<Item = Piece<'a>>>) -> Vec<u8> {
    let mut all = Vec::new();
    let mut piece = [0; 5];
    while let length @ 1.. = file.fill(&mut piece) {
        all.extend(&piece[..length]);
    }
    all
}

#[test]
fn one_value_has_a_nul_or_was_made_by_hand() {
    assert_eq!(bytes(value_file("Casa")), b"Casa\0");
    for file in [&b"Casa\0"[..], b"Casa", b"Casa\r\n"] {
        assert_eq!(read_value(file), Ok("Casa"));
    }
}

#[test]
fn settings_keep_what_is_not_the_network() {
    let old = [3, 0, 0, 0, b'a', b'b', 0, 2, 0, 0, 0, b'c', 0, 5, 0, 0, 0, b'r', b'e', b's', b't', 0];
    let mut values = Values::new(&old);
    assert_eq!(values.network(), Ok(network("ab", "c")));
    assert_eq!(values.next(), Some(Ok("rest")));
    assert_eq!(values.next(), None);
    assert_eq!(bytes(values_file(&["ab", "c", "rest"], b"")), old);

    let new = bytes(settings_file(&network("Casa", "1"), &old));
    assert_eq!(new, bytes(values_file(&["Casa", "1", "rest"], b"")));
    assert_eq!(bytes(settings_file(&network("ab", "c"), b"")), old[..13]);
    // The file was cut.
    assert_eq!(Values::new(&old[..9]).network(), Err(Error { line: 1, fault: Fault::TooFew }));
}

#[test]
fn the_list_of_networks_has_quotes_as_they_are() {
    let networks = [network("Casa", "a\"}b\\"), network("The \"Net\"", ""), network("z", "9")];
    let text = "{\"ssids\":[\n{\"ssid\":\"Casa\",\"password\":\"a\"}b\\\"},\n\
                {\"ssid\":\"The \"Net\"\",\"password\":\"\"},\n{\"ssid\":\"z\",\"password\":\"9\"}\n]}";
    assert_eq!(bytes(networks_file(&networks).expect("they are few")), text.as_bytes());
    assert!(networks_file(&[networks[0]; 26]).is_none());
    for size in 1..text.len() {
        let mut reader = Networks::new();
        let mut found = Vec::new();
        for mut piece in text.as_bytes().chunks(size) {
            while let Some(network) = reader.next(&mut piece) {
                found.push(network.expect("it is right"));
            }
        }
        assert_eq!((found.as_slice(), reader.finish()), (&networks[..], Ok(())), "in pieces of {size}");
    }

    // One that is too long, and the one after it.
    let text = format!("{{\"ssids\":[\n{{\"ssid\":\"{}\",\"password\":\"\"}},\n{{\"ssid\":\"z\"", "x".repeat(64));
    let mut reader = Networks::new();
    assert_eq!(reader.next(&mut text.as_bytes()), Some(Err(Error { line: 2, fault: Fault::TooLong })));
    let mut other: &[u8] = b"Filetype: Flipper";
    let mut reader = Networks::new();
    assert_eq!(reader.next(&mut other), None);
    assert_eq!(reader.finish(), Err(Error { line: 1, fault: Fault::OtherKind }));
}
