// SPDX-License-Identifier: GPL-3.0-only

//! The definitions, and the rules that they have to follow before anything is made from them.

use std::{error::Error, path::Path};

use prost_reflect::{
    DescriptorPool, DynamicMessage, ExtensionDescriptor, FieldDescriptor, FileDescriptor, Kind, MessageDescriptor,
    prost::Message as _, prost_types::FileDescriptorSet,
};

pub struct Definitions {
    pub pool: DescriptorPool,
    set: FileDescriptorSet,
    operation: ExtensionDescriptor,
    size: ExtensionDescriptor,
}

/// Something that an agent asks for by name.
pub struct Operation {
    /// Such as "tag.read".
    pub name: String,
    pub field: FieldDescriptor,
    pub request: MessageDescriptor,
    /// What it gives. For a job, what the job finds.
    pub result: MessageDescriptor,
    /// The name of a choice of `oxi.Effect`.
    pub effect: String,
    pub is_job: bool,
    pub longest_ms: u32,
    /// The field that says what it acts on.
    pub target: Option<FieldDescriptor>,
}

#[derive(Clone, Copy, Default)]
pub struct Size {
    pub bytes: usize,
    pub items: usize,
    pub is_target: bool,
    pub is_kept: bool,
}

impl Definitions {
    pub fn read(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let mut compiler = protox::Compiler::new([folder.join("flipper"), folder.to_owned()])?;
        compiler.include_imports(true).include_source_info(true);
        compiler.open_file(folder.join("flipper/flipper.proto"))?;
        let bytes = compiler.encode_file_descriptor_set();
        let pool = DescriptorPool::decode(bytes.as_slice())?;
        let extension = |name: &str| pool.get_extension_by_name(name).ok_or(format!("{name} is not defined"));
        let (operation, size) = (extension("oxi.operation")?, extension("oxi.size")?);
        let definitions = Self { set: FileDescriptorSet::decode(bytes.as_slice())?, operation, size, pool };
        definitions.check_fields()?;
        Ok(definitions)
    }

    pub fn message(&self, name: &str) -> Result<MessageDescriptor, String> {
        self.pool.get_message_by_name(name).ok_or(format!("{name} is not defined"))
    }

    /// The files that say what travels, without those that only tell this program something.
    pub fn files(&self) -> Vec<FileDescriptor> {
        self.pool.files().filter(|file| !is_ours_alone(file.name())).collect()
    }

    /// The same, as a program on a computer reads them.
    pub fn for_programs(&self) -> FileDescriptorSet {
        let mut set = self.for_types();
        for file in &mut set.file {
            file.source_code_info = None;
        }
        set
    }

    /// The same with our comments, which become those of the types. The old ones are not written for rustdoc.
    pub fn for_types(&self) -> FileDescriptorSet {
        let mut set = self.set.clone();
        set.file.retain(|file| !is_ours_alone(file.name()));
        for file in &mut set.file {
            file.dependency.retain(|name| !is_ours_alone(name));
            if file.package() != "oxi" {
                file.source_code_info = None;
            }
        }
        set
    }

    pub fn operations(&self) -> Result<Vec<Operation>, Box<dyn Error>> {
        let (requests, replies) = (self.message("oxi.Request")?, self.message("oxi.Reply")?);
        let found = self.message("oxi.Job.Found")?;
        let mut operations = Vec::new();
        for field in requests.fields() {
            let name = field.name().replacen('_', ".", 1);
            let request = message_of(&field)?;
            let options = request.options();
            let option = options.get_extension(&self.operation);
            let option = option.as_message().ok_or("oxi.operation is not a message")?;
            let effect = self.effect(option)?;
            if effect == "UNSET" {
                return Err(format!("{name} does not say what effect it has").into());
            }
            let is_job = option.get_field_by_name("is_job").and_then(|value| value.as_bool()).unwrap_or(false);
            let longest_ms = option.get_field_by_name("longest_ms").and_then(|value| value.as_u32()).unwrap_or(0);
            if is_job == (longest_ms == 0) {
                return Err(format!("{name}: a job, and nothing else, says how long it may take").into());
            }
            let answers = if is_job { &found } else { &replies };
            let result = answers
                .get_field(field.number())
                .filter(|result| result.name() == field.name())
                .ok_or(format!("{name} has no answer with its name and number in {}", answers.full_name()))?;
            let result = message_of(&result)?;
            let target = request.fields().find(|field| self.size(field).is_target);
            operations.push(Operation { name, field, request, result, effect, is_job, longest_ms, target });
        }
        Ok(operations)
    }

