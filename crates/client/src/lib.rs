// SPDX-License-Identifier: GPL-3.0-only

//! The protocol of a Flipper as a program on a computer sees it: the types of its messages, and the operations that an
//! agent asks for by name, with JSON.

#![forbid(unsafe_code)]

use std::{fmt, sync::LazyLock};

use prost::Message as _;
use prost_reflect::{
    DescriptorPool, DynamicMessage, MessageDescriptor, SerializeOptions, Value as Field, prost::DecodeError,
};
use serde_json::Value;

mod generated;
mod words;

pub use generated::*;
pub use words::stopped_by_person;

static DEFINITIONS: LazyLock<DescriptorPool> = LazyLock::new(|| {
    DescriptorPool::decode(include_bytes!("generated/definitions.bin").as_slice())
        .expect("`cargo protocol` writes definitions that can be read")
});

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

/// The request for an operation, such as "tag.read", with arguments that follow its `inputSchema`.
pub fn request(operation: &str, arguments: Value) -> Result<oxi::Request, Refused> {
    let field = definition("oxi.Request")
        .fields()
        .find(|field| field.name().replacen('_', ".", 1) == operation)
        .ok_or(Refused::Unknown)?;
    let kind = field.kind();
    let kind = kind.as_message().ok_or(Refused::Unknown)?;
    let arguments = DynamicMessage::deserialize(kind.clone(), arguments);
    let arguments = arguments.map_err(|error| Refused::Arguments(error.to_string()))?;
    let mut request = DynamicMessage::new(definition("oxi.Request"));
    request.set_field(&field, Field::Message(arguments));
    request.transcode_to().map_err(|error: DecodeError| Refused::Arguments(error.to_string()))
}

/// What an answer says, whichever it is: the result as the `outputSchema` of its operation has it, a job, or a problem.
/// Null for an answer that a newer device gave and that this does not know.
pub fn result(reply: &oxi::Reply) -> Value {
    let known = DynamicMessage::decode(definition("oxi.Reply"), reply.encode_to_vec().as_slice());
    let options = SerializeOptions::new().use_proto_field_name(true).skip_default_fields(false);
    let said = known.ok().and_then(|reply| {
        let (_, said) = reply.fields().next()?;
        said.as_message()?.serialize_with_options(serde_json::value::Serializer, &options).ok()
    });
    said.unwrap_or(Value::Null)
}

fn definition(name: &str) -> MessageDescriptor {
    DEFINITIONS.get_message_by_name(name).expect("the types were made from the same definitions")
}
