// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use oxiflipper_golden::{Case, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;
use serde_json::Value;

use crate::Book;
use crate::chance::{Chance, how_many};

#[derive(Deserialize)]
struct Heard {
    latitude: Option<f64>,
    longitude: Option<f64>,
    satellites: i32,
    hour: u8,
    minute: u8,
    second: u8,
}

#[derive(Deserialize)]
struct Way {
    text: String,
}

/// Where Momentum looks for a signal from. The signal was captured at the second place.
const WAYS: [(&str, [f64; 4]); 14] = [
    ("the same place", [-23.561414, -46.655881, -23.561414, -46.655881]),
    ("a few steps north", [-23.561414, -46.655881, -23.561214, -46.655881]),
    ("across the street", [-23.561414, -46.655881, -23.561600, -46.655600]),
    ("Sao Paulo to Rio", [-23.550520, -46.633308, -22.906847, -43.172897]),
    ("Rio to Sao Paulo", [-22.906847, -43.172897, -23.550520, -46.633308]),
    ("Helsinki, 1 km north and 1 km east", [60.169857, 24.938379, 60.178850, 24.956458]),
    ("Tromso to the east", [69.649205, 18.955324, 69.649205, 19.955324]),
    ("London to New York", [51.507351, -0.127758, 40.712784, -74.005941]),
    ("over the date line", [-17.713371, 179.900000, -17.713371, -179.900000]),
    ("over the pole", [89.0, 0.0, 89.0, 180.0]),
    ("one kilometer", [0.0, 0.0, 0.0, 0.008993]),
    ("just over one kilometer", [0.0, 0.0, 0.008994, 0.0]),
    ("southwest", [10.0, 10.0, 9.99, 9.99]),
    ("almost to the other side", [10.0, 20.0, -9.0, -161.0]),
];

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let named = named().into_iter().map(|(name, text)| (name.to_owned(), text.into_bytes()));
    let made_up = (0..how_many(80)).map(|number| (format!("made-up {number}"), made_up(&mut Chance::new(number + 1))));
    let cases = named.chain(made_up).filter_map(|(name, bytes)| hear(oracle, name, &bytes)).collect();
    book.write("gps/lines", cases);

    let cases = WAYS.iter().map(|(name, places)| {
        let [from_latitude, from_longitude, to_latitude, to_longitude] = places;
        // Momentum takes where the signal was captured first.
        let way: Way = oracle
            .ask(&format!("gps way {to_latitude} {to_longitude} {from_latitude} {from_longitude}"))
            .expect("it has no troubles");
        let mut case = Case::new(*name);
        case.add("from", format!("{from_latitude:.6} {from_longitude:.6}"));
        case.add("to", format!("{to_latitude:.6} {to_longitude:.6}"));
        let line = way.text.lines().nth(1).expect("the second line has the distance");
        let (distance, direction) = line.split_once(" Dir: ").expect("both are in it");
        case.add("distance", distance.trim_start_matches("Distance: "));
        case.add("direction", direction);
        case
    });
    book.write("gps/ways", cases.collect());

    let cases = REPORTS.iter().map(|(name, body)| {
        let line = with_checksum(body);
        let said: BTreeMap<String, Value> =
            oracle.ask(&format!("gps line {}", quote(line.as_bytes()))).expect("it has no troubles");
        let mut case = Case::new(*name);
        case.add("line", line);
        for (key, value) in said {
            case.add(&key, value.as_str().map_or_else(|| value.to_string(), str::to_owned));
        }
        case
    });
    book.write("gps/reports", cases.collect());
}

