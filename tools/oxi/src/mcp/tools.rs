// SPDX-License-Identifier: GPL-3.0-only

//! The tools, made from the definitions. An operation says in its definition which tool it is in, and those of one tool do
//! the same to the world.

use std::sync::Arc;

use oxiflipper_client::{Operation, TOOLS, operations};
use rmcp::model::{Tool, ToolAnnotations};
use serde_json::{Map, Value, json};

type Object = Map<String, Value>;

/// The argument that says which operation of a tool.
const OPERATION: &str = "operation";
/// The picture goes to the model as an image, and not as letters.
const PICTURE: &str = "picture";

/// A tool, and what it can do.
pub struct Offered {
    pub tool: Tool,
    operations: Vec<&'static Operation>,
}

/// In the order of the definitions, and the same for whoever asks.
pub fn offered(is_planned: bool) -> Vec<Offered> {
    let made = TOOLS.iter().filter_map(|(name, description)| {
        let is_in = |known: &&Operation| known.tool.as_deref() == Some(name) && (is_planned || !known.is_planned);
        let operations: Vec<_> = operations().iter().filter(is_in).collect();
        let effect = &operations.first()?.effect;
        let tool = Tool::new_with_raw(*name, Some((*description).into()), Arc::new(input(&operations)))
            .with_raw_output_schema(Arc::new(output(&operations)))
            .with_annotations(annotations(effect));
        Some(Offered { tool, operations })
    });
    made.collect()
}

impl Offered {
    /// Takes the operation out of the arguments. Without a good one it gives those that there are.
    pub fn choose(&self, arguments: &mut Object) -> Result<&'static Operation, String> {
        if let [alone] = self.operations[..] {
            return Ok(alone);
        }
        let asked = arguments.remove(OPERATION);
        let asked = asked.as_ref().and_then(Value::as_str);
        let choices = choices(&self.operations);
        // The whole name is always right, whichever of the two the tool offers.
        let is_it = |(known, choice): &(&&Operation, &&str)| [known.name, **choice].map(Some).contains(&asked);
        let chosen = self.operations.iter().zip(&choices).find(is_it);
        chosen.map(|(known, _)| *known).ok_or_else(|| choices.join(", "))
    }
}

/// What the argument calls each of them: "read" for "files.read", and the whole name where two areas have the same word.
fn choices(operations: &[&Operation]) -> Vec<&'static str> {
    let short = |operation: &Operation| operation.name.split('.').next_back().unwrap_or(operation.name);
    let is_alone = |choice| operations.iter().filter(|other| short(other) == choice).count() == 1;
    let choice = |operation: &&Operation| Some(short(operation)).filter(|short| is_alone(*short));
    operations.iter().map(|operation| choice(operation).unwrap_or(operation.name)).collect()
}

fn annotations(effect: &str) -> ToolAnnotations {
    // To listen turns on a receiver, and a person who lets an agent read did not say yes to that.
    let only_reads = matches!(effect, "OPEN" | "READS");
    ToolAnnotations::new()
        .read_only(only_reads)
        .destructive(!only_reads && !matches!(effect, "LISTENS" | "CHANGES"))
        // It meets what is not on the device: a tag, a radio, a computer.
        .open_world(matches!(effect, "LISTENS" | "SENDS" | "WRITES_TAG"))
}

fn input(operations: &[&Operation]) -> Object {
    if let [alone] = operations {
        return object(&alone.input);
    }
    let choices = choices(operations);
    let with_choice = || operations.iter().zip(&choices);
    let said: Vec<_> = with_choice().map(|(known, choice)| format!("{choice}: {}", known.description)).collect();
    let mut properties = Object::new();
    properties.insert(OPERATION.into(), json!({ "type": "string", "enum": choices, "description": said.join(" ") }));
    for (operation, choice) in with_choice() {
        let required = operation.input["required"].as_array();
        for (name, schema) in object(&operation.input["properties"]) {
            let need = if required.is_some_and(|required| required.contains(&json!(name))) { " (needed)" } else { "" };
            let own = schema["description"].as_str().map_or(String::new(), |own| format!(": {own}"));
            let said = format!("For {choice}{need}{own}");
            let known = properties.entry(name).or_insert_with(|| {
                let mut schema = schema.clone();
                schema["description"] = json!("");
                schema
            });
            let before = known["description"].as_str().unwrap_or_default();
            known["description"] = json!([before, &said].join("\n").trim());
        }
    }
    object(&json!({
        "type": "object",
        "properties": properties,
        "required": [OPERATION],
        "additionalProperties": false,
    }))
}

fn output(operations: &[&Operation]) -> Object {
    let of = |operation: &&Operation| {
        let is_about_job = operation.is_job || operation.name.starts_with("job.");
        let mut schema = if is_about_job { job().output.clone() } else { operation.output.clone() };
        if operation.name == "screen.image" {
            without_picture(&mut schema["properties"]);
            if let Some(required) = schema["required"].as_array_mut() {
                required.retain(|name| name != PICTURE);
            }
        }
        schema
    };
    match operations {
        [alone] => object(&of(alone)),
        // Older programs want the kind of the whole to be said.
        _ => object(&json!({ "type": "object", "anyOf": operations.iter().map(of).collect::<Vec<_>>() })),
    }
}

/// The one that gives a job, as every one that starts one does.
fn job() -> &'static Operation {
    operations().iter().find(|known| known.name == "job.get").expect("the definitions have it")
}

pub fn without_picture(said: &mut Value) {
    if let Some(fields) = said.as_object_mut() {
        fields.shift_remove(PICTURE);
    }
}

fn object(value: &Value) -> Object {
    value.as_object().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_of_a_tool_can_be_chosen() {
        for tool in offered(true) {
            for (operation, choice) in tool.operations.iter().zip(choices(&tool.operations)) {
                let mut arguments = object(&json!({ OPERATION: choice }));
                assert_eq!(tool.choose(&mut arguments).map(|chosen| chosen.name), Ok(operation.name));
            }
        }
    }
}
