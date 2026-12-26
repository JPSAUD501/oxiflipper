// SPDX-License-Identifier: GPL-3.0-only

//! What an agent reads about an operation: what it does, what it takes and what it gives, as JSON Schema 2020-12. The
//! JSON is the one that protobuf defines, with the names of the fields as the definitions have them.

use std::error::Error;

use prost_reflect::{FieldDescriptor, Kind, MessageDescriptor};
use serde_json::{Map, Value, json};

use crate::definitions::{Definitions, Operation, comment};

/// The name and the content of the file of each operation.
pub fn all(definitions: &Definitions) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let file = |operation: Operation| {
        let request = &operation.request;
        let mut schema = Map::new();
        schema.insert("name".into(), json!(operation.name));
        schema.insert("description".into(), json!(comment(&request.parent_file(), request.path())));
        schema.insert("effect".into(), json!(operation.effect));
        if operation.is_job {
            schema.insert("longestMs".into(), json!(operation.longest_ms));
        }
        if operation.is_planned {
            schema.insert("isPlanned".into(), json!(true));
        }
        if operation.needs_yes {
            schema.insert("needsYes".into(), json!(true));
        }
        if let Some(tool) = &operation.tool {
            schema.insert("tool".into(), json!(tool.to_lowercase()));
        }
        schema.insert("inputSchema".into(), object(definitions, request, Side::Input));
        schema.insert("outputSchema".into(), object(definitions, &operation.result, Side::Output));
        Ok((format!("{}.json", operation.name), serde_json::to_string_pretty(&schema)? + "\n"))
    };
    definitions.operations()?.into_iter().chain(definitions.of_the_computer()?).map(file).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// A field that is left out has the value that is empty.
    Input,
    /// Every field is there, except a message that is absent and what was not chosen.
    Output,
}

fn object(definitions: &Definitions, message: &MessageDescriptor, side: Side) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in message.fields() {
        let mut schema = property(definitions, &field, side);
        let said = comment(&message.parent_file(), field.path());
        if !said.is_empty() {
            let own = schema.get("description").and_then(Value::as_str).map(|own| format!(" {own}"));
            schema["description"] = json!(said + &own.unwrap_or_default());
        }
        let is_there = match side {
            Side::Input => definitions.size(&field).is_required,
            Side::Output => field.is_list() || !matches!(field.kind(), Kind::Message(_)),
        };
        if is_there {
            required.push(json!(field.name()));
        }
        properties.insert(field.name().to_owned(), schema);
    }
    let mut schema = json!({ "type": "object", "properties": properties });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    // A newer device may give more than this knows, and a program that asks for something misspelled has to hear it.
    if side == Side::Input {
        schema["additionalProperties"] = json!(false);
    }
    schema
}

fn property(definitions: &Definitions, field: &FieldDescriptor, side: Side) -> Value {
    let size = definitions.size(field);
    let one = match field.kind() {
        Kind::Bool => json!({ "type": "boolean" }),
        Kind::String if size.is_in_file && side == Side::Input => json!({ "type": "string" }),
        Kind::String => json!({ "type": "string", "maxLength": size.bytes }),
        Kind::Bytes => {
            json!({ "type": "string", "contentEncoding": "base64", "maxLength": size.bytes.div_ceil(3) * 4 })
        }
        Kind::Enum(kind) => {
            let names: Vec<_> = kind.values().map(|value| value.name().to_owned()).collect();
            let said = kind.values().map(|value| (value.name().to_owned(), comment(&kind.parent_file(), value.path())));
            let said: Vec<_> =
                said.filter(|(_, text)| !text.is_empty()).map(|(name, text)| format!("{name}: {text}")).collect();
            let mut schema = json!({ "type": "string", "enum": names });
            if !said.is_empty() {
                schema["description"] = json!(said.join(" "));
            }
            schema
        }
        Kind::Message(message) => object(definitions, &message, side),
        Kind::Int32 => json!({ "type": "integer", "minimum": i32::MIN, "maximum": i32::MAX }),
        _ => json!({ "type": "integer", "minimum": 0, "maximum": u32::MAX }),
    };
    match field.is_list() {
        true if size.goes_on => json!({ "type": "array", "items": one }),
        true => json!({ "type": "array", "maxItems": size.items, "items": one }),
        false => one,
    }
}
