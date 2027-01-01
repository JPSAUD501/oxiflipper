// SPDX-License-Identifier: GPL-3.0-only

//! The types of the device. They borrow what they carry from the frame it came in, or from who answers, so they have no
//! heap and no room of their own to size. What is the same for all of them is in `crates/protocol/src/wire.rs`.

use std::{
    collections::HashSet,
    error::Error,
    fmt::{self, Write as _},
};

use prost_reflect::{EnumDescriptor, FieldDescriptor, Kind, MessageDescriptor, OneofDescriptor};

use crate::definitions::{Definitions, choice_in, choice_of, comment, is_optional, message_of, messages};

pub fn types(definitions: &Definitions) -> Result<String, Box<dyn Error>> {
    let mut device = Device { definitions, heard: HashSet::new(), said: HashSet::new() };
    collect(&definitions.message("PB.Main")?, Side::Heard, &mut device.heard);
    collect(&definitions.message("PB.Main")?, Side::Said, &mut device.said);

    let mut out = String::from(
        "// SPDX-License-Identifier: GPL-3.0-only\n\n\
         //! What travels, as the device sees it.\n//!\n\
         //! Made by `cargo protocol` from `crates/protocol/proto`. Change those files, and not this one.\n\n\
         // A match says each field, also where there is one.\n#![allow(clippy::single_match)]\n\n\
         use oxiflipper_stays::Stays;\n\n\
         use crate::{Knows, said::{Choice, Flat, Form, Reader, Said, Shape, count, forms}, wire::{Broken, Kept, Nothing, Value, Write, Writer, Written, fields}};\n\n",
    );
    for (package, files) in definitions.packages() {
        writeln!(out, "pub mod {} {{\nuse super::*;\n", module(&package))?;
        for file in files {
            for message in messages(&file) {
                device.message(&mut out, &message)?;
                for kind in message.child_enums() {
                    enumeration(&mut out, &kind)?;
                }
            }
            for kind in file.enums() {
                enumeration(&mut out, &kind)?;
            }
        }
        if package == "oxi" {
            device.operations(&mut out)?;
            for (name, message) in [("LARGEST_MESSAGE", "oxi.Message"), ("LARGEST_FOUND", "oxi.Job.Found")] {
                let largest = definitions.largest(&definitions.message(message)?);
                writeln!(
                    out,
                    "/// The most bytes that a [`{}`] takes.",
                    message.rsplit("oxi.").next().unwrap_or("").replace('.', "")
                )?;
                writeln!(out, "pub const {name}: usize = {largest};\n")?;
            }
        }
        if package == "PB" {
            let main = definitions.message("PB.Main")?;
            for name in ["storage_write_request", "oxi"] {
                let field = main.get_field_by_name(name).ok_or_else(|| format!("PB.Main has no {name}"))?;
                writeln!(
                    out,
                    "/// The number of `{name}`, which says what a message is when the rest of it cannot be read.\n\
                     pub const {}: u32 = {};\n",
                    name.to_uppercase(),
                    field.number()
                )?;
            }
        }
        out.push_str("}\n\n");
    }
    Ok(out)
}

/// The device has no code to write what only it hears, nor to read what only it says. A program that sends one of those
/// is told that we do not know it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Heard,
    Said,
}

/// The messages that are not the same on both sides, because of what they can carry.
fn is_split(message: &MessageDescriptor) -> bool {
    matches!(message.full_name(), "PB.Main" | "oxi.Message")
}

fn is_on(side: Side, field: &FieldDescriptor) -> bool {
    let name = field.name();
    let only_said = name.ends_with("_response") || matches!(name, "empty" | "desktop_status" | "reply" | "event");
    let on_both =
        matches!(name, "gui_screen_frame" | "gui_send_input_event_request" | "app_data_exchange_request" | "oxi");
    let has_side = is_split(field.parent_message()) && choice_of(field).is_some();
    !has_side || on_both || only_said == (side == Side::Said)
}

fn collect(message: &MessageDescriptor, side: Side, found: &mut HashSet<String>) {
    if found.insert(message.full_name().to_owned()) {
        for field in message.fields().filter(|field| is_on(side, field)) {
            if let Ok(inner) = message_of(&field) {
                collect(&inner, side, found);
            }
        }
    }
}

/// What a program asks for.
const REQUEST: &str = "oxi.Request";

