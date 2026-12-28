// SPDX-License-Identifier: GPL-3.0-only

//! The definitions, and the rules that they have to follow before anything is made from them.

use std::{collections::BTreeMap, error::Error, path::Path};

use prost_reflect::{
    DescriptorPool, DynamicMessage, EnumDescriptor, ExtensionDescriptor, FieldDescriptor, FileDescriptor, Kind,
    MessageDescriptor, OneofDescriptor, prost::Message as _, prost_types::FileDescriptorSet,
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
    /// No firmware does it yet.
    pub is_planned: bool,
    /// Only the person says yes to it, on the device.
    pub needs_yes: bool,
    /// The name of a choice of `oxi.Tool`, when a model gets it.
    pub tool: Option<String>,
    /// The field that says what it acts on.
    pub target: Option<FieldDescriptor>,
}

#[derive(Clone, Copy, Default)]
pub struct Size {
    pub bytes: usize,
    pub items: usize,
    pub is_target: bool,
    pub is_kept: bool,
    pub is_required: bool,
    /// What is longer goes into a file on the card.
    pub is_in_file: bool,
    pub goes_on: bool,
}

impl Definitions {
    pub fn read(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let mut compiler = protox::Compiler::new([folder.join("flipper"), folder.to_owned()])?;
        compiler.include_imports(true).include_source_info(true);
        compiler.open_file(folder.join("flipper/flipper.proto"))?;
        compiler.open_file(folder.join("computer.proto"))?;
        let bytes = compiler.encode_file_descriptor_set();
        let pool = DescriptorPool::decode(bytes.as_slice())?;
        let extension = |name: &str| pool.get_extension_by_name(name).ok_or(format!("{name} is not defined"));
        let (operation, size) = (extension("oxi.operation")?, extension("oxi.size")?);
        let definitions = Self { set: FileDescriptorSet::decode(bytes.as_slice())?, operation, size, pool };
        definitions.check_fields()?;
        definitions.check_tools()?;
        Ok(definitions)
    }

    pub fn message(&self, name: &str) -> Result<MessageDescriptor, String> {
        self.pool.get_message_by_name(name).ok_or(format!("{name} is not defined"))
    }

    /// The files with the messages, without those that only tell this program something.
    fn files(&self) -> impl Iterator<Item = FileDescriptor> {
        self.pool.files().filter(|file| !is_ours_alone(file.name()))
    }

    /// What a device hears and says, as the files of each package.
    pub fn packages(&self) -> BTreeMap<String, Vec<FileDescriptor>> {
        let mut packages: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for file in self.files().filter(|file| file.package_name() != COMPUTER) {
            packages.entry(file.package_name().to_owned()).or_default().push(file);
        }
        packages
    }

    /// All of it with our comments, which become those of the types. The old ones are not written for rustdoc.
    pub fn for_types(&self) -> FileDescriptorSet {
        let mut set = self.set.clone();
        set.file.retain(|file| !is_ours_alone(file.name()));
        for file in &mut set.file {
            file.dependency.retain(|name| !is_ours_alone(name));
            if !is_ours(file.package()) {
                file.source_code_info = None;
            }
        }
        set
    }

    /// Those that a device hears.
    pub fn operations(&self) -> Result<Vec<Operation>, Box<dyn Error>> {
        self.operations_of("oxi")
    }

    /// Those that a program on a computer does by itself.
    pub fn of_the_computer(&self) -> Result<Vec<Operation>, Box<dyn Error>> {
        self.operations_of(COMPUTER)
    }

    fn operations_of(&self, package: &str) -> Result<Vec<Operation>, Box<dyn Error>> {
        let requests = self.message(&format!("{package}.Request"))?;
        let replies = self.message(&format!("{package}.Reply"))?;
        let found = self.message("oxi.Job.Found")?;
        let mut operations = Vec::new();
        for field in requests.fields() {
            let name = field.name().replacen('_', ".", 1);
            let request = message_of(&field)?;
            let options = request.options();
            let option = options.get_extension(&self.operation);
            let option = option.as_message().ok_or("oxi.operation is not a message")?;
            let effect = self.choice(option, "effect", "oxi.Effect")?;
            let tool = self.choice(option, "tool", "oxi.Tool")?;
            let tool = (tool != "NONE").then_some(tool);
            if effect == "UNSET" {
                return Err(format!("{name} does not say what effect it has").into());
            }
            let is = |name: &str| option.get_field_by_name(name).and_then(|value| value.as_bool()).unwrap_or(false);
            let (is_job, is_planned, needs_yes) = (is("is_job"), is("is_planned"), is("needs_yes"));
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
            operations.push(Operation {
                name,
                field,
                request,
                result,
                effect,
                is_job,
                longest_ms,
                is_planned,
                needs_yes,
                tool,
                target,
            });
        }
        Ok(operations)
    }

    pub fn choices(&self, name: &str) -> Result<EnumDescriptor, String> {
        self.pool.get_enum_by_name(name).ok_or(format!("{name} is not defined"))
    }

    fn choice(&self, option: &DynamicMessage, field: &str, of: &str) -> Result<String, String> {
        let number = option.get_field_by_name(field).and_then(|value| value.as_enum_number()).unwrap_or(0);
        Ok(self.choices(of)?.get_value(number).ok_or(format!("{of} has no such choice"))?.name().to_owned())
    }

