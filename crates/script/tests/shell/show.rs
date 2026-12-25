// SPDX-License-Identifier: GPL-3.0-only

//! How the hosts for tests write down values and errors: the way that `tools/mjs/main.c` does it.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use oxiflipper_script::{Fault, Kind, List, Object, Script, Text, Value, Values};

/// Where a run ends that prints without an end. A list with twenty times itself in it has three million elements, as deep
/// as `show` looks.
pub const MOST_TEXT: usize = 1 << 20;

/// What an object of the host is called, for a host that has some. Then the fields of the others are in the order of their
/// names, because it is about what a script does, and not about the order that an engine gives them.
pub type Names<'n> = Option<&'n dyn Fn(&dyn Values, Value) -> Option<String>>;

/// The arguments of the call that the script waits for.
pub fn arguments(values: &dyn Values) -> Vec<Value> {
    (0..).map_while(|index| values.given(index)).collect()
}

/// One line of `print`, with a space after each value.
pub fn print(values: &dyn Values, out: &mut String) -> Result<(), Fault> {
    let mut result = Ok(());
    for value in arguments(values) {
        if out.len() >= MOST_TEXT {
            break;
        }
        let mut text = Vec::new();
        if let Err(fault) = values.show(value, &mut |piece| text.extend_from_slice(piece)) {
            text = format!("err {}", no_text(values.kind(value) == Kind::Function)).into_bytes();
            result = Err(fault);
        }
        *out += &String::from_utf8_lossy(&text);
        out.push(' ');
    }
    out.push('\n');
    result
}

/// Shows a value whole, with the bytes of a text and what is inside an object. When the text has got too long it shows
/// nothing more, and whoever called it sees that.
pub fn show(values: &mut dyn Values, value: Value, name: Names, out: &mut String) -> Result<(), Fault> {
    show_at(values, value, name, 0, out)
}

fn show_at(values: &mut dyn Values, value: Value, name: Names, depth: usize, out: &mut String) -> Result<(), Fault> {
    if out.len() >= MOST_TEXT {
        return Ok(());
    }
    if let Some(name) = name.and_then(|name| name(values, value)) {
        let _ = write!(out, "<{name}>");
        return Ok(());
    }
    let kind = values.kind(value);
    let word = match kind {
        Kind::Number => {
            let number = values.read_as::<f64>(value).unwrap_or(f64::NAN);
            *out += &shortest(number);
            return Ok(());
        }
        Kind::Text => {
            let text = values.read_as::<Text>(value).map(|text| values.text(text).to_vec()).unwrap_or_default();
            out.push('"');
            for byte in text {
                if (32..127).contains(&byte) && byte != b'"' && byte != b'\\' {
                    out.push(byte as char);
                } else {
                    let _ = write!(out, "\\x{byte:02x}");
                }
            }
            out.push('"');
            return Ok(());
        }
        Kind::Buffer | Kind::View => {
            let bytes = values.read_as(value).map(|bytes| values.bytes(bytes).to_vec()).unwrap_or_default();
            let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            let _ = write!(out, "{}buffer({digits})", if kind == Kind::View { "view:" } else { "" });
            return Ok(());
        }
        Kind::Array => {
            if depth > 4 {
                *out += "[...]";
                return Ok(());
            }
            out.push('[');
            if let Some(list) = values.read_as::<List>(value) {
                for index in 0..values.length(list) {
                    if index > 0 {
                        *out += ", ";
                    }
                    let element = values.element(list, index);
                    show_at(values, element, name, depth + 1, out)?;
                }
            }
            out.push(']');
            return Ok(());
        }
        Kind::Object => {
            if depth > 4 {
                *out += "{...}";
                return Ok(());
            }
            out.push('{');
            let start = out.len();
            let mut fields_at = Vec::new();
            if let Some(object) = values.read_as::<Object>(value) {
                let mut fields = values.fields(object);
                while let Some((key, value)) = values.next_field(&mut fields)? {
                    if !fields_at.is_empty() {
                        *out += ", ";
                    }
                    fields_at.push(out.len());
                    show_at(values, key.into(), name, depth, out)?;
                    *out += ": ";
                    show_at(values, value, name, depth + 1, out)?;
                }
            }
            if name.is_some() {
                let ends = fields_at.iter().skip(1).map(|next| next - 2).chain([out.len()]);
                let mut fields: Vec<&str> = fields_at.iter().zip(ends).map(|(at, end)| &out[*at..end]).collect();
                fields.sort_unstable();
                let sorted = fields.join(", ");
                out.truncate(start);
                *out += &sorted;
            }
            out.push('}');
            return Ok(());
        }
        Kind::Undefined => "undefined",
        Kind::Null => "null",
        Kind::Boolean => {
            if value == Value::TRUE {
                "true"
            } else {
                "false"
            }
        }
        Kind::Function => "function",
        Kind::Foreign => "foreign_ptr",
    };
    *out += word;
    Ok(())
}