/// One with an answer for each operation, which goes with what writes the answers of whoever gives it.
fn is_by_someone(message: &MessageDescriptor) -> bool {
    matches!(message.full_name(), "oxi.Reply" | "oxi.Job.Found")
}

/// That `K` knows this operation. What it does not know is gone when the code is made. It is one `if` after another and not
/// a match, which would have a table with a place for each operation that `K` does not know.
fn known(operation: &str) -> String {
    format!("const {{ K::KNOWN.has(Operation::{operation}) }}")
}

/// What is made for a message.
#[derive(Clone, Copy)]
struct Kinds {
    is_heard: bool,
    is_said: bool,
    /// Of a message that has a type for each side.
    side: Option<Side>,
}

/// What reads the row of an operation.
const OF_A_ROW: &str = "
fn row(self) -> u32 {
    Self::ROWS.get(self as usize).copied().unwrap_or(0)
}

/// The number of its request, which its answer has too.
pub const fn number(self) -> u32 {
    Self::NUMBERS[self as usize] as u32
}

/// By that number.
pub fn of(number: u32) -> Option<Self> {
    let at = Self::NUMBERS.iter().position(|one| u32::from(*one) == number)?;
    Self::ALL.get(at).copied()
}

/// Which field of the request says what it acts on. 0 when none does.
pub fn target(self) -> u32 {
    self.row() >> 4 & 7
}

/// Such as \"tag.read\".
pub fn name(self) -> &'static str {
    let at = Self::ROWS.iter().take(self as usize).map(|row| length(*row)).sum::<usize>();
    Self::NAMES.get(at..at + length(self.row())).unwrap_or_default()
}

pub fn effect(self) -> Effect {
    Effect::ALL.get(self.row() as usize & 7).copied().unwrap_or(Effect::Critical)
}

/// How long the job that it starts may take. None when it starts none.
pub fn longest_ms(self) -> Option<u32> {
    Some(self.row() >> 12).filter(|seconds| *seconds != 0).map(|seconds| seconds * 1_000)
}

/// Whether only the person says yes to it, with a key of the device, however much the program may do.
pub fn needs_yes(self) -> bool {
    self.row() & 8 != 0
}
}

const fn row(effect: Effect, seconds: u32, target: u32, needs_yes: bool, name: u32) -> u32 {
    assert!(target < 8 && name < 32 && seconds < 1 << 20);
    effect as u32 | (needs_yes as u32) << 3 | target << 4 | name << 7 | seconds << 12
}

const fn length(row: u32) -> usize {
    (row >> 7 & 31) as usize
}

";

impl Kinds {
    fn named(self, name: &str) -> String {
        match self.side {
            Some(Side::Heard) => format!("Heard{name}"),
            Some(Side::Said) => format!("Said{name}"),
            None => name.to_owned(),
        }
    }
}

struct Device<'d> {
    definitions: &'d Definitions,
    heard: HashSet<String>,
    said: HashSet<String>,
}

