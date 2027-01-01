// SPDX-License-Identifier: GPL-3.0-only

//! The module `tests`, with which Momentum's scripts check a firmware. Its own suite runs here with it as it is.

use oxiflipper_design::Text as Written;
use oxiflipper_script::{Fault, Kind, Text, Value, Values};

use super::Ports;
use super::devices::{Called, Device, Job, State, Which};
use super::life::{Reply, refuse};
use super::texts::utf8;
use super::things::things;
use crate::work::Refusal;

#[derive(Clone, Copy)]
pub enum Check {
    Fail,
    IsEqual,
    IsClose,
}

things! {
    Check, Which::Tests.first();
    Tests {
        "fail": Check::Fail,
        "assert_eq": Check::IsEqual,
        "assert_float_close": Check::IsClose,
    }
}

#[derive(Default)]
pub struct Checks;

impl State for Checks {}

impl Device for Checks {
    fn module(&mut self, _: &mut dyn Values) -> Result<Value, Fault> {
        Ok(Thing::Tests.id().into())
    }

    fn call(
        &mut self,
        values: &mut dyn Values,
        called: Called,
        _: &mut Option<Job>,
        _: &mut Ports<'_>,
    ) -> Result<Reply, Fault> {
        call(values, find(called.class, called.item).ok_or(Refusal::Later.fault())?).map(Reply::Value)
    }
}

/// What a check that failed says. The engine keeps a little less of it.
type Message = Written<128>;

fn add(message: &mut Message, text: &str) {
    text.chars().for_each(|letter| _ = message.push(letter));
}

/// Adds a value as `print` shows it, with marks around a text.
fn add_value(message: &mut Message, values: &dyn Values, value: Value) -> Result<(), Fault> {
    let mark = if values.kind(value) == Kind::Text { "\"" } else { "" };
    add(message, mark);
    values.show(value, &mut |bytes| add(message, utf8(bytes)))?;
    add(message, mark);
    Ok(())
}

/// As a script asks for it with `typeof`.
const fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Undefined => "undefined",
        Kind::Boolean => "boolean",
        Kind::Number => "number",
        Kind::Text => "string",
        Kind::Function => "function",
        _ => "object",
    }
}

fn call(values: &mut dyn Values, check: Check) -> Result<Value, Fault> {
    let mut message = Message::default();
    let (wanted, found): (Value, Value) = match check {
        Check::Fail => {
            let why: Text = values.argument(0)?;
            add(&mut message, utf8(values.text(why)));
            return Err(refuse(values, Refusal::Check, message.as_str()));
        }
        Check::IsEqual => {
            let given = |at| values.given(at).unwrap_or(Value::UNDEFINED);
            (given(0), given(1))
        }
        Check::IsClose => {
            let (wanted, found, most): (f64, f64, f64) =
                (values.argument(0)?, values.argument(1)?, values.argument(2)?);
            if libm::fabs(wanted - found) <= most {
                return Ok(Value::UNDEFINED);
            }
            (values.argument(0)?, values.argument(1)?)
        }
    };
    let kinds = (values.kind(wanted), values.kind(found));
    let is_same = match kinds {
        _ if matches!(check, Check::IsClose) => false,
        (Kind::Number, Kind::Number) => values.number(wanted) == values.number(found),
        (Kind::Text, Kind::Text) => {
            let text = |value| values.read_as::<Text>(value).map(|text| values.text(text));
            text(wanted) == text(found)
        }
        _ => wanted == found,
    };
    if is_same {
        return Ok(Value::UNDEFINED);
    }
    if kinds.0 != kinds.1 || !matches!(kinds.0, Kind::Number | Kind::Text | Kind::Boolean) {
        let (wanted, found) = (name(kinds.0), name(kinds.1));
        message = Message::from_format(format_args!("type mismatch (expected {wanted}, result {found})"));
    } else {
        add(&mut message, "expected ");
        add_value(&mut message, values, wanted)?;
        add(&mut message, if matches!(check, Check::IsClose) { " found " } else { ", found " });
        add_value(&mut message, values, found)?;
        if matches!(check, Check::IsClose) {
            add(&mut message, " (tolerance=");
            add_value(&mut message, values, values.argument(2)?)?;
            add(&mut message, ")");
        }
    }
    Err(refuse(values, Refusal::Check, message.as_str()))
}
