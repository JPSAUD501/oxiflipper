// SPDX-License-Identifier: GPL-3.0-only

//! What the board says, written by hand from the record that `lib.rs` tells of, and what comes of it.

use oxiflipper_flipper_http::pretend::{Page, Pretend, World};
use oxiflipper_flipper_http::{
    Answer, Ask, Board, Encoded, Json, Method, Network, News, Order, Refused, Request, Secret, Socket, Upload, Word,
};

const URL: &str = "https://catfact.ninja/fact";
const GET: Request<'_> = Request { method: Method::Get, url: &URL, headers: Json::NOTHING };

/// A board and a clock, and in words all that comes of what goes in.
struct Desk {
    board: Board,
    now: u32,
}

impl Desk {
    fn new() -> Self {
        // Its clock goes round in the middle of it.
        Self { board: Board::new(), now: u32::MAX - 700 }
    }

    /// All that goes out now.
    fn sent(&mut self) -> String {
        let mut sent = String::new();
        while let Some(Order::Send(bytes)) = self.board.next(self.now) {
            sent += str::from_utf8(bytes).expect("a command is text");
        }
        sent
    }

    /// Asks, answers the ping, and gives the command.
    fn ask(&mut self, ask: &Ask<'_>) -> String {
        self.board.ask(ask, self.now).expect("nothing else goes on");
        assert_eq!(self.sent(), "[PING]\n");
        assert_eq!(self.hear("[PONG]\r\n"), "");
        self.sent()
    }

    fn hear(&mut self, bytes: impl AsRef<[u8]>) -> String {
        let mut bytes = bytes.as_ref();
        let mut news = String::new();
        while let Some(new) = self.board.feed(&mut bytes, self.now) {
            write(&mut news, new);
        }
        news
    }

    /// Lets time go by, and wakes the board when it wants to be.
    fn wait(&mut self, milliseconds: u32) -> String {
        let end = self.now.wrapping_add(milliseconds);
        let mut news = String::new();
        while let Some(at) = self.board.wakes().filter(|at| end.wrapping_sub(*at) as i32 >= 0) {
            self.now = at;
            while let Some(new) = self.board.tick(at) {
                write(&mut news, new);
            }
            while let Some(Order::Send(_)) = self.board.next(at) {}
        }
        self.now = end;
        news
    }
}

/// The bytes of a body are one text, however many pieces they came in.
fn write(out: &mut String, news: News<'_>) {
    match news {
        News::Body(bytes) => *out += &bytes.to_string(),
        News::Answer(Answer { status, length }) => *out += &format!("<{status} {length:?}>"),
        News::Text(text) => *out += &format!("<text {text}>"),
        News::Network(name) => *out += &format!("<{name}>"),
        News::Message(text) => *out += &format!("<message {text}>"),
        News::Joined(name) => *out += &format!("<joined {name}>"),
        News::End(Ok(done)) => *out += &format!("<{done:?}>"),
        News::End(Err(fault)) => *out += &format!("<{fault:?}>"),
        other => *out += &format!("<{other:?}>"),
    }
}

#[test]
fn a_page_is_the_same_however_it_is_cut() {
    let page = "[GET/SUCCESS]{\"Status-Code\":200,\"Content-Length\":29}\r\n[GET/END]\r\n\r\n[GET/END]\r\nyes\r\n\
                \r\n\r\n[GET/END]\r\n";
    for size in 1..page.len() {
        let mut desk = Desk::new();
        let command = desk.ask(&Ask::Request(&GET));
        assert_eq!(command, "[GET/BYTES]{\"url\":\"https://catfact.ninja/fact\",\"headers\":{}}\n");
        let news: String = page.as_bytes().chunks(size).map(|piece| desk.hear(piece)).collect();
        assert_eq!(news, "<200 Some(29)>[GET/END]\r\n\r\n[GET/END]\r\nyes\r\n<Whole>", "in pieces of {size}");
    }
}

#[test]
fn without_a_length_the_end_is_what_nothing_follows() {
    let mut desk = Desk::new();
    desk.ask(&Ask::Request(&GET));
    assert_eq!(desk.hear("[GET/SUCCESS]{\"Status-Code\":404,\"Content-Length\":-1}\r\n"), "<404 None>");
    assert_eq!(desk.hear("one\r\n\r\n[GET/END]\r\n"), "one");
    assert_eq!(desk.wait(499), "");
    assert_eq!(desk.hear("two\r\n\r\n[GET/END]\r\n"), "\r\n\r\n[GET/END]\r\ntwo");
    assert_eq!(desk.wait(500), "<Unmeasured>");
}