/// `%.17g` of C.
pub fn shortest(number: f64) -> String {
    if number.is_nan() {
        return "nan".to_owned();
    }
    if number.is_infinite() {
        return if number > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    let text = format!("{number:.16e}");
    let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let trim = |text: &str| {
        if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text.to_owned() }
    };
    if (-4..17).contains(&power) {
        trim(&format!("{number:.*}", (16 - power) as usize))
    } else {
        format!("{}e{}{:02}", trim(digits), if power < 0 { '-' } else { '+' }, power.abs())
    }
}

pub fn no_text(is_function: bool) -> &'static str {
    if is_function { "unknown type to convert to string" } else { "conversion from object to string is not supported" }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Undefined => "undefined",
        Kind::Null => "null",
        Kind::Boolean => "boolean",
        Kind::Number => "number",
        Kind::Text => "string",
        Kind::Object => "object",
        Kind::Array => "array",
        Kind::Function => "function",
        Kind::Buffer => "array_buf",
        Kind::View => "data_view",
        Kind::Foreign => "foreign_ptr",
    }
}

/// What a script threw that nobody caught.
pub fn thrown(script: &mut Script) -> Option<String> {
    let value = script.thrown()?;
    let values = script.values()?;
    let mut text = Vec::new();
    if values.show(value, &mut |piece| text.extend_from_slice(piece)).is_ok() {
        return Some(format!("thrown: {}", String::from_utf8_lossy(&text)));
    }
    let mut text = "thrown: ".to_owned();
    show(values, value, None, &mut text).ok()?;
    Some(text)
}

/// The words of mJS for an error. An argument has a number here, and not the name that mJS gives it.
pub fn words(fault: &Fault, subject: &str, wrong: Option<Value>) -> String {
    match fault {
        Fault::Syntax => format!("parse error: [{subject}]"),
        Fault::Unsupported(_) => format!("[{subject}] is not implemented"),
        Fault::TooLarge => "too large".to_owned(),
        Fault::TooManyFiles => "too many files".to_owned(),
        Fault::Changed => "the file changed".to_owned(),
        Fault::Twice => format!("[{subject}] is declared twice"),
        Fault::Memory => "out of memory".to_owned(),
        Fault::NotDefined => format!("[{subject}] is not defined"),
        Fault::TooEarly => format!("[{subject}] has no value yet"),
        Fault::Constant => format!("[{subject}] is constant"),
        Fault::OfTheFirmware => format!("[{subject}] reaches into the firmware, which a script cannot do here"),
        Fault::NotCallable => "calling non-callable".to_owned(),
        Fault::NotConstructor => "calling non-constructor with new".to_owned(),
        Fault::Thrown => "thrown".to_owned(),
        Fault::NoMember => "type error".to_owned(),
        Fault::NotWritable => "unsupported object type".to_owned(),
        Fault::MixedKinds => "implicit type conversion is prohibited".to_owned(),
        Fault::NoKeys => "can't iterate over non-object value".to_owned(),
        Fault::LooseEqual => "Use ===, not ==".to_owned(),
        Fault::LooseNotEqual => "Use !==, not !=".to_owned(),
        Fault::MisplacedBreak => "misplaced 'break'".to_owned(),
        Fault::MisplacedContinue => "misplaced 'continue'".to_owned(),
        Fault::MisplacedReturn => "cannot return".to_owned(),
        Fault::WrongThis { wanted, given } => {
            format!("this should be a {}, {} given", kind_word(*wanted), kind_word(*given))
        }
        Fault::MissingArgument(_) => "missing argument".to_owned(),
        Fault::WrongArgument { wanted, given, .. } => {
            format!("argument should be a {}, {} given", kind_word(*wanted), kind_word(*given))
        }
        Fault::BadArgument(_) => "bad argument".to_owned(),
        Fault::MissingField => format!("missing {subject}"),
        Fault::WrongField { wanted, given } => {
            format!("{subject} should be a {}, {} given", kind_word(*wanted), kind_word(*given))
        }
        Fault::BadField => format!("bad {subject}"),
        Fault::NoText => no_text(wrong.is_some()).to_owned(),
        Fault::Died => subject.to_owned(),
        Fault::Busy => "not at rest".to_owned(),
        Fault::Module(number) => format!("error {number} of a module"),
    }
}