impl Device<'_> {
    fn message(&self, out: &mut String, message: &MessageDescriptor) -> Result<(), Box<dyn Error>> {
        if is_empty(message) {
            return Ok(());
        }
        let is_heard = self.heard.contains(message.full_name());
        let is_said = self.said.contains(message.full_name());
        if is_split(message) {
            self.kind(out, message, Kinds { is_heard, is_said: false, side: Some(Side::Heard) })?;
            self.kind(out, message, Kinds { is_heard: false, is_said, side: Some(Side::Said) })
        } else if is_heard || is_said {
            self.kind(out, message, Kinds { is_heard, is_said, side: None })
        } else {
            Ok(())
        }
    }

    fn kind(&self, out: &mut String, message: &MessageDescriptor, kinds: Kinds) -> Result<(), Box<dyn Error>> {
        let name = kinds.named(&type_name(message));
        let doc = documentation(&comment(&message.parent_file(), message.path()));
        let own: Vec<_> = message.fields().filter(|field| choice_of(field).is_none()).collect();
        match choice_in(message) {
            Some(choice) if own.is_empty() => self.choice(out, &choice, &name, &doc, kinds)?,
            _ => self.structure(out, message, &name, &doc, own, kinds)?,
        }
        self.numbers(out, message, &name, kinds)
    }

    /// The number of each field by its name, for what reads and writes a message without its type.
    fn numbers(
        &self,
        out: &mut String,
        message: &MessageDescriptor,
        name: &str,
        kinds: Kinds,
    ) -> Result<(), Box<dyn Error>> {
        let operations = self.definitions.operations()?;
        // Those have the number of their operation.
        let is_of_one = |field: &FieldDescriptor| {
            (message.full_name() == REQUEST || is_by_someone(message))
                && operations.iter().any(|operation| operation.field.name() == field.name())
        };
        let mut fields: Vec<_> = message
            .fields()
            .filter(|field| kinds.side.is_none_or(|side| is_on(side, field)) && !is_of_one(field))
            .collect();
        if fields.is_empty() {
            return Ok(());
        }
        fields.sort_by_key(FieldDescriptor::number);
        writeln!(out, "impl {name}{} {{", anonymous(&lifetime(message)))?;
        for field in &fields {
            writeln!(out, "pub const {}: u32 = {};", field.name().to_uppercase(), field.number())?;
        }
        out.push_str("}\n\n");
        Ok(())
    }

    /// What the fields of a message are, and how its type gets them from what the table found.
    fn flat(&self, out: &mut String, name: &str, life: &str, own: &[FieldDescriptor]) -> Result<(), Box<dyn Error>> {
        let mut fields: Vec<_> = own.iter().collect();
        fields.sort_by_key(|field| field.number());
        writeln!(out, "impl<'a> Flat<'a> for {name}{life} {{\nconst FIELDS: &'static [Shape] = &[")?;
        let mut next = 1;
        for field in &fields {
            out.push_str(&"Shape::Unknown,\n".repeat((field.number() - next) as usize));
            writeln!(out, "{},", self.shape(field)?)?;
            next = field.number() + 1;
        }
        out.push_str("];\n\nfn of(said: Said<'a, '_>) -> Self {\nSelf {\n");
        for field in own {
            let getter = match field.kind() {
                Kind::Bool => "is",
                Kind::Int32 => "signed",
                Kind::String => "text",
                Kind::Bytes => "bytes",
                Kind::Enum(_) => "choice",
                Kind::Message(_) => "message",
                _ if is_optional(field) => "optional",
                _ => "number",
            };
            writeln!(out, "{}: said.{getter}({}),", identifier(field.name()), field.number())?;
        }
        out.push_str("}\n}\n}\n\n");
        Ok(())
    }

    fn shape(&self, field: &FieldDescriptor) -> Result<String, String> {
        let most = most(self.definitions, field);
        Ok(match field.kind() {
            _ if field.is_list() => return Err(format!("{}: a device has no room to read a list", field.full_name())),
            Kind::Bool => "Shape::Bool".into(),
            Kind::Int32 => "Shape::Int32".into(),
            Kind::Uint32 => "Shape::Uint32".into(),
            Kind::String => format!("Shape::Text({most})"),
            Kind::Bytes => format!("Shape::Bytes({most})"),
            Kind::Enum(kind) => {
                let largest = kind.values().map(|value| value.number()).max().unwrap_or(0);
                if (0..=largest).any(|number| kind.get_value(number).is_none()) {
                    return Err(format!("{}: a number before {largest} has no name", field.full_name()));
                }
                format!("Shape::Choice({largest})")
            }
            Kind::Message(message) if choice_in(&message).is_none() => {
                format!("Shape::Message({}{}::FIELDS)", prefix(field, message.package_name()), type_name(&message))
            }
            kind => return Err(format!("{}: a device does not read a {kind:?}", field.full_name())),
        })
    }

    fn structure(
        &self,
        out: &mut String,
        message: &MessageDescriptor,
        name: &str,
        doc: &str,
        own: Vec<FieldDescriptor>,
        kinds: Kinds,
    ) -> Result<(), Box<dyn Error>> {
        let choice = choice_in(message);
        let life = lifetime(message);
        let choice_type = |oneof: &OneofDescriptor| format!("{name}{}", pascal(oneof.name()));
        if let Some(choice) = &choice {
            self.choice(out, choice, &choice_type(choice), "", kinds)?;
        }

        writeln!(
            out,
            "{doc}#[derive(Clone, Copy, Debug, Default, PartialEq, Eq{})]\npub struct {name}{life} {{",
            stays(&life)
        )?;
        for field in &own {
            out.push_str(&documentation(&comment(&message.parent_file(), field.path())));
            writeln!(out, "pub {}: {},", identifier(field.name()), field_type(self.definitions, field))?;
        }
        if let Some(choice) = &choice {
            let life = if choice.fields().any(|field| has_lifetime(&field)) { "<'a>" } else { "" };
            writeln!(out, "pub {}: {}{life},", identifier(choice.name()), choice_type(choice))?;
        }
        out.push_str("}\n\n");

        if kinds.is_said {
            let mut numbered: Vec<(u32, String)> =
                own.iter().map(|field| (field.number(), write_field(self.definitions, field))).collect();
            if let Some(choice) = &choice {
                let first = choice.fields().map(|field| field.number()).min().unwrap_or(0);
                numbered.push((first, format!("self.{}.write(to);", identifier(choice.name()))));
            }
            // In the order of their numbers, which is how nanopb writes them.
            numbered.sort();
            writeln!(out, "impl Write for {name}{} {{\nfn write(&self, to: &mut Writer<'_>) {{", anonymous(&life))?;
            // Each call gives the writer back, so that nobody has to keep it from one to the next.
            for same in numbered.chunk_by(|(_, one), (_, next)| one.starts_with('.') && next.starts_with('.')) {
                let lines: String = same.iter().map(|(_, line)| line.as_str()).collect();
                let (start, end) = if lines.starts_with('.') { ("to", ";") } else { ("", "") };
                writeln!(out, "{start}{lines}{end}")?;
            }
            out.push_str("}\n}\n\n");
        }

        match &choice {
            None if kinds.is_heard => self.flat(out, name, &life, &own)?,
            Some(choice) if kinds.is_heard => {
                writeln!(
                    out,
                    "impl<'a> {name}{life} {{\n/// Reads all of one by its type, for a computer. A device reads it by a table.\n\
                     pub fn read(bytes: &'a [u8]) -> Result<Self, Broken> {{\nlet mut own = Self::default();\n\
                     for field in fields(bytes) {{\nlet (number, value) = field?;\nmatch number {{"
                )?;
                for field in &own {
                    let value = match field.kind() {
                        Kind::Bool => "value.number()? != 0",
                        Kind::Uint32 => "value.uint32()?",
                        Kind::Enum(_) => "Choice::of(value.uint32()?)",
                        kind => return Err(format!("{}: {kind:?} beside a choice", field.full_name()).into()),
                    };
                    writeln!(out, "{} => own.{} = {value},", field.number(), identifier(field.name()))?;
                }
                let (own, kind) = (identifier(choice.name()), choice_type(choice));
                writeln!(
                    out,
                    "_ => if let Some(one) = {kind}::take(number, value)? {{ own.{own} = one; }},\n}}\n}}\nOk(own)\n}}\n}}\n"
                )?;
            }
            _ => {}
        }
        Ok(())
    }

    fn choice(
        &self,
        out: &mut String,
        choice: &OneofDescriptor,
        name: &str,
        doc: &str,
        kinds: Kinds,
    ) -> Result<(), Box<dyn Error>> {
        let message = choice.parent_message();
        let side = kinds.side.unwrap_or(Side::Heard);
        let mut fields: Vec<_> = choice.fields().filter(|field| is_on(side, field)).collect();
        // Requests stay in the order of `Operation`, so that which one it is takes a subtraction and no table.
        let is_request = message.full_name() == REQUEST;
        if !is_request {
            fields.sort_by_key(|field| field.number());
        }
        let life = lifetime_of(&fields);
        writeln!(
            out,
            "{doc}#[derive(Clone, Copy, Debug, Default, PartialEq, Eq{})]\npub enum {name}{life} {{",
            stays(&life)
        )?;
        out.push_str("/// Nothing, or something that this device does not know.\n#[default]\nUnknown,\n");
        if is_request {
            out.push_str(
                "/// One whose fields nobody read yet. See [`Request::read_for`].\nUnread(Operation, &'a [u8], Reader),\n",
            );
        }
        for field in &fields {
            let inner = message_of(field)?;
            out.push_str(&documentation(&comment(&message.parent_file(), field.path())));
            match is_empty(&inner) {
                true => writeln!(out, "{},", pascal(field.name()))?,
                false => writeln!(out, "{}({}),", pascal(field.name()), {
                    let own = if is_split(&inner) { kinds.named(&type_name(&inner)) } else { type_name(&inner) };
                    let path = path(field, &own, &lifetime(&inner));
                    if is_by_someone(&inner) { format!("Written<{path}>") } else { path }
                })?,
            }
        }
        out.push_str("}\n\n");

        if kinds.is_said && is_by_someone(message) {
            self.written_by(out, &fields, name)?;
        } else if kinds.is_said {
            writeln!(out, "impl Write for {name}{} {{\nfn write(&self, to: &mut Writer<'_>) {{", anonymous(&life))?;
            out.push_str("let (number, message): (u32, &dyn Write) = match self {\nSelf::Unknown => return,\n");
            for field in &fields {
                match is_empty(&message_of(field)?) {
                    true => writeln!(out, "Self::{} => ({}, &Nothing),", pascal(field.name()), field.number())?,
                    false => {
                        writeln!(out, "Self::{}(message) => ({}, message),", pascal(field.name()), field.number())?
                    }
                }
            }
            out.push_str("};\nto.message(number, message);\n}\n}\n\n");
        }

        if kinds.is_heard {
            let is_all = choice.parent_message().fields().all(|field| choice_of(&field).is_some());
            writeln!(out, "impl<'a> {name}{life} {{")?;
            if is_all {
                out.push_str(
                    "/// Reads all of one by its type, for a computer. A device reads it by a table.\n\
                     pub fn read(bytes: &'a [u8]) -> Result<Self, Broken> {\nlet mut own = Self::default();\n\
                     for field in fields(bytes) {\nlet (number, value) = field?;\n\
                     if let Some(one) = Self::take(number, value)? { own = one; }\n}\nOk(own)\n}\n\n",
                );
            }
            out.push_str("fn take(number: u32, value: Value<'a>) -> Result<Option<Self>, Broken> {\n");
            if is_request {
                out.push_str(
                    "let Some(operation) = Operation::of(number) else { return Ok(None) };\n\
                     Ok(Some(Self::unread(operation, value.bytes(usize::MAX)?)))\n}\n}\n\n",
                );
                return Ok(());
            }
            out.push_str("Ok(Some(match number {\n");
            for field in &fields {
                let (number, variant, inner) = (field.number(), pascal(field.name()), message_of(field)?);
                match is_empty(&inner) {
                    true => writeln!(out, "{number} => {{ value.nothing()?; Self::{variant} }}")?,
                    false => {
                        let own = if is_split(&inner) { kinds.named(&type_name(&inner)) } else { type_name(&inner) };
                        let path = path(field, &own, "");
                        writeln!(out, "{number} => Self::{variant}({path}::read(value.bytes(usize::MAX)?)?),")?;
                    }
                }
            }
            out.push_str("_ => return Ok(None),\n}))\n}\n}\n\n");
        }
        Ok(())
    }

    /// What writes only the answers of some operations. What belongs to none can come from anyone.
    fn written_by(&self, out: &mut String, fields: &[FieldDescriptor], name: &str) -> Result<(), Box<dyn Error>> {
        let operations: HashSet<_> =
            self.definitions.operations()?.iter().map(|operation| operation.field.name().to_owned()).collect();
        writeln!(
            out,
            "impl<'a> {name}<'a> {{\n/// With what writes it, if `K` knows its operation. Nothing is written of another one.\n\
             pub const fn by<K: Knows>(self) -> Written<Self> {{\nWritten::new(self, Self::write_for::<K>)\n}}\n\n\
             fn write_for<K: Knows>(&self, to: &mut Writer<'_>) {{"
        )?;
        for field in fields {
            let (number, variant) = (field.number(), pascal(field.name()));
            let (carried, message) =
                if is_empty(&message_of(field)?) { ("", "&Nothing") } else { ("(message)", "message") };
            let guard =
                if operations.contains(field.name()) { format!("{} && ", known(&variant)) } else { String::new() };
            writeln!(
                out,
                "if {guard}let Self::{variant}{carried} = self {{ to.message({number}, {message}); return; }}"
            )?;
        }
        out.push_str(
            "debug_assert!(matches!(self, Self::Unknown), \"whoever gave it does not say that it knows its operation\");\n}\n\n\
             /// None for what belongs to no operation.\npub const fn operation(&self) -> Option<Operation> {\nmatch self {\n",
        );
        for field in fields.iter().filter(|field| operations.contains(field.name())) {
            let (variant, is_empty) = (pascal(field.name()), is_empty(&message_of(field)?));
            writeln!(out, "Self::{variant}{} => Some(Operation::{variant}),", if is_empty { "" } else { "(_)" })?;
        }
        out.push_str("_ => None,\n}\n}\n}\n\n");
        Ok(())
    }

    fn operations(&self, out: &mut String) -> Result<(), Box<dyn Error>> {
        let operations = self.definitions.operations()?;
        let effects = self.definitions.choices("oxi.Effect")?;
        out.push_str("/// The strongest thing that an operation can do, from less to more.\n");
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Stays)]\npub enum Effect {\n");
        for value in effects.values().filter(|value| value.number() != 0) {
            out.push_str(&documentation(&comment(&effects.parent_file(), value.path())));
            writeln!(out, "{},", pascal(value.name()))?;
        }
        out.push_str("}\n\nimpl Effect {\nconst ALL: &'static [Self] = &[");
        for value in effects.values().filter(|value| value.number() != 0) {
            write!(out, "Self::{},", pascal(value.name()))?;
        }
        out.push_str("];\n}\n\n/// The name of a [`Request`], without what it carries.\n");
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq, Stays)]\npub enum Operation {\n");
        for operation in &operations {
            writeln!(out, "{},", pascal(operation.field.name()))?;
        }
        out.push_str("}\n\nimpl Operation {\npub const ALL: &'static [Self] = &[\n");
        for operation in &operations {
            writeln!(out, "Self::{},", pascal(operation.field.name()))?;
        }
        out.push_str("];\n\n/// One row for each, in their order. A row is packed in 32 bits by [`row`].\nconst ROWS: &[u32] = &[\n");
        for operation in &operations {
            let longest = if operation.is_job { operation.longest_ms } else { 0 };
            if longest % 1_000 != 0 {
                return Err(format!("{} takes {longest} ms, which is not whole seconds", operation.name).into());
            }
            writeln!(
                out,
                "row(Effect::{}, {}, {}, {}, {}),",
                pascal(&operation.effect),
                longest / 1_000,
                operation.target.as_ref().map_or(0, |target| target.number()),
                operation.needs_yes,
                operation.name.len()
            )?;
        }
        out.push_str("];\nconst NUMBERS: &[u16] = &[\n");
        for operation in &operations {
            writeln!(out, "{},", operation.field.number())?;
        }
        out.push_str("];\nconst FIELDS: &[&[Shape]] = &[\n");
        for operation in &operations {
            match is_empty(&operation.request) {
                true => out.push_str("&[],\n"),
                false => writeln!(out, "{}::FIELDS,", type_name(&operation.request))?,
            }
        }
        out.push_str(
            "];\n/// What the fields of each have to be, in their order.\npub(crate) const FORMS: &[Form] = {\n\
             static FORMS: [Form; count(Operation::FIELDS)] = forms(Operation::FIELDS);\n&FORMS\n};\n",
        );
        let names: String = operations.iter().map(|operation| operation.name.as_str()).collect();
        writeln!(out, "/// All of the names, one after the other.\nconst NAMES: &str = {names:?};\n")?;
        out.push_str(OF_A_ROW);

        out.push_str(
            "impl<'a> Request<'a> {\npub fn operation(&self) -> Option<Operation> {\n\
             if let Self::Unread(operation, ..) = self { Some(*operation) } else { self.operation_read() }\n}\n\n\
             /// The same of one whose fields were read.\n\
             #[inline(never)]\nconst fn operation_read(&self) -> Option<Operation> {\n\
             match self {\nSelf::Unknown | Self::Unread(..) => None,\n",
        );
        for operation in &operations {
            let name = pascal(operation.field.name());
            let carried = if is_empty(&operation.request) { "" } else { "(_)" };
            writeln!(out, "Self::{name}{carried} => Some(Operation::{name}),")?;
        }
        out.push_str(
            "}\n}\n\n/// The same for whoever gets none but those that `K` knows, without a table of all the others.\n\
             pub fn operation_for<K: Knows>(&self) -> Option<Operation> {\n\
             if let Self::Unread(operation, ..) = self { return Some(*operation); }\n",
        );
        for operation in &operations {
            let name = pascal(operation.field.name());
            let carried = if is_empty(&operation.request) { "" } else { "(_)" };
            let known = known(&name);
            writeln!(out, "if {known} && matches!(self, Self::{name}{carried}) {{ return Some(Operation::{name}); }}")?;
        }
        out.push_str(
            "None\n}\n\n/// What it acts on, for the record of what was done. It also says whether all of the message is sound.\n\
             pub fn target(&self) -> Result<&'a str, Broken> {\n\
             let (operation, bytes) = match self {\nSelf::Unread(operation, bytes, _) => (operation, bytes),\n",
        );
        for operation in &operations {
            if let Some(target) = &operation.target {
                let (name, target) = (pascal(operation.field.name()), identifier(target.name()));
                writeln!(out, "Self::{name}(request) => return Ok(request.{target}),")?;
            }
        }
        out.push_str(
            "_ => return Ok(\"\"),\n};\n\
             let mut target = \"\";\n\
             for field in fields(bytes) {\nlet (number, value) = field?;\n\
             if number == operation.target() { target = value.text(usize::MAX)?; }\n}\nOk(target)\n}\n\n\
             /// Reads the fields of one that `K` knows. Another one stays as it is, and so does one that was read.\n\
             pub fn read_for<K: Knows>(self) -> Result<Self, Broken> {\n\
             let Self::Unread(operation, bytes, reader) = self else { return Ok(self) };\n\
             let places = &reader.read(operation, bytes)?;\n\
             let said = Said { message: bytes, places };\n",
        );
        for operation in &operations {
            let name = pascal(operation.field.name());
            let carried = if is_empty(&operation.request) { "" } else { "(Flat::of(said))" };
            let known = known(&name);
            writeln!(
                out,
                "if {known} && matches!(operation, Operation::{name}) {{ return Ok(Self::{name}{carried}); }}"
            )?;
        }
        out.push_str("Ok(self)\n}\n}\n\n");
        Ok(())
    }
}

