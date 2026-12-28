// SPDX-License-Identifier: GPL-3.0-only

//! The two tools that need no Flipper: they work on the files of this computer.

use std::{path::PathBuf, sync::Arc};

use rmcp::model::{CallToolResult, ContentBlock, Tool, ToolAnnotations};
use serde_json::{Map, Value, json};

use super::{explained, failed};
use crate::theme;

/// So that a model can still see the dots.
const ANIMATIONS: usize = 8;

#[derive(Clone, Copy)]
pub enum OnThemes {
    Check,
    Pack,
}

impl OnThemes {
    pub const ALL: [Self; 2] = [Self::Check, Self::Pack];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Check => "theme_check",
            Self::Pack => "theme_pack",
        }
    }

    pub fn tool(self) -> Tool {
        let (said, only_reads, more) = match self {
            Self::Check => (
                "Says what the Flipper has of a theme in a folder of this computer, and what is wrong with it. The theme can \
                 be packed or still PNG pictures. It changes nothing and needs no Flipper.",
                true,
                json!({ "preview": {
                    "type": "boolean",
                    "description": "Also gives a picture of its animations, letters and icons on the display. Only for one theme.",
                } }),
            ),
            Self::Pack => (
                "Makes a theme out of a folder of this computer with Anims (manifest.txt, and folders with meta.txt and \
                 frame_0.png), Icons (folders with PNG pictures) or Fonts (u8g2 .c), as Momentum's packer does. It replaces a \
                 theme that it made before. Call theme_check first. To use it, the folder goes to /ext/asset_packs.",
                false,
                json!({
                    "out": {
                        "type": "string",
                        "description": "The whole path of the folder that the theme goes into. Without it, asset_packs beside the theme",
                    },
                    "over": {
                        "type": "boolean",
                        "description": "Replaces what is there, also when oxi did not make it. Ask the person first",
                    },
                }),
            ),
        };
        let mut properties = json!({ "folder": {
            "type": "string",
            "description": "The whole path of the folder of the theme, or of one with several themes in it",
        } });
        if let (Some(all), Value::Object(more)) = (properties.as_object_mut(), more) {
            all.extend(more);
        }
        let mut input = Map::new();
        input.insert("type".into(), json!("object"));
        input.insert("properties".into(), properties);
        input.insert("required".into(), json!(["folder"]));
        input.insert("additionalProperties".into(), json!(false));
        let hints = ToolAnnotations::new().read_only(only_reads).destructive(!only_reads).open_world(false);
        Tool::new_with_raw(self.name(), Some(said.into()), Arc::new(input)).with_annotations(hints)
    }

    pub fn run(self, arguments: &Map<String, Value>) -> CallToolResult {
        let path = |name: &str| arguments.get(name).and_then(Value::as_str).map(PathBuf::from);
        let is = |name: &str| arguments.get(name).and_then(Value::as_bool).unwrap_or_default();
        let Some(folder) = path("folder") else { return failed("Say the `folder` of the theme.") };
        let answer = match self {
            Self::Check => theme::check(&folder, is("preview").then_some(ANIMATIONS)),
            // The one who asks a model for a theme said yes, and what is not ours stays.
            Self::Pack => theme::pack(&folder, path("out").as_deref(), is("over"), |_| Ok(())),
        };
        match answer {
            Ok(answer) => {
                let mut result = CallToolResult::structured(answer.value);
                if let Some(png) = answer.png {
                    result.content.push(ContentBlock::image(data_encoding::BASE64.encode(&png), "image/png"));
                }
                result
            }
            Err(error) => failed(&explained(&error)),
        }
    }
}
