// SPDX-License-Identifier: GPL-3.0-only

//! The format, against what Momentum answered to one step after the other on a file.

use std::collections::BTreeSet;
use std::fmt::{self, Debug, Display};

use oxiflipper_files::{
    Change, Data, Decimal, Error, Header, Items, Kind, Line, Part, Piece, Update, Value, Writer, parts,
};
use oxiflipper_golden::{Case, quote};

const KINDS: &[Kind<()>] = &[Kind { name: "Flipper test", versions: 1..=666, kind: () }];

/// Upstream goes on in a file from the place where the last step left it. With us, that is up to whoever has the file.
struct File {
    text: Vec<u8>,
    at: usize,
}

/// Several of what [`Data`] has only one.
#[derive(Debug)]
struct Each<T>(Vec<T>);

impl<T: Debug + Display> Items for Each<T> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn write(&self, at: usize, out: &mut dyn fmt::Write) -> fmt::Result {
        write!(out, "{}", self.0[at])
    }
}

impl File {
    /// The first thing that `each` finds from here on. The file goes on after it, or is over.
    fn find<T>(&mut self, mut each: impl FnMut(&Part<'_>) -> Option<T>) -> Option<T> {
        let from = std::mem::replace(&mut self.at, self.text.len());
        let found = parts(&self.text[from..], |part| match each(&part) {
            Some(found) => Err((found, from + part.end() as usize)),
            None => Ok(()),
        });
        let (found, end) = found.err()?;
        self.at = end;
        Some(found)
    }

    fn field<T>(&mut self, key: &str, read: impl Fn(Value<'_>) -> Option<T>) -> Option<T> {
        self.find(|part| part.field.filter(|field| field.key == key).map(|field| read(field.value)))?
    }

    fn read(&mut self, key: &str, kind: &str, count: usize) -> Option<String> {
        self.field(key, |value| match kind {
            "string" => value.text().ok().map(|text| quote(text.as_bytes())),
            "uint32" => first(value.numbers::<u32>(), count, " "),
            "int32" => first(value.numbers::<i32>(), count, " "),
            "bool" => first(value.switches(), count, " "),
            "float" => first(
                value
                    .decimals()
                    .map(|number| number.map(|number| number.map_or(f32::NAN, |Decimal(n)| n as f32 / 1e6))),
                count,
                " ",
            ),
            "hex" => first(value.bytes().map(|byte| byte.map(|byte| format!("{byte:02X}"))), count, "")
                .map(|hex| quote(hex.as_bytes())),
            "hex_uint64" => first(value.hex().map(|number| number.map(|number| format!("{number:016X}"))), count, " "),
            _ => panic!("there is no type {kind}"),
        })
    }

    fn header(&mut self) -> Option<String> {
        let mut header = Header::new(KINDS);
        let version = self.find(|part| header.read(part).transpose())?.ok()?.1;
        Some(format!("\"Flipper test\" {version}"))
    }

    fn has(&self, key: &str) -> bool {
        File { text: self.text.clone(), at: 0 }.field(key, |_| Some(())).is_some()
    }

    /// Looks for the key from the start, and goes on after it.
    fn change(&mut self, key: &str, change: Change<'_>) {
        let mut update = Update::new([(key, change)]);
        let _: Result<(), ()> = parts(&self.text, |part| {
            update.scan(&part);
            Ok(())
        });
        self.at = 0;
        self.field(key, |_| Some(()));
        let rest = self.text.len() - self.at;
        let pieces = update.pieces().flat_map(|piece| match piece {
            Piece::Old(range) => self.text[range.start as usize..range.end as usize].to_vec(),
            Piece::New(line) => written(line),
        });
        self.text = pieces.collect();
        self.at = self.text.len() - rest;
    }
}

/// The values, if there are that many and none before is wrong. Upstream does not mind more.
fn first<T: Display>(list: impl Iterator<Item = Result<T, Error>>, count: usize, between: &str) -> Option<String> {
    let words: Vec<String> =
        list.take(count).map(|word| word.ok().map(|word| word.to_string())).collect::<Option<_>>()?;
    (words.len() == count).then(|| words.join(between))
}

fn written(line: Line<'_>) -> Vec<u8> {
    let mut text = vec![0; 1000];
    let length = Writer::new([line]).fill(&mut text);
    text.truncate(length);
    text
}

/// Gives the values of a step to whoever wants them as what a file has.
fn with_data<T>(kind: &str, values: &str, then: impl FnOnce(Data<'_>) -> T) -> T {
    fn each<T: std::str::FromStr<Err: Debug>>(values: &str) -> Vec<T> {
        values.split(' ').map(|word| word.parse().expect("the recorder wrote a value")).collect()
    }
    let hex = |digits: &str| u64::from_str_radix(digits, 16).expect("the recorder wrote hex");
    match kind {
        "string" => then(Data::Text(values)),
        "uint32" => then(Data::Numbers(&each(values))),
        "int32" => then(Data::SignedNumbers(&each(values))),
        "bool" => then(Data::Items(&Each(each::<bool>(values)))),
        "float" => {
            let numbers = each::<f64>(values).into_iter().map(|number| Decimal((number * 1e6).round() as i64));
            then(Data::Items(&Each(numbers.collect())))
        }
        "hex" => {
            let bytes: Vec<u8> = (0..values.len()).step_by(2).map(|at| hex(&values[at..at + 2]) as u8).collect();
            then(Data::Bytes(&bytes))
        }
        "hex_uint64" => {
            let numbers = values.split(' ').map(|word| format!("{:016X}", hex(word))).collect();
            then(Data::Items(&Each::<String>(numbers)))
        }
        _ => panic!("there is no type {kind}"),
    }
}

/// What we answer to a step. None when it is nothing that we offer: a search that stops at the next key, and a write in
/// the middle of a file, which goes over what follows.
fn answer(file: &mut File, step: &str) -> Option<String> {
    let words: Vec<&str> = step
        .split('"')
        .enumerate()
        .flat_map(|(at, text)| if at.is_multiple_of(2) { text.split_ascii_whitespace().collect() } else { vec![text] })
        .collect();
    let (key, last) = (words.get(1).copied().unwrap_or_default(), words.last().copied().unwrap_or_default());
    let text = |answer: &str| Some(answer.to_owned());

    if let Some(kind) = words[0].strip_prefix("read_").filter(|kind| *kind != "header") {
        let count = if kind == "string" { 1 } else { last.parse().expect("a read has a count") };
        return file.read(key, kind, count).or(text("false"));
    }
    let is_insert = words[0].starts_with("insert_or_");
    let update = words[0].trim_start_matches("insert_or_").strip_prefix("update_");
    if words[0] == "delete_key" || update.is_some() {
        if !is_insert && !file.has(key) {
            file.at = file.text.len();
            return text("false");
        }
        match update {
            Some(kind) => with_data(kind, last, |data| file.change(key, Change::Set(data))),
            None => file.change(key, Change::Remove),
        }
        return text("true");
    }
    Some(match words[0] {
        "read_header" => file.header().unwrap_or("false".to_owned()),
        "rewind" | "seek_to_end" => {
            file.at = if words[0] == "rewind" { 0 } else { file.text.len() };
            "true".to_owned()
        }
        "key_exist" => file.has(key).to_string(),
        "get_value_count" => {
            let mut whole = File { text: file.text.clone(), at: 0 };
            let count = whole.field(key, |value| Some(value.words().count())).filter(|count| *count > 0);
            count.map_or("false".to_owned(), |count| count.to_string())
        }
        write if file.at == file.text.len() && (file.text.is_empty() || file.text.ends_with(b"\n")) => {
            let new = match write.strip_prefix("write_")? {
                "header" => {
                    let version = last.parse().expect("a version is a number");
                    oxiflipper_files::header(key, version).map(written).concat()
                }
                "comment" => written(Line::Comment(key)),
                "empty_line" => written(Line::Empty),
                kind => with_data(kind, last, |data| written(Line::Field(key, data))),
            };
            file.text.extend(new);
            file.at = file.text.len();
            "true".to_owned()
        }
        _ => return None,
    })
}

/// Where we answer something else, on purpose.
const OURS: &[&str] = &[
    // Not offered.
    "strict: the next key has to be the one: strict: nothing",
    "windows line ends: write_string C end: nothing",
    "no line end after the last value: write_uint32 C 5: nothing",
    "writes in the middle go over what is there: write_uint32 X 7: nothing",
    // Upstream has only the seven digits of a float.
    "floats that are hard to print: after: \"A: 0.000000 0.000001 1.000000 123456.789000 999999999.000000 \
     1000000000.000000 -2000000000.000000 0.000000\\nB: 0.500000 1.500000 2.500000 0.000002 0.000003\\n\"",
    // A value is read whole or not at all.
    "floats that are hard to read: read_float A 6: false",
    "numbers that are hard to read: read_uint32 B 1: false",
    "numbers that are hard to read: read_uint32 F 1: false",
    "numbers that are hard to read: read_uint32 G 1: false",
    "booleans that are hard to read: read_bool A 6: false",
    "hex that is hard to read: read_hex B 1: false",
    // Upstream loses a letter without the space after the colon, and takes the next line for a value that is empty.
    "spaces and tabs around values: read_header: \"Flipper test\" 1",
    "spaces and tabs around values: read_string Filetype: \"Flipper test\"",
    "a string that is empty: read_string A: \"\"",
    "a string that is empty: read_string B: \"\"",
    "a string that is empty: read_string C: \"x\"",
    "a string that is empty: read_string D: \"\"",
    // Upstream loses the new key.
    "inserts after a last line that has no end: after: \"A: 1\\nB: 2\\nC: 3\\n\"",
    // It is no kind of file that was asked for.
    "a file with bytes that are not text: read_header: false",
];

#[test]
fn a_file_answers_every_step_as_upstream_does() {
    let golden = oxiflipper_golden::open("format/steps");
    let different: BTreeSet<String> = golden.cases().iter().flat_map(different).collect();
    assert_eq!(different, OURS.iter().map(|ours| (*ours).to_owned()).collect());
}

/// Our answers to a case that are not those of upstream.
fn different(case: &Case) -> Vec<String> {
    let mut file = File { text: case.quoted("file"), at: 0 };
    let mut different = Vec::new();
    let (mut step, mut ours) = ("", String::new());
    for (key, value) in case.fields() {
        match key {
            "step" => match answer(&mut file, value) {
                Some(answer) => (step, ours) = (value, answer),
                None => {
                    different.push(format!("{}: {value}: nothing", case.name()));
                    break;
                }
            },
            "answer" if ours != value => different.push(format!("{}: {step}: {ours}", case.name())),
            "after" if quote(&file.text) != value => {
                different.push(format!("{}: after: {}", case.name(), quote(&file.text)));
            }
            _ => {}
        }
    }
    different
}