/// What borrows from the bytes that came goes with them.
fn stays(life: &str) -> &'static str {
    if life.is_empty() { ", Stays" } else { "" }
}

fn enumeration(out: &mut String, kind: &EnumDescriptor) -> fmt::Result {
    let name = enum_name(kind);
    out.push_str(&documentation(&comment(&kind.parent_file(), kind.path())));
    writeln!(out, "#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Stays)]\npub enum {name} {{")?;
    let mut values: Vec<_> = kind.values().collect();
    values.sort_by_key(|value| value.number());
    for value in &values {
        out.push_str(&documentation(&comment(&kind.parent_file(), value.path())));
        let default = if value.number() == 0 { "#[default]\n" } else { "" };
        writeln!(out, "{default}{} = {},", pascal(value.name()), value.number())?;
    }
    writeln!(out, "}}\n\nimpl Choice for {name} {{\nfn of(number: u32) -> Self {{\nmatch number {{")?;
    for value in values.iter().filter(|value| value.number() != 0) {
        writeln!(out, "{} => Self::{},", value.number(), pascal(value.name()))?;
    }
    out.push_str("_ => Self::default(),\n}\n}\n}\n\n");
    Ok(())
}

fn field_type(definitions: &Definitions, field: &FieldDescriptor) -> String {
    if definitions.size(field).is_kept {
        return "Kept<'a>".into();
    }
    match field.kind() {
        Kind::Bool => "bool".into(),
        Kind::Int32 => "i32".into(),
        Kind::Uint64 => "u64".into(),
        Kind::String => "&'a str".into(),
        Kind::Bytes => "&'a [u8]".into(),
        Kind::Enum(kind) => prefix(field, kind.package_name()) + &enum_name(&kind),
        Kind::Message(message) => {
            let name = path(field, &type_name(&message), &lifetime(&message));
            match (field.is_list(), is_only_choice(&message)) {
                (true, _) => format!("&'a [{name}]"),
                (false, true) => name,
                (false, false) => format!("Option<{name}>"),
            }
        }
        _ if is_optional(field) => "Option<u32>".into(),
        _ => "u32".into(),
    }
}

