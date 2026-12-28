// SPDX-License-Identifier: GPL-3.0-only

//! What an operation gives, for a person to read. It follows the shape of the JSON, so that it needs no code for each one.

use serde_json::{Map, Value};

/// How `oxi.Problem.Code` says that all went well.
const NO_PROBLEM: &str = "NONE";

/// Each field on its own line, and a list as a table.
pub fn value(said: &Value) -> String {
    let Some(fields) = said.as_object().filter(|fields| !fields.is_empty()) else { return "Done.".into() };
    let mut lines = Vec::new();
    for (name, value) in fields {
        match value {
            Value::Array(rows) if rows.is_empty() => lines.push(format!("{}: none", words(name))),
            Value::Array(rows) => lines.push(table(rows)),
            Value::Object(_) => lines.push(format!("{}:\n{}", words(name), indented(&self::value(value)))),
            Value::String(text) if text.is_empty() => {}
            Value::Bool(false) if name == "has_more" => {}
            _ => lines.push(format!("{}: {}", words(name), one(value))),
        }
    }
    lines.join("\n")
}

pub fn job(job: &Value) -> String {
    let (number, operation) = (&job["job"], job["operation"].as_str().unwrap_or_default());
    let state = job["state"].as_str().unwrap_or_default().to_lowercase();
    let by =
        Some(one(&job["by"]["program"])).filter(|by| !by.is_empty()).map_or(String::new(), |by| format!(" by {by}"));
    let mut said = format!("Job {number}, {operation}{by}: {state}");
    let (done, total) = (number_of(&job["done"]), number_of(&job["total"]));
    if (done, total) != (0, 0) {
        said += &format!(", {}", progress(done, total));
    }
    if let Some(why) = why(&job["problem"]) {
        said += &format!(". {why}");
    }
    if let Some(found) = job["found"].as_object().and_then(|found| found.values().next()) {
        said += &format!("\n{}", value(found));
    }
    said
}

/// The words for a problem, when there is one.
pub fn why(problem: &Value) -> Option<String> {
    let code = problem["code"].as_str().filter(|code| *code != NO_PROBLEM)?;
    let said = oxiflipper_client::said(
        code,
        number_of(&problem["again_after_ms"]),
        problem["about"].as_str().unwrap_or_default(),
        problem["subject"].as_str().unwrap_or_default(),
    );
    Some(said.map_or_else(|| code.into(), Into::into))
}

/// The words for an event that says that Back stopped this program.
pub fn stopped(event: &Value) -> String {
    oxiflipper_client::said("STOPPED_BY_PERSON", number_of(&event["again_after_ms"]), "", "").unwrap_or_default().into()
}

fn number_of(value: &Value) -> u32 {
    value.as_u64().and_then(|number| u32::try_from(number).ok()).unwrap_or(0)
}

pub fn progress(done: u32, total: u32) -> String {
    if total == 0 { done.to_string() } else { format!("{done} of {total}") }
}

pub fn event(event: &Value) -> String {
    let Some(fields) = event.as_object() else { return String::new() };
    let lost = if event["is_after_loss"] == true { " (some before it are gone)" } else { "" };
    let what = fields.iter().find(|(_, value)| value.is_object());
    let what = match what {
        Some((name, value)) if name == "job" => job(value),
        Some((name, value)) if name == "stopped" => stopped(value),
        Some((name, value)) => {
            let said = value.as_object().into_iter().flatten();
            let said: Vec<_> = said.map(|(field, value)| format!("{} {}", words(field), one(value))).collect();
            format!("{name}: {}", said.join(", "))
        }
        None => "something that oxi does not know".into(),
    };
    format!("{}  {what}{lost}", event["number"])
}

fn table(rows: &[Value]) -> String {
    let columns: Vec<&String> = rows[0].as_object().map(|row| row.keys().collect()).unwrap_or_default();
    let cell = |name: &str, value: &Value| {
        if name == "problem" && value == NO_PROBLEM { String::new() } else { one(value) }
    };
    let cells = |row: &Value| columns.iter().map(|name| cell(name, &row[name.as_str()])).collect::<Vec<_>>();
    let mut lines = vec![columns.iter().map(|name| words(name)).collect::<Vec<_>>()];
    lines.extend(rows.iter().map(cells));
    let width = |index: usize| lines.iter().map(|line| line[index].chars().count()).max().unwrap_or(0);
    let widths: Vec<_> = (0..columns.len()).map(width).collect();
    let line = |line: &Vec<String>| {
        let cells = line.iter().zip(&widths).map(|(cell, width)| format!("{cell:<width$}"));
        cells.collect::<Vec<_>>().join("  ").trim_end().to_owned()
    };
    lines.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// On one line, whatever it is.
fn one(value: &Value) -> String {
    match value {
        // A name of a file or a tag can have letters that move the cursor or color what comes after.
        Value::String(text) => {
            text.chars().map(|letter| if letter.is_control() { '\u{fffd}' } else { letter }).collect()
        }
        Value::Bool(true) => "yes".into(),
        Value::Bool(false) => "no".into(),
        Value::Object(fields) => inside(fields),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn inside(fields: &Map<String, Value>) -> String {
    fields.values().map(one).filter(|value| !value.is_empty()).collect::<Vec<_>>().join(" ")
}

/// "battery_percent" is "battery percent", and "is_locked" is "locked".
fn words(name: &str) -> String {
    name.strip_prefix("is_").unwrap_or(name).replace('_', " ")
}

fn indented(text: &str) -> String {
    text.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n")
}
