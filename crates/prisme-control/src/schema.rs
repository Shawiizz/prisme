//! The JSON Schema of the profiles, for the editors that check and complete them: the format
//! as Prisme reads it, its actions named.

use crate::profile::Profile;
use crate::target::Kind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Where the schema is published: a profile names it as its `$schema`.
pub const SCHEMA_URL: &str =
    "https://raw.githubusercontent.com/Shawiizz/prisme/main/apps/prisme-desktop/controllers/profile.schema.json";

/// An action of Prisme a control can drive, as the application lists them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListedTarget {
    pub id: String,
    pub group: String,
    pub label: String,
    pub kind: Kind,
}

/// The schema of a profile, `targets` the actions its controls can drive: offered as they
/// complete an action, any other written as well (a side's `play`, a page shown).
pub fn profile_schema(targets: &[ListedTarget]) -> Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(Profile)).expect("a schema is JSON");
    schema["$id"] = SCHEMA_URL.into();
    schema["title"] = "Prisme controller profile".into();
    let action = json!({
        "description": "An action of Prisme; on a side, its deck's (`play`), a page or a deck chosen",
        "anyOf": [
            {
                "enum": targets.iter().map(|t| &t.id).collect::<Vec<_>>(),
                // the editors that show what each one does (VS Code)
                "enumDescriptions": targets.iter().map(|t| format!("{}: {} ({})", t.group, t.label, t.kind)).collect::<Vec<_>>(),
            },
            { "type": "string" },
        ],
    });
    schema["$defs"]["Action"] = action;
    schema["$defs"]["Actions"] = json!({
        "anyOf": [{ "$ref": "#/$defs/Action" }, { "type": "array", "items": { "$ref": "#/$defs/Action" } }],
    });
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_offers_the_actions_and_any_other() {
        let targets = [ListedTarget {
            id: "deck1.play".into(),
            group: "Deck A".into(),
            label: "Play".into(),
            kind: Kind::Button,
        }];
        let schema = profile_schema(&targets);
        assert_eq!(schema["$id"], SCHEMA_URL);
        assert_eq!(schema["$defs"]["Action"]["anyOf"][0]["enum"], json!(["deck1.play"]));
        assert_eq!(schema["$defs"]["Key"]["properties"]["do"]["anyOf"][0]["$ref"], "#/$defs/Actions");
        assert!(schema["properties"]["deck"].is_object());
    }
}