/// The most bytes that a field takes. The old definitions do not say it.
fn most(definitions: &Definitions, field: &FieldDescriptor) -> String {
    match definitions.size(field).bytes {
        0 => "usize::MAX".to_owned(),
        most => most.to_string(),
    }
}

/// Writes a field. One that starts with a dot is called on the writer, and the others are whole statements.
fn write_field(definitions: &Definitions, field: &FieldDescriptor) -> String {
    let (number, name) = (field.number(), identifier(field.name()));
    if definitions.size(field).is_kept {
        return format!("if !self.{name}.0.is_empty() {{ to.message({number}, &self.{name}); }}");
    }
    match field.kind() {
        Kind::Bool => format!(".uint32({number}, u32::from(self.{name}))"),
        Kind::Int32 => format!(".int32({number}, self.{name})"),
        Kind::Uint64 => format!(".number({number}, self.{name})"),
        Kind::String => format!(".text({number}, self.{name}, {})", most(definitions, field)),
        Kind::Bytes => format!(".bytes({number}, self.{name})"),
        Kind::Enum(_) => format!(".uint32({number}, self.{name} as u32)"),
        Kind::Message(_) if field.is_list() => {
            // The old definitions do not say how many.
            let most = match definitions.size(field).items {
                0 => String::new(),
                most => format!(".iter().take({most})"),
            };
            format!("for item in self.{name}{most} {{ to.message({number}, item); }}")
        }
        Kind::Message(message) if is_only_choice(&message) => {
            let unknown = path(field, &type_name(&message), "");
            format!("if !matches!(self.{name}, {unknown}::Unknown) {{ to.message({number}, &self.{name}); }}")
        }
        Kind::Message(_) => format!("if let Some(message) = &self.{name} {{ to.message({number}, message); }}"),
        _ if is_optional(field) => format!(".optional({number}, self.{name})"),
        _ => format!(".uint32({number}, self.{name})"),
    }
}