/// Lines that the app does not ask about. The first ones are those of receivers, as the comments of `minmea.c` have them.
const REPORTS: [(&str, &str); 37] = [
    ("a course", "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K"),
    ("a course with a mode", "GPVTG,096.5,T,083.5,M,0.0,N,0.0,K,D"),
    ("a course without the magnetic one", "GPVTG,188.36,T,,M,0.820,N,1.519,K,A"),
    ("a course that is not known", "GNVTG,,T,,M,,N,,K,N"),
    ("a course without its end", "GPVTG,054.7,T"),
    ("a course without anything", "GPVTG"),
    ("a course with other letters", "GPVTG,054.7,M,034.4,T,005.5,K,010.2,N"),
    ("a course over the ground, simulated", "GPVTG,1,T,2,M,3,N,4,K,S"),
    ("a course with a letter in a number", "GPVTG,05x.7,T,034.4,M,005.5,N,010.2,K"),
    ("satellites in use", "GPGSA,A,3,04,05,,09,12,,,24,,,,,2.5,1.3,2.1"),
    ("satellites in use, with their system", "GNGSA,A,3,10,12,23,25,32,,,,,,,,2.38,1.21,2.05,1"),
    ("satellites in use, forced", "GLGSA,M,2,65,66,74,,,,,,,,,,3.0,2.0,"),
    ("no satellites in use", "GPGSA,A,1,,,,,,,,,,,,,99.99,99.99,99.99"),
    ("satellites in use, without the end", "GPGSA,A,3,04,05,,09,12,,,24,,,,,2.5"),
    ("four satellites", "GPGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00"),
    ("three satellites and an empty one", "GPGSV,3,3,11,22,42,067,42,24,14,311,43,27,05,244,00,,,,"),
    ("two satellites", "GPGSV,4,2,11,08,51,203,30,09,45,215,28"),
    ("a line without satellites", "GPGSV,4,4,13"),
    ("a satellite that is not heard", "GAGSV,1,1,02,08,06,029,,10,63,150,31"),
    ("a satellite and the number of a signal", "GPGSV,3,3,09,08,06,029,33,1"),
    (
        "four satellites and the number of a signal",
        "GBGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00,B",
    ),
    ("errors", "GPGST,024603.00,3.2,6.6,4.7,47.3,5.8,5.6,22.0"),
    ("errors that are not known", "GNGST,024603.00,,,,,,,"),
    ("errors without their end", "GNGST,024603.00,3.2,6.6"),
    ("no satellite is wrong", "GNGBS,170556.00,3.0,2.9,8.3,,,,"),
    ("a satellite is wrong", "GPGBS,235458.00,1.4,1.3,3.1,03,0.01,-21.4,3.8"),
    ("a day", "GPZDA,201530.00,04,07,2002,00,00"),
    ("a day in a zone", "GPZDA,201530.00,29,02,2024,-03,30"),
    ("a day in a zone that is none", "GPZDA,201530.00,29,02,2024,14,00"),
    ("a day that is not known", "GPZDA,,,,,,"),
    ("the last second of 1999", "GPZDA,235959,31,12,1999,00,00"),
    ("a second that was put in", "GPZDA,235960,31,12,2016,00,00"),
    ("a day that no calendar has", "GPZDA,120000,31,02,2023,00,00"),
    ("the date of a position", "GPRMC,081836,A,3751.65,S,14507.36,E,000.0,360.0,130998,011.3,E"),
    ("the date without a position", "GNRMC,101500.00,V,,,,,,,251226,,,N,V"),
    ("a position without a date", "GNRMC,101500.00,A,3751.65,S,14507.36,E,,,,,"),
    ("a line of a maker", "PUBX,00,081350.00,4717.113210,N,00833.915187,E"),
];

fn hear(oracle: &mut Oracle, name: String, bytes: &[u8]) -> Option<Case> {
    let mut case = Case::new(name);
    case.add("lines", quote(bytes));
    let heard: Heard = oracle.ask(&format!("gps hear {}", quote(bytes))).ok()?;
    for (key, value) in [("latitude", heard.latitude), ("longitude", heard.longitude)] {
        if let Some(value) = value {
            case.add(key, value);
        }
    }
    case.add("satellites", heard.satellites);
    case.add("time", format!("{:02}:{:02}:{:02}", heard.hour, heard.minute, heard.second));
    Some(case)
}

