// SPDX-License-Identifier: GPL-3.0-only

//! The operations by their names, with JSON: what a script, a command line and a model use. What each one takes and gives
//! is in [`OPERATIONS`](crate::OPERATIONS).

use std::{fmt, sync::LazyLock};

use prost::Message;
use prost_reflect::{
    DescriptorPool, DynamicMessage, FieldDescriptor, MessageDescriptor, SerializeOptions, Value as Field,
    prost::DecodeError,
};
use serde_json::Value;

use crate::{computer, long::Long, oxi};

static DEFINITIONS: LazyLock<DescriptorPool> = LazyLock::new(|| {
    DescriptorPool::decode(include_bytes!(concat!(env!("OUT_DIR"), "/definitions.bin")).as_slice())
        .expect("the build wrote definitions that can be read")
});

static OPERATIONS: LazyLock<Vec<Operation>> = LazyLock::new(|| {
    let read = |(name, text): &(&'static str, &str)| {
        let mut said: Value = serde_json::from_str(text).expect("`cargo protocol` writes JSON");
        let text = |field: &Value| field.as_str().unwrap_or_default().to_owned();
        Operation {
            name,
            description: text(&said["description"]),
            effect: text(&said["effect"]),
            is_job: said["longestMs"].is_u64(),
            is_planned: said["isPlanned"] == true,
            tool: said["tool"].as_str().map(Into::into),
            input: said["inputSchema"].take(),
            output: said["outputSchema"].take(),
        }
    };
    crate::OPERATIONS.iter().map(read).collect()
});

/// What there is to know about an operation, out of [`OPERATIONS`](crate::OPERATIONS).
#[derive(Debug)]
pub struct Operation {
    /// Such as "tag.read".
    pub name: &'static str,
    pub description: String,
    /// The strongest thing that it can do, such as "SENDS".
    pub effect: String,
    /// It goes on after its answer.
    pub is_job: bool,
    /// No firmware does it yet.
    pub is_planned: bool,
    /// The tool where a model finds it.
    pub tool: Option<String>,
    /// The JSON Schema of what it takes.
    pub input: Value,
    /// That of what it gives. For a job, what the job finds.
    pub output: Value,
}

/// Every operation, in the order of the definitions.
pub fn operations() -> &'static [Operation] {
    &OPERATIONS
}

/// It can be asked again without a second thought.
pub(crate) fn only_reads(operation: &str) -> bool {
    let effect = OPERATIONS.iter().find(|known| known.name == operation).map(|known| known.effect.as_str());
    // To pair is open to all, and asks the person each time.
    operation != "pair" && matches!(effect, Some("OPEN" | "READS"))
}

/// The texts of an operation that go in a file when they are too long.
pub(crate) fn texts(operation: &str) -> Vec<Long> {
    let field = definition(oxi::Request::NAME).fields().find(|field| name_of(field) == operation);
    let kind = field.map(|field| field.kind());
    let size = DEFINITIONS.get_extension_by_name("oxi.size").expect("each text says how large it is");
    let fields = kind.as_ref().and_then(|kind| kind.as_message()).into_iter().flat_map(|message| message.fields());
    let long = |field: FieldDescriptor| {
        let options = field.options();
        let said = options.get_extension(&size);
        let said = said.as_message()?;
        let file = said.get_field_by_name("in_file")?.as_str()?.to_owned();
        let bytes = said.get_field_by_name("bytes")?.as_u32()? as usize;
        (!file.is_empty()).then(|| Long { text: field.name().to_owned(), bytes, file })
    };
    fields.filter_map(long).collect()
}

/// Why there is no request to send.
#[derive(Debug)]
pub enum Refused {
    /// There is no operation with this name.
    Unknown,
    /// What it was given does not follow its schema. The text says where.
    Arguments(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown => formatter.write_str("there is no such operation"),
            Self::Arguments(why) => formatter.write_str(why),
        }
    }
}

impl std::error::Error for Refused {}

/// A choice between operations: those that a device hears, or those that the program does by itself.
pub trait Operations: Message + Default {
    const NAME: &str;
}

impl Operations for oxi::Request {
    const NAME: &str = "oxi.Request";
}

impl Operations for computer::Request {
    const NAME: &str = "computer.Request";
}

/// The request for an operation, such as "tag.read", with arguments that follow its `inputSchema`.
pub fn request<R: Operations>(operation: &str, arguments: Value) -> Result<R, Refused> {
    let choices = definition(R::NAME);
    let field = choices.fields().find(|field| name_of(field) == operation).ok_or(Refused::Unknown)?;
    let kind = field.kind();
    let kind = kind.as_message().ok_or(Refused::Unknown)?;
    let arguments = DynamicMessage::deserialize(kind.clone(), arguments);
    let arguments = arguments.map_err(|error| Refused::Arguments(error.to_string()))?;
    let mut request = DynamicMessage::new(choices);
    request.set_field(&field, Field::Message(arguments));
    request.transcode_to().map_err(|error: DecodeError| Refused::Arguments(error.to_string()))
}

fn name_of(field: &FieldDescriptor) -> String {
    field.name().replacen('_', ".", 1)
}

/// What an answer says, whichever it is: the result as the `outputSchema` of its operation has it, a job, or a problem.
/// Null for an answer that a newer device gave and that this does not know.
pub fn result(reply: &oxi::Reply) -> Value {
    chosen("oxi.Reply", reply)
}

/// The same, for what the program does by itself.
pub fn computed(reply: &computer::Reply) -> Value {
    chosen("computer.Reply", reply)
}

/// As the `outputSchema` of "job.get" has it.
pub fn job(job: &oxi::Job) -> Value {
    read("oxi.Job", job).map_or(Value::Null, |message| written(&message))
}

/// With `number`, `ago_ms`, `is_after_loss`, and what changed.
pub fn event(event: &oxi::Event) -> Value {
    read("oxi.Event", event).map_or(Value::Null, |message| written(&message))
}

fn chosen(name: &str, reply: &impl Message) -> Value {
    let reply = read(name, reply);
    let said = reply.as_ref().and_then(|reply| reply.fields().next());
    said.and_then(|(_, said)| said.as_message().map(written)).unwrap_or(Value::Null)
}

fn read(name: &str, message: &impl Message) -> Option<DynamicMessage> {
    DynamicMessage::decode(definition(name), message.encode_to_vec().as_slice()).ok()
}

fn written(message: &DynamicMessage) -> Value {
    let options = SerializeOptions::new().use_proto_field_name(true).skip_default_fields(false);
    message.serialize_with_options(serde_json::value::Serializer, &options).unwrap_or(Value::Null)
}

fn definition(name: &str) -> MessageDescriptor {
    DEFINITIONS.get_message_by_name(name).expect("the types were made from the same definitions")
}