    fn effect(&self, option: &DynamicMessage) -> Result<String, String> {
        let number = option.get_field_by_name("effect").and_then(|value| value.as_enum_number()).unwrap_or(0);
        let effects = self.pool.get_enum_by_name("oxi.Effect").ok_or("oxi.Effect is not defined")?;
        Ok(effects.get_value(number).ok_or("oxi.Effect has no such choice")?.name().to_owned())
    }

    pub fn size(&self, field: &FieldDescriptor) -> Size {
        let options = field.options();
        let option = options.get_extension(&self.size);
        let Some(option) = option.as_message() else { return Size::default() };
        let number = |name: &str| option.get_field_by_name(name).and_then(|value| value.as_u32()).unwrap_or(0) as usize;
        let is = |name: &str| option.get_field_by_name(name).and_then(|value| value.as_bool()).unwrap_or(false);
        Size { bytes: number("bytes"), items: number("items"), is_target: is("is_target"), is_kept: is("is_kept") }
    }

    /// The most bytes that a message of ours takes.
    pub fn largest(&self, message: &MessageDescriptor) -> usize {
        let largest = |field: FieldDescriptor| {
            let size = self.size(&field);
            let one = match field.kind() {
                Kind::Bool => 1,
                Kind::Enum(kind) => {
                    kind.values().map(|value| varint_length(value.number() as usize)).max().unwrap_or(1)
                }
                Kind::Uint32 => 5,
                Kind::String | Kind::Bytes => varint_length(size.bytes) + size.bytes,
                Kind::Message(inner) => {
                    let inner = self.largest(&inner);
                    varint_length(inner) + inner
                }
                // `check_fields` leaves no other.
                _ => 0,
            };
            (varint_length((field.number() << 3) as usize) + one) * if field.is_list() { size.items } else { 1 }
        };
        let own: usize = message.fields().filter(|field| field.containing_oneof().is_none()).map(largest).sum();
        let chosen: usize = message.oneofs().map(|oneof| oneof.fields().map(largest).max().unwrap_or(0)).sum();
        own + chosen
    }

    fn check_fields(&self) -> Result<(), String> {
        for message in self.files().iter().flat_map(messages) {
            let is_ours = message.package_name() == "oxi";
            for field in message.fields() {
                let (name, kind, size) = (field.full_name(), field.kind(), self.size(&field));
                let is_run = matches!(kind, Kind::String | Kind::Bytes);
                if is_ours && (is_run != (size.bytes != 0) || field.is_list() != (size.items != 0)) {
                    return Err(format!(
                        "{name}: a text, bytes and a list say how large they can be, and nothing else"
                    ));
                }
                let is_message = matches!(kind, Kind::Message(_));
                if field.is_list() && !is_message || field.containing_oneof().is_some() && !is_message {
                    return Err(format!("{name}: what is in a list or a choice is a message"));
                }
                let is_old = matches!(kind, Kind::Int32 | Kind::Uint64);
                let is_simple = matches!(kind, Kind::Bool | Kind::Uint32 | Kind::Enum(_));
                if !(is_simple || is_run || is_message || is_old && !is_ours) {
                    return Err(format!("{name}: nothing here writes a {kind:?} yet"));
                }
            }
            if message.oneofs().len() > 1 {
                return Err(format!("{} has more than one choice", message.full_name()));
            }
        }
        Ok(())
    }
}

fn is_ours_alone(file: &str) -> bool {
    file.starts_with("google/") || file == "oxi_options.proto"
}

pub fn message_of(field: &FieldDescriptor) -> Result<MessageDescriptor, String> {
    match field.kind() {
        Kind::Message(message) => Ok(message),
        _ => Err(format!("{} is not a message", field.full_name())),
    }
}

/// All the messages of a file, those inside of others too.
pub fn messages(file: &FileDescriptor) -> Vec<MessageDescriptor> {
    let mut found: Vec<_> = file.messages().collect();
    let mut next = 0;
    while let Some(message) = found.get(next) {
        let inner: Vec<_> = message.child_messages().collect();
        found.extend(inner);
        next += 1;
    }
    found
}

/// What our definition says above something. Each paragraph is one line.
pub fn comment(file: &FileDescriptor, path: &[i32]) -> String {
    if file.package_name() != "oxi" {
        return String::new();
    }
    let info = file.file_descriptor_proto().source_code_info.as_ref();
    let location = info.and_then(|info| info.location.iter().find(|location| location.path == path));
    let text = location.map(|location| location.leading_comments()).unwrap_or_default();
    let paragraphs = text.trim().split("\n\n").map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "));
    paragraphs.collect::<Vec<_>>().join("\n\n")
}

pub fn varint_length(number: usize) -> usize {
    (usize::BITS - (number | 1).leading_zeros()).div_ceil(7) as usize
}