fn named() -> Vec<(&'static str, String)> {
    let line = |body: &str| format!("{}\r\n", with_checksum(body));
    let rmc = "GPRMC,081836,A,3751.65,S,14507.36,E,000.0,360.0,130998,011.3,E";
    let gga = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
    let gll = "GPGLL,3723.2475,N,12158.3416,W,161229.487,A,A";
    vec![
        ("RMC", line(rmc)),
        ("GGA", line(gga)),
        ("GLL", line(gll)),
        ("GLL without its last field", line("GPGLL,3723.2475,N,12158.3416,W,161229.487,A")),
        ("other satellites", line("GNRMC,081836.75,A,2333.0312,S,04637.9985,W,0.1,,251226,,")),
        ("a second as a module sends it", {
            [
                "GNRMC,101500.00,A,2333.03120,S,04637.99850,W,0.004,,251226,,,A,V",
                "GNVTG,,T,,M,0.004,N,0.008,K,A",
                "GNGGA,101500.00,2333.03120,S,04637.99850,W,1,07,1.21,760.1,M,-3.6,M,,",
                "GNGSA,A,3,10,12,23,25,32,,,,,,,,2.38,1.21,2.05,1",
                "GPGSV,3,1,10,08,06,029,,10,63,150,31,12,21,238,28,16,02,101,,0",
                "GNGLL,2333.03120,S,04637.99850,W,101500.00,A,A",
                "GNTXT,01,01,02,ANTSTATUS=OK",
            ]
            .map(line)
            .concat()
        }),
        ("no position yet", {
            ["GNRMC,101500.00,V,,,,,,,251226,,,N,V", "GNGGA,101500.00,,,,,0,00,99.99,,,,,,", "GNGLL,,,,,101500.00,V,N"]
                .map(line)
                .concat()
        }),
        ("nothing is known", line("GPRMC,,V,,,,,,,,,,N") + &line("GPGGA,,,,,,0,,,,,,,,")),
        ("the position is lost, and repeated with a V", {
            line(rmc) + &line("GPRMC,081837,V,3751.65,S,14507.36,E,000.0,360.0,130998,011.3,E")
        }),
        ("the position is lost, and a GGA says 0", {
            line(gga) + &line("GPGGA,123520,4807.038,N,01131.000,E,0,00,99.9,,,,,,")
        }),
        ("without a checksum", format!("${rmc}\r\n")),
        ("with a wrong checksum", format!("${rmc}*00\r\n")),
        ("a checksum in small letters", line(rmc).to_lowercase().replace("gprmc", "GPRMC")),
        ("half a checksum", format!("${rmc}*6\r\n")),
        ("something after the checksum", format!("{} \r\n", with_checksum(rmc))),
        ("without a carriage return", format!("{}\n", with_checksum(rmc))),
        ("a line that has no end yet", with_checksum(rmc)),
        ("the end of a line was lost", with_checksum(gga) + &line(rmc)),
        ("the start of a line was lost", "36,A,3751.65,S\r\n".to_owned() + &line(rmc)),
        ("too few fields", line("GPRMC,081836,A,3751.65,S,14507.36")),
        ("spaces before the numbers", line("GPGGA,123519, 4807.038,N, 1131.000,E,1, 8,0.9,545.4,M,46.9,M,,")),
        ("a side that is none", line("GPRMC,081836,A,3751.65,X,14507.36,E,000.0,360.0,130998,011.3,E")),
        ("no side", line("GPRMC,081836,A,3751.65,,14507.36,,000.0,360.0,130998,011.3,E")),
        ("a letter in a number that nobody needs", line("GPRMC,081836,A,3751.65,S,14507.36,E,0x0.0,360.0,130998,,")),
        ("more degrees than there are", line("GPRMC,081836,A,9751.65,S,18107.36,E,000.0,360.0,130998,011.3,E")),
        ("61 minutes of a degree", line("GPRMC,081836,A,3761.65,S,14507.36,E,000.0,360.0,130998,011.3,E")),
        ("a minus before a latitude", line("GPRMC,081836,A,-3751.65,S,14507.36,E,000.0,360.0,130998,011.3,E")),
        ("the 25th hour", line("GPRMC,251836,A,3751.65,S,14507.36,E,000.0,360.0,130998,011.3,E")),
        ("many digits", line("GPRMC,081836,A,3751.6512345678,S,14507.3612345678,E,0,,,,")),
        ("300 satellites", line("GPGGA,123519,4807.038,N,01131.000,E,1,300,0.9,545.4,M,46.9,M,,")),
        ("a line of 200 letters", line(&format!("GPTXT,{}", "x".repeat(200))) + &line(rmc)),
        ("a speed that is wrong", "\u{1}\u{7f}~\u{2}|\u{3}\n\u{1}x".to_owned()),
        ("the northernmost and the westernmost", line("GPGLL,9000.0000,N,18000.0000,W,161229,A")),
        ("zero degrees", line("GPGLL,0000.0000,N,00000.0000,E,161229,A")),
    ]
}