/// It has no fields, so that it is there is all it says, and it gets no type.
fn is_empty(message: &MessageDescriptor) -> bool {
    message.fields().len() == 0
}

/// It has a choice and nothing else, so its type is the choice.
fn is_only_choice(message: &MessageDescriptor) -> bool {
    choice_in(message).is_some() && message.fields().all(|field| choice_of(&field).is_some())
}

fn has_lifetime(field: &FieldDescriptor) -> bool {
    match field.kind() {
        Kind::String | Kind::Bytes => true,
        Kind::Message(message) => field.is_list() || message.fields().any(|field| has_lifetime(&field)),
        _ => false,
    }
}

fn lifetime(message: &MessageDescriptor) -> String {
    lifetime_of(&message.fields().collect::<Vec<_>>())
}

fn lifetime_of(fields: &[FieldDescriptor]) -> String {
    if fields.iter().any(has_lifetime) { "<'a>".into() } else { String::new() }
}

fn anonymous(life: &str) -> &str {
    if life.is_empty() { "" } else { "<'_>" }
}

/// `PB_Storage` is `storage`.
fn module(package: &str) -> String {
    package.trim_start_matches("PB_").to_lowercase()
}

fn prefix(field: &FieldDescriptor, package: &str) -> String {
    let own = field.parent_message();
    if own.package_name() == package { String::new() } else { format!("{}::", module(package)) }
}