    /// A person allows a tool as a whole, so all that is in it does the same to the world. Its operations share their
    /// arguments too, so one name is one kind of value.
    fn check_tools(&self) -> Result<(), Box<dyn Error>> {
        let mut effects = BTreeMap::new();
        let mut arguments = BTreeMap::new();
        for operation in self.operations()?.into_iter().chain(self.of_the_computer()?) {
            let Some(tool) = operation.tool else { continue };
            let effect = effects.entry(tool.clone()).or_insert(operation.effect.clone());
            if *effect != operation.effect {
                let (name, own) = (operation.name, operation.effect);
                return Err(format!("{name} is {own}, and the others of the tool {tool} are {effect}").into());
            }
            for field in operation.request.fields() {
                let known = arguments.entry((tool.clone(), field.name().to_owned())).or_insert(field.kind());
                if *known != field.kind() {
                    let full = field.full_name();
                    return Err(format!("{full} is of another kind than its namesake in the tool {tool}").into());
                }
            }
        }
        Ok(())
    }

    pub fn size(&self, field: &FieldDescriptor) -> Size {
        let options = field.options();
        let option = options.get_extension(&self.size);
        let Some(option) = option.as_message() else { return Size::default() };
        let number = |name: &str| option.get_field_by_name(name).and_then(|value| value.as_u32()).unwrap_or(0) as usize;
        let is = |name: &str| option.get_field_by_name(name).and_then(|value| value.as_bool()).unwrap_or(false);
        Size {
            bytes: number("bytes"),
            items: number("items"),
            is_target: is("is_target"),
            is_kept: is("is_kept"),
            is_required: is("is_required") || is("is_target"),
            is_in_file: self.in_file(field).is_some(),
            goes_on: is("goes_on"),
        }
    }

    /// The field that says in which file a text is that is too long for its own.
    fn in_file(&self, field: &FieldDescriptor) -> Option<String> {
        let options = field.options();
        let name = options.get_extension(&self.size).as_message()?.get_field_by_name("in_file")?.as_str()?.to_owned();
        (!name.is_empty()).then_some(name)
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
                // One that is less than 0 always takes all of them.
                Kind::Int32 => 10,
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
        let own: usize = message.fields().filter(|field| choice_of(field).is_none()).map(largest).sum();
        let chosen: usize = choice_in(message).map_or(0, |choice| choice.fields().map(largest).max().unwrap_or(0));
        own + chosen
    }

    fn check_fields(&self) -> Result<(), String> {
        for message in self.files().flat_map(|file| messages(&file)) {
            let is_ours = is_ours(message.package_name());
            for field in message.fields() {
                let (name, kind, size) = (field.full_name(), field.kind(), self.size(&field));
                let is_run = matches!(kind, Kind::String | Kind::Bytes);
                if is_ours && (is_run != (size.bytes != 0) || field.is_list() != (size.items != 0)) {
                    return Err(format!(
                        "{name}: a text, bytes and a list say how large they can be, and nothing else"
                    ));
                }
                if let Some(file) = self.in_file(&field)
                    && !message.get_field_by_name(&file).is_some_and(|file| file.kind() == Kind::String)
                {
                    return Err(format!("{name}: there is no text {file} to say where the file is"));
                }
                let is_message = matches!(kind, Kind::Message(_));
                if field.is_list() && !is_message || choice_of(&field).is_some() && !is_message {
                    return Err(format!("{name}: what is in a list or a choice is a message"));
                }
                if is_optional(&field) && kind != Kind::Uint32 {
                    return Err(format!("{name}: only a number says whether it is there"));
                }
                let is_old = matches!(kind, Kind::Uint64);
                let is_simple = matches!(kind, Kind::Bool | Kind::Uint32 | Kind::Int32 | Kind::Enum(_));
                if !(is_simple || is_run || is_message || is_old && !is_ours) {
                    return Err(format!("{name}: nothing here writes a {kind:?} yet"));
                }
            }
            if choices_in(&message).count() > 1 {
                return Err(format!("{} has more than one choice", message.full_name()));
            }
        }
        Ok(())
    }
}

/// What the program on a computer offers, and no device hears.
const COMPUTER: &str = "computer";

fn is_ours(package: &str) -> bool {
    matches!(package, "oxi" | COMPUTER)
}

fn is_ours_alone(file: &str) -> bool {
    file.starts_with("google/") || file == "oxi_options.proto"
}

/// A number that also says whether it is there, so that a zero is a number like the others.
pub fn is_optional(field: &FieldDescriptor) -> bool {
    field.containing_oneof().is_some_and(|choice| choice.is_synthetic())
}

/// The choice that a field is one of. What is optional counts as a choice of its own for protobuf, and not here.
pub fn choice_of(field: &FieldDescriptor) -> Option<OneofDescriptor> {
    field.containing_oneof().filter(|choice| !choice.is_synthetic())
}

/// The choice that a message has. `check_fields` leaves one at most.
pub fn choice_in(message: &MessageDescriptor) -> Option<OneofDescriptor> {
    choices_in(message).next()
}

fn choices_in(message: &MessageDescriptor) -> impl Iterator<Item = OneofDescriptor> {
    message.oneofs().filter(|choice| !choice.is_synthetic())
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
    if !is_ours(file.package_name()) {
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