fn with_checksum(body: &str) -> String {
    format!("${body}*{:02X}", body.bytes().fold(0, |sum, byte| sum ^ byte))
}

/// A few lines of a receiver, and often something goes wrong on the way.
fn made_up(chance: &mut Chance) -> Vec<u8> {
    let mut bytes = Vec::new();
    for _ in 0..1 + chance.below(4) {
        let body = body(chance);
        let line = if chance.is_one_in(4) { format!("${body}") } else { with_checksum(&body) };
        bytes.extend_from_slice(line.as_bytes());
        bytes.extend_from_slice(if chance.is_one_in(8) { b"\n" } else { b"\r\n" });
    }
    for _ in 0..chance.below(3) {
        let place = chance.below(bytes.len());
        match chance.below(5) {
            0 | 1 => bytes[place] ^= 1 << chance.below(8),
            2 => {
                bytes.remove(place);
            }
            3 => bytes.insert(place, bytes[place]),
            _ => {
                let end = (place + 1 + chance.below(20)).min(bytes.len());
                bytes.drain(place..end);
            }
        }
    }
    bytes
}

fn body(chance: &mut Chance) -> String {
    let talker = chance.one_of(&["GP", "GN", "GL", "GA", "BD"]);
    let digits = chance.below(6);
    let mut minutes = |degrees: usize, width: usize| {
        let whole = format!("{:0width$}{:02}", chance.below(degrees), chance.below(60));
        let part: String = (0..digits).map(|_| char::from(b'0' + chance.below(10) as u8)).collect();
        if digits == 0 { whole } else { format!("{whole}.{part}") }
    };
    let latitude = minutes(90, 2);
    let longitude = minutes(180, 3);
    let latitude = format!("{latitude},{}", chance.one_of(&["N", "S"]));
    let longitude = format!("{longitude},{}", chance.one_of(&["E", "W"]));
    let time = format!("{:02}{:02}{:02}", chance.below(24), chance.below(60), chance.below(60));
    let time = time + chance.one_of(&["", ".00", ".487"]);
    match chance.below(4) {
        0 => {
            let rest = chance.one_of(&["0.004,,251226,,", "12.3,360.0,010126,011.3,E", ",,,,,A", "0,0,010100,0,W,D,V"]);
            format!("{talker}RMC,{time},A,{latitude},{longitude},{rest}")
        }
        1 => {
            let satellites = chance.below(33);
            let rest = chance.one_of(&["1.21,760.1,M,-3.6,M,,", ",,,,,,0000", "0.9,-10,M,46.9,M,3.0,0120"]);
            format!("{talker}GGA,{time},{latitude},{longitude},{},{satellites:02},{rest}", 1 + chance.below(6))
        }
        2 => format!("{talker}GLL,{latitude},{longitude},{time},A{}", chance.one_of(&["", ",A", ",D"])),
        _ => format!(
            "{talker}{}",
            chance.one_of(&["VTG,,T,,M,0.004,N,0.008,K,A", "GSA,A,3,10,12,,,,,,,,,,,2.38,1.21,2.05"])
        ),
    }
}
