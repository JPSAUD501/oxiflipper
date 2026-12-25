// SPDX-License-Identifier: GPL-3.0-only

//! The types of a program on a computer, which has a heap and no reason to save flash: those that prost makes.

use std::{collections::BTreeMap, error::Error};

use prost_build::{Config, Module};

use crate::definitions::Definitions;

const HEAD: &str = "// SPDX-License-Identifier: GPL-3.0-only\n\n\
    // Made by `cargo protocol` from `crates/protocol/proto`. Change those files, and not this one.\n\n";

/// The name and the source of each file.
pub fn types(definitions: &Definitions) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let named = |package: &str| Module::from_protobuf_package_name(package);
    let files = definitions.for_types().file.into_iter().map(|file| (named(file.package()), file)).collect();
    let made: BTreeMap<_, _> = Config::new().generate(files)?.into_iter().collect();

    let mut sources = Vec::new();
    let mut modules = HEAD.to_owned();
    for (module, source) in made {
        let name = module.parts().collect::<Vec<_>>().join("_");
        modules += &format!("pub mod {name};\n");
        sources.push((format!("{name}.rs"), format!("{HEAD}{source}")));
    }
    let operations = definitions.operations()?;
    modules += "\n/// The name of each operation, and the JSON of what an agent reads about it: `name`, `description`, `effect`,\n\
                /// `longestMs` for a job, `inputSchema` and `outputSchema`.\n";
    modules += &format!("pub const OPERATIONS: [(&str, &str); {}] = [\n", operations.len());
    for name in operations.iter().map(|operation| &operation.name) {
        modules += &format!("({name:?}, include_str!(\"schemas/{name}.json\")),\n");
    }
    modules += "];\n";
    sources.push(("mod.rs".into(), modules));
    Ok(sources)
}