fn path(field: &FieldDescriptor, name: &str, life: &str) -> String {
    let package = message_of(field).map(|message| message.package_name().to_owned()).unwrap_or_default();
    format!("{}{name}{life}", prefix(field, &package))
}

fn type_name(message: &MessageDescriptor) -> String {
    match message.parent_message() {
        Some(parent) => nested_name(&type_name(&parent), message.name()),
        None => message.name().to_owned(),
    }
}

fn enum_name(kind: &EnumDescriptor) -> String {
    match kind.parent_message() {
        Some(parent) => nested_name(&type_name(&parent), kind.name()),
        None => kind.name().to_owned(),
    }
}

/// `Job.State` is `JobState`, and `File.FileType` is `FileType`.
fn nested_name(parent: &str, name: &str) -> String {
    if name.starts_with(parent) { name.to_owned() } else { format!("{parent}{name}") }
}

/// `tag_read`, `APP_CLOSED` and `StageMissing` are `TagRead`, `AppClosed` and `StageMissing`.
fn pascal(name: &str) -> String {
    let word = |word: &str| {
        let is_shouted = !word.chars().any(|letter| letter.is_lowercase());
        let mut letters = word.chars();
        let first = letters.next().map(|letter| letter.to_ascii_uppercase());
        let rest = letters.as_str();
        first
            .into_iter()
            .chain(if is_shouted { rest.to_lowercase() } else { rest.to_owned() }.chars())
            .collect::<String>()
    };
    name.split('_').map(word).collect()
}

fn identifier(name: &str) -> String {
    if name == "type" { "r#type".into() } else { name.to_owned() }
}

fn documentation(text: &str) -> String {
    text.lines().fold(String::new(), |lines, line| lines + format!("/// {line}").trim_end() + "\n")
}
