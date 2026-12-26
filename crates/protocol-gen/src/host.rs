// SPDX-License-Identifier: GPL-3.0-only

//! The types of a program on a computer, which has a heap and no reason to save flash: those that prost makes.

use std::{collections::BTreeMap, error::Error};

use prost_build::{Config, Module};

use crate::definitions::{Definitions, comment};

const HEAD: &str = "// SPDX-License-Identifier: GPL-3.0-only\n\n\
    // Made by `cargo protocol` from `crates/protocol/proto`. Change those files, and not this one.\n\n";

/// A table of the choices of an enum, with what is said above each. The first is left out, as it means none of them.
fn said_of(definitions: &Definitions, table: &str, of: &str, named: fn(&str) -> String) -> Result<String, String> {
    let choices = definitions.choices(of)?;
    let choices: Vec<_> = choices.values().filter(|choice| choice.number() != 0).collect();
    let mut out = format!("pub const {table}: [(&str, &str); {}] = [\n", choices.len());
    for choice in choices {
        let said = comment(&choice.parent_enum().parent_file(), choice.path());
        out += &format!("({:?}, {said:?}),\n", named(choice.name()));
    }
    Ok(out + "];\n")
}

/// The name and the source of each file.
pub fn types(definitions: &Definitions) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let named = |package: &str| Module::from_protobuf_package_name(package);
    let files = definitions.for_types().file.into_iter().map(|file| (named(file.package()), file)).collect();
    // It grows with each operation, and a job is in many things that are small without it.
    let made: BTreeMap<_, _> = Config::new().boxed(".oxi.Job.found").generate(files)?.into_iter().collect();

    let mut sources = Vec::new();
    let mut modules = HEAD.to_owned();
    for (module, source) in made {
        let name = module.parts().collect::<Vec<_>>().join("_");
        modules += &format!("pub mod {name};\n");
        sources.push((format!("{name}.rs"), format!("{HEAD}{source}")));
    }
    let mut operations = definitions.operations()?;
    operations.extend(definitions.of_the_computer()?);
    modules += "\n/// The name of each operation, and the JSON of what an agent reads about it: `name`, `description`, `effect`,\n\
                /// `longestMs` for a job, `isPlanned` for one that no firmware does yet, `tool` for one that a model gets,\n\
                /// `inputSchema` and `outputSchema`.\n";
    modules += &format!("pub const OPERATIONS: [(&str, &str); {}] = [\n", operations.len());
    for name in operations.iter().map(|operation| &operation.name) {
        modules += &format!("({name:?}, include_str!(\"schemas/{name}.json\")),\n");
    }
    modules += "];\n";
    modules += "\n/// The tools that a model gets, and what it reads about each.\n";
    modules += &said_of(definitions, "TOOLS", "oxi.Tool", str::to_lowercase)?;
    modules += "\n/// Why something was not done, and what a person or a model reads about it.\n";
    modules += &said_of(definitions, "PROBLEMS", "oxi.Problem.Code", str::to_owned)?;
    sources.push(("mod.rs".into(), modules));
    Ok(sources)
}
