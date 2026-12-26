// SPDX-License-Identifier: GPL-3.0-only

//! What an agent reads in a schema is what it gets, and the old messages are the same on this side too.

use oxiflipper_client::{
    Refused, computer, operations,
    oxi::{Actor, HistoryReadResult, Job, Reply, Request, Screen, history_read_result, job, reply, request, screen},
    pb::Main,
    result,
};
use prost::Message as _;
use serde_json::{Value, json};

fn output(operation: &str) -> &'static Value {
    &operations().iter().find(|known| known.name == operation).expect("an operation").output
}

/// Fails when a value has something that the schema does not know, or not something that it promises.
fn follows(schema: &Value, value: &Value, at: &str) {
    match schema["type"].as_str() {
        Some("object") => {
            for name in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                assert!(value.get(name).is_some(), "{at}.{name} is missing");
            }
            for (name, value) in value.as_object().expect(at) {
                follows(&schema["properties"][name], value, &format!("{at}.{name}"));
            }
        }
        Some("array") => value.as_array().expect(at).iter().for_each(|value| follows(&schema["items"], value, at)),
        Some("string") => assert!(value.is_string(), "{at}: {value}"),
        Some("integer") => assert!(value.is_u64(), "{at}: {value}"),
        Some("boolean") => assert!(value.is_boolean(), "{at}: {value}"),
        _ => panic!("{at} is not in the schema"),
    }
}

#[test]
fn what_comes_back_follows_its_schema() {
    let row = screen::Row { node: 1, ok: Some(screen::Action::default()), ..Default::default() };
    let rows = screen::Rows { count: 1, first: 0, rows: vec![row] };
    let look = Screen { content: Some(screen::Content::Rows(rows)), ..Default::default() };
    let entry = history_read_result::Entry { by: Some(Actor::default()), ..Default::default() };
    let page = HistoryReadResult { entries: vec![entry], has_more: true };
    let found = job::Found { result: Some(job::found::Result::TagRead(Default::default())) };
    let cases = [
        ("screen.look", reply::Result::ScreenLook(look)),
        ("history.read", reply::Result::HistoryRead(page)),
        ("job.get", reply::Result::JobGet(Job { found: Some(found.into()), ..Default::default() })),
        ("screen.image", reply::Result::ScreenImage(Default::default())),
        ("events.leave", reply::Result::EventsLeave(Default::default())),
    ];
    for (operation, said) in cases {
        follows(output(operation), &result(&Reply { result: Some(said) }), operation);
    }
}

#[test]
fn a_request_takes_what_its_schema_says_and_nothing_else() {
    let ask = |name: &str, arguments: Value| match oxiflipper_client::request::<Request>(name, arguments.clone()) {
        Err(Refused::Unknown) => oxiflipper_client::request::<computer::Request>(name, arguments).map(|_| ()),
        asked => asked.map(|_| ()),
    };
    for name in operations().iter().map(|operation| operation.name) {
        assert!(ask(name, json!({})).is_ok(), "{name}");
        let misspelled = ask(name, json!({ "pth": 1 }));
        assert!(matches!(misspelled, Err(Refused::Arguments(_))), "{name}: {misspelled:?}");
    }
    let asked =
        oxiflipper_client::request::<Request>("signal.send", json!({ "path": "/ext/subghz/gate.sub", "times": 2 }));
    let expected =
        oxiflipper_client::oxi::SignalSend { path: "/ext/subghz/gate.sub".into(), times: 2, ..Default::default() };
    assert_eq!(asked.expect("a request"), Request { operation: Some(request::Operation::SignalSend(expected)) });
    assert!(matches!(ask("gate.open", json!({})), Err(Refused::Unknown)));
}

#[test]
fn the_old_messages_come_out_as_they_went_in() {
    let lines = include_str!("../../protocol/tests/old_messages.txt").lines();
    for line in lines.filter_map(|line| line.strip_prefix("= ")) {
        let byte = |digits: &[u8]| u8::from_str_radix(std::str::from_utf8(digits).expect("digits"), 16);
        let bytes: Vec<u8> = line.as_bytes().chunks(2).map(|digits| byte(digits).expect("a byte")).collect();
        let main = Main::decode_length_delimited(bytes.as_slice()).expect(line);
        assert!(main.content.is_some(), "{line}");
        assert_eq!(main.encode_length_delimited_to_vec(), bytes);
    }
}