#[test]
fn what_did_not_come_is_missed() {
    let heads = "[GET/SUCCESS]{\"Status-Code\":200,\"Content-Length\":100}\r\n";
    let cases = [
        // The server stopped, and the board said so.
        ("1234567890\r\n\r\n[GET/END]\r\n", "1234567890<Cut { missing: Some(90) }>"),
        // The board is gone.
        ("1234567890", "1234567890<Cut { missing: Some(90) }>"),
        ("[ERROR] Not enough memory to start processing the response.\r\n", "<BoardMemory>"),
    ];
    for (body, news) in cases {
        let mut desk = Desk::new();
        desk.ask(&Ask::Request(&GET));
        desk.hear(heads);
        assert_eq!(desk.hear(body) + &desk.wait(5_000), news);
    }
    // One byte was lost on the way, so the body has the first half of the end of a line.
    let mut desk = Desk::new();
    desk.ask(&Ask::Request(&GET));
    let news = desk.hear("[GET/SUCCESS]{\"Status-Code\":200,\"Content-Length\":4}\r\n123\r\n\r\n[GET/END]\r\n");
    assert_eq!(news, "<200 Some(4)>123\r<Damaged>");
}

#[test]
fn an_answer_can_be_empty_and_a_request_can_fail() {
    let cases = [
        (
            "[GET/SUCCESS]{\"Status-Code\":204,\"Content-Length\":0}\r\n\
             [ERROR] GET request failed or returned empty data.\r\n",
            "<204 Some(0)><Empty>",
        ),
        (
            "[GET/SUCCESS]{\"Status-Code\":200,\"Content-Length\":-1}\r\n\
             [ERROR] GET request failed or returned empty data.\r\n",
            "<200 None><Empty>",
        ),
        (
            "[ERROR] GET Request Failed, error: connection refused\r\n\
             [ERROR] GET request failed or returned empty data.\r\n",
            "<NoServer>",
        ),
        ("[ERROR] Not connected to Wifi. Failed to reconnect.\r\n", "<NoNetwork>"),
        // This one has no end of a line.
        ("[ERROR] Failed to parse JSON.", "<NotUnderstood>"),
        ("", "<Unanswered>"),
    ];
    for (heard, news) in cases {
        let mut desk = Desk::new();
        desk.ask(&Ask::Request(&GET));
        assert_eq!(desk.hear(heard) + &desk.wait(30_000), news, "{heard}");
    }
}

#[test]
fn a_board_that_cannot_send_in_parts_is_asked_again() {
    let mut desk = Desk::new();
    let headers = [("Accept", Json::Text(&"a"))];
    let post = Request { method: Method::Post(Json::Number(1)), url: &"http://a/", headers: Json::Object(&headers) };
    let command = desk.ask(&Ask::Request(&post));
    let fields = "{\"url\":\"http://a/\",\"headers\":{\"Accept\":\"a\"},\"payload\":1}\n";
    assert_eq!(command, format!("[POST/BYTES]{fields}"));
    assert_eq!(desk.hear("[ERROR] streamBytes not implemented for BW16. and more\r\n"), "");
    assert_eq!(desk.sent(), format!("[POST/HTTP]{fields}"));
    let heard = "HTTP/1.1 200 OK\r\nServer: x\r\ncontent-length: 2\r\n\r\nok\r\n\r\n[POST/END]\r\n";
    assert_eq!(desk.hear(heard), "<200 Some(2)>ok<Whole>");
}

#[test]
fn what_was_stopped_does_not_get_into_the_next_answer() {
    let mut desk = Desk::new();
    desk.ask(&Ask::Request(&GET));
    desk.hear("[GET/SUCCESS]{\"Status-Code\":200,\"Content-Length\":90}\r\nabc");
    desk.board.stop();
    desk.board.ask(&Ask::Version, desk.now).expect("it is stopped");
    assert_eq!(desk.sent(), "[PING]\n");
    assert_eq!(desk.hear("def\r\n[PONG]\r\n2.1.4\r\nWiFi connected to me\r\n\r\n[GET/END]\r\n[PONG]\r\n"), "");
    assert_eq!(desk.sent(), "");
    desk.now = desk.now.wrapping_add(500);
    assert!(desk.board.tick(desk.now).is_none());
    assert_eq!(desk.sent(), "[VERSION]\n");
    assert_eq!(desk.hear("2.2.0\r\n"), "<text 2.2.0><Done>");
}

