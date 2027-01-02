// SPDX-License-Identifier: GPL-3.0-only

//! How large the types in a program for the chip are, as the compiler described them for a debugger. So whoever counts
//! memory asks the program itself, also for a future, whose type nobody can write down.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;

use gimli::{AttributeValue, DwAt, DwTag};

use crate::built::dwarf;

/// The types of a program, and what its generic functions were made for.
pub struct Types {
    /// By where the description is.
    all: HashMap<usize, Entry>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Type {
    /// With the modules that it is in: `oxiflipper_ui::seat::Front`. A future is in the function that it is of.
    pub name: String,
    pub size: usize,
    pub align: usize,
}

struct Entry {
    tag: DwTag,
    /// The one that this is in.
    parent: Option<usize>,
    /// Its own name behind those of all that it is in.
    path: String,
    size: Option<usize>,
    align: Option<usize>,
    /// Of a field or a parameter, and of what an array has.
    of: Option<usize>,
    /// Where a field is.
    at: usize,
    /// How many an array has.
    count: Option<usize>,
}

/// How large an address is.
const ADDRESS: usize = 4;

/// What is read. Everything else has only things in it that are in one of these too.
const TAGS: [DwTag; 11] = [
    gimli::DW_TAG_namespace,
    gimli::DW_TAG_structure_type,
    gimli::DW_TAG_union_type,
    gimli::DW_TAG_enumeration_type,
    gimli::DW_TAG_base_type,
    gimli::DW_TAG_pointer_type,
    gimli::DW_TAG_array_type,
    gimli::DW_TAG_subrange_type,
    gimli::DW_TAG_subprogram,
    gimli::DW_TAG_template_type_parameter,
    gimli::DW_TAG_member,
];

impl Types {
    pub fn read(program: &[u8]) -> Result<Self, Box<dyn Error>> {
        let file = object::File::parse(program)?;
        let dwarf = dwarf(&file, None)?;
        let (mut all, mut units) = (HashMap::<usize, Entry>::new(), dwarf.units());
        while let Some(header) = units.next()? {
            let start = header.debug_info_offset().map_or(0, |offset| offset.0);
            let unit = dwarf.unit(header)?;
            let mut cursor = unit.entries();
            // The ones that the next one may be in, each with how deep it is.
            let mut around: Vec<(isize, usize)> = Vec::new();
            while let Some(entry) = cursor.next_dfs()? {
                while around.last().is_some_and(|(depth, _)| *depth >= entry.depth()) {
                    around.pop();
                }
                if !TAGS.contains(&entry.tag()) {
                    continue;
                }
                let number = |name: DwAt| Some(entry.attr_value(name)?.udata_value()? as usize);
                let parent = around.last().map(|(_, parent)| *parent);
                let mut path =
                    parent.and_then(|parent| all.get(&parent)).map_or_else(String::new, |it| it.path.clone());
                if let Some(name) = entry.attr_value(gimli::DW_AT_name) {
                    if !path.is_empty() {
                        path.push_str("::");
                    }
                    path.push_str(&dwarf.attr_string(&unit, name)?.to_string_lossy());
                }
                let of = match entry.attr_value(gimli::DW_AT_type) {
                    Some(AttributeValue::UnitRef(offset)) => Some(start + offset.0),
                    Some(AttributeValue::DebugInfoRef(offset)) => Some(offset.0),
                    _ => None,
                };
                let place = start + entry.offset().0;
                around.push((entry.depth(), place));
                let described = Entry {
                    tag: entry.tag(),
                    parent,
                    path,
                    size: number(gimli::DW_AT_byte_size),
                    align: number(gimli::DW_AT_alignment),
                    of,
                    at: number(gimli::DW_AT_data_member_location).unwrap_or(0),
                    count: None,
                };
                all.insert(place, described);
                if entry.tag() == gimli::DW_TAG_subrange_type
                    && let Some(array) = parent.and_then(|array| all.get_mut(&array))
                {
                    array.count = number(gimli::DW_AT_count);
                }
            }
        }
        Ok(Self { all })
    }

    /// The type with this name, which is whole.
    pub fn named(&self, name: &str) -> Option<Type> {
        let mut with_it = self.all.iter().filter(|(_, entry)| entry.path == name && entry.size.is_some());
        self.sized(*with_it.next()?.0)
    }

    /// Everything that took the place of this parameter in a function or a type whose path begins like that.
    pub fn given(&self, path: &str, parameter: &str) -> BTreeSet<Type> {
        let parameters = self.all.values().filter(|entry| entry.tag == gimli::DW_TAG_template_type_parameter);
        let given = parameters.filter_map(|entry| {
            let of = self.all.get(&entry.parent?)?;
            let name = entry.path.strip_prefix(&*of.path)?.strip_prefix("::")?;
            (name == parameter && of.path.starts_with(path)).then(|| self.sized(entry.of?))?
        });
        given.collect()
    }

    /// Where this field of the type is, and what it is. The fields of a tuple are `__0` and so on.
    pub fn field(&self, of: &str, name: &str) -> Option<(usize, Type)> {
        let mut fields = self.all.values().filter(|entry| entry.tag == gimli::DW_TAG_member);
        fields.find_map(|entry| {
            let of_it = self.all.get(&entry.parent?)?;
            let is_it = of_it.path == of && entry.path.strip_prefix(of)?.strip_prefix("::")? == name;
            is_it.then(|| Some((entry.at, self.sized(entry.of?)?)))?
        })
    }

    fn sized(&self, at: usize) -> Option<Type> {
        let entry = self.all.get(&at)?;
        let (name, size, align) = match entry.tag {
            gimli::DW_TAG_array_type => {
                let (of, count) = (self.sized(entry.of?)?, entry.count?);
                (format!("[{}; {count}]", of.name), of.size * count, of.align)
            }
            gimli::DW_TAG_pointer_type => (entry.path.clone(), entry.size.unwrap_or(ADDRESS), ADDRESS),
            // What is no more than a number lies as it is large.
            _ => (entry.path.clone(), entry.size?, entry.align.or(entry.size)?.max(1)),
        };
        Some(Type { name, size, align })
    }
}