#[test]
fn nothing_gets_into_a_file_that_was_stopped() {
    let upload = Upload { url: &"https://up/", headers: Json::NOTHING, kind: "text/plain", size: 300 };
    let stopped = || {
        let mut desk = Desk::new();
        desk.ask(&Ask::Upload(&upload));
        desk.hear("[FILE/READY]\r\n");
        assert!(matches!(desk.board.next(desk.now), Some(Order::Upload { most: 128 })));
        desk.board.sent(128, desk.now);
        desk.board.stop();
        desk.board.ask(&Ask::Version, desk.now).expect("it is stopped");
        desk
    };
    // The board says that it waits no more, or it said so and nobody heard it.
    let mut desk = stopped();
    assert_eq!(desk.wait(5_000) + &desk.sent(), "");
    assert_eq!(desk.hear("[ERROR] Upload timed out waiting for data.\r\n") + &desk.sent(), "[PING]\n");
    let mut desk = stopped();
    assert_eq!(desk.wait(5_999) + &desk.sent(), "");
    desk.now = desk.now.wrapping_add(1);
    assert!(desk.board.tick(desk.now).is_none());
    assert_eq!(desk.sent(), "[PING]\n");
}

#[test]
fn a_board_that_starts_is_waited_for() {
    let mut desk = Desk::new();
    desk.board.ask(&Ask::IsJoined, desk.now).expect("nothing else goes on");
    assert_eq!(desk.wait(9_000), "");
    assert_eq!(desk.hear("WiFi connected to Casa\r\n[PONG]\r\n[PONG]\r\n"), "");
    desk.wait(500);
    assert_eq!(desk.hear("true\r\n"), "<IsJoined(true)><Done>");
    // And one that is not there, for a while.
    desk.board.ask(&Ask::Presence, desk.now).expect("nothing else goes on");
    assert_eq!(desk.wait(12_000), "<NoBoard>");
}

#[test]
fn names_of_networks_come_as_they_are() {
    let mut desk = Desk::new();
    assert_eq!(desk.ask(&Ask::Scan), "[WIFI/SCAN]\n");
    let heard = b"[GET/SUCCESS]\r\n{\"networks\":[\"Caf\xC3\xA9\",\"a \"b\" ]\",\"\",\"\xFF\"]}\r\n\r\n[GET/END]\r\n";
    assert_eq!(desk.hear(heard), "<Café><a \"b\" ]><><\u{FFFD}><Done>");
    desk.ask(&Ask::Scan);
    assert_eq!(desk.hear("[GET/SUCCESS]\r\n{\"networks\":[]}\r\n\r\n[GET/END]\r\n"), "<Done>");
}

#[test]
fn both_versions_say_how_a_network_was_saved() {
    let password = Secret::new(Word::new("a\"b\\c").expect("it is short"));
    let network = Network { name: Word::new("Casa").expect("it is short"), password };
    assert!(!format!("{network:?}").contains('\\'));
    let cases = [
        ("[SUCCESS] WiFi settings saved and WiFi connected successfully.", "<Done>"),
        ("[SUCCESS] WiFi settings saved and connected.", "<Done>"),
        ("[SUCCESS] WiFi settings saved.", "<Kept>"),
        ("[ERROR] Failed to connect to WiFi.", "<NotJoined>"),
        ("[ERROR] WiFi settings saved but failed to connect.", "<KeptNotJoined>"),
        ("[ERROR] Connected to WiFi but failed to save settings to file.", "<NotKept>"),
        ("[ERROR] Failed to parse JSON: InvalidInput", "<NotUnderstood>"),
    ];
    for (heard, news) in cases {
        let mut desk = Desk::new();
        let command = desk.ask(&Ask::Save(&network));
        assert_eq!(command, "[WIFI/SAVE]{\"ssid\":\"Casa\",\"password\":\"a\\\"b\\\\c\"}\n");
        assert_eq!(desk.hear(format!("{heard}\r\n")), news);
    }
}

#[test]
fn what_the_board_would_not_survive_is_refused() {
    let mut board = Board::new();
    let mut ask = |headers, body| {
        let request = Request { method: Method::Post(body), url: &"http://a/", headers };
        board.ask(&Ask::Request(&request), 0)
    };
    let many = [("a", Json::Text(&"b")); 11];
    let long = "x".repeat(1_000);
    assert_eq!(ask(Json::Object(&many), Json::NOTHING), Err(Refused::TooManyHeaders));
    assert_eq!(ask(Json::Written("[]"), Json::NOTHING), Err(Refused::NotJson));
    assert_eq!(ask(Json::NOTHING, Json::Written("{\"a\":")), Err(Refused::NotJson));
    assert_eq!(ask(Json::NOTHING, Json::Text(&long)), Err(Refused::TooLong));
    assert_eq!(ask(Json::Written("{\"a\":\r\n\"b\"}"), Json::Written("{\"key\": \"value\"}")), Ok(()));
    assert_eq!(ask(Json::NOTHING, Json::NOTHING), Err(Refused::Busy));
}

/// Joins a board and a pretend one until neither says anything.
fn talk(desk: &mut Desk, other: &mut Pretend<'_>, file: &[u8]) -> String {
    let mut news = String::new();
    let mut sent = 0;
    loop {
        let mut out = match desk.board.next(desk.now) {
            Some(Order::Send(bytes)) => bytes.to_vec(),
            Some(Order::Upload { most }) => {
                let part = file[sent..].iter().copied().take(most).collect::<Vec<_>>();
                sent += part.len();
                desk.board.sent(part.len(), desk.now);
                part
            }
            None => return news,
        };
        let mut out = &*std::mem::take(&mut out);
        while !out.is_empty() {
            other.hear(&mut out);
            let mut piece = [0; 7];
            while let length @ 1.. = other.say(&mut piece) {
                news += &desk.hear(&piece[..length]);
            }
        }
    }
}

#[test]
fn an_app_can_be_tried_without_a_board() {
    let word = format!("https://a/{}", Encoded("são & b"));
    assert_eq!(word, "https://a/s%C3%A3o%20%26%20b");
    let page = |url, body: &'static [u8]| Page { url, status: 200, length: Some(body.len() as u32), body };
    let pages = [page(&word, b"found"), page("https://up/", b"took it"), page("ws://a/", b"")];
    let world =
        World { networks: &[("Casa", "1234"), ("Rua", "x")], joined: None, pages: &pages, messages: &["hi", "you"] };
    let mut other = Pretend::new(world);
    let mut desk = Desk::new();
    let mut ask = |ask: Ask<'_>, file: &[u8]| {
        desk.board.ask(&ask, desk.now).expect("the one before is over");
        talk(&mut desk, &mut other, file)
    };
    let get = Request { method: Method::Get, url: &word, headers: Json::NOTHING };
    assert_eq!(ask(Ask::Request(&get), b""), "<NoNetwork>");
    assert_eq!(ask(Ask::Scan, b""), "<Casa><Rua><Done>");
    let word = |text| Word::new(text).expect("it is short");
    let network = |password| Network { name: word("Casa"), password: Secret::new(word(password)) };
    assert_eq!(ask(Ask::Save(&network("4321")), b""), "<NotJoined>");
    assert_eq!(ask(Ask::Save(&network("1234")), b""), "<Done>");
    assert_eq!(ask(Ask::NetworkName, b""), "<text Casa><Done>");
    assert_eq!(ask(Ask::PublicAddress, b""), "<text 203.0.113.7><Done>");
    assert!(ask(Ask::Commands, b"").ends_with("[WIFI/DISCONNECT]<Done>"));
    assert_eq!(ask(Ask::Request(&get), b""), "<200 Some(5)>found<Whole>");
    let file = [b'\n'; 300];
    let upload = Upload { url: &"https://up/", headers: Json::NOTHING, kind: "text/plain", size: 300 };
    assert_eq!(ask(Ask::Upload(&upload), &file), "<200 Some(7)>took it<Whole>");
    let socket = Socket { url: &"ws://a/", port: 80, headers: Json::NOTHING };
    assert_eq!(ask(Ask::Socket(&socket), b""), "<Opened><message hi>");

    let position = [("x", Json::Decimal(oxiflipper_files::Decimal(381_000_000), 1))];
    desk.board.say(&Json::Object(&position)).expect("it is short");
    assert_eq!(talk(&mut desk, &mut other, b""), "<message you>");
    assert_eq!(desk.board.say(&"x".repeat(129)), Err(Refused::TooLong));
    desk.board.stop();
    assert_eq!(talk(&mut desk, &mut other, b""), "<Done>");
}
