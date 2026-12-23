//! The page's types of what the backend sends it and takes from it, generated from those of
//! Rust: written with `PRISME_WRITE_TYPES=1`, else compared with what the page has.

use crate::actions::edits::GridChange;
use crate::commands::folders::DroppedDto;
use crate::commands::new_version::NewVersionDto;
use crate::commands::pads::PadPageDto;
use crate::commands::preferences::Setting;
use crate::controllers::PluggedIn;
use crate::dto::*;
use crate::error::AppError;
use crate::preferences::KeyPreference;
use prisme_actions::screen::Drive;
use prisme_actions::switch::LiveSource;
use prisme_control::Target;
use prisme_control::{Band, Encoding};
use prisme_library::browse::Pick;
use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use ts_rs::{Config, TypeVisitor, TS};

/// The page's file of them.
const TYPES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/src/app/core/models/backend.ts");

/// The declarations of the types visited and of every type they use, by name, as ts-rs writes
/// and formats them in `folder`, the imports of the others left out: they share one file.
struct Declarations {
    cfg: Config,
    folder: PathBuf,
    declared: BTreeMap<String, (TypeId, String)>,
}

impl Declarations {
    fn new(folder: &Path) -> Self {
        let cfg = Config::new().with_large_int("number").with_out_dir(folder);
        Self { cfg, folder: folder.to_owned(), declared: BTreeMap::new() }
    }

    fn of<T: TS + 'static>(&mut self) -> &mut Self {
        self.visit::<T>();
        self
    }

    fn text(&self) -> String {
        let header = "// What the backend sends the page and takes from it, as it declares it: written by\n\
                      // its test (ts_types, PRISME_WRITE_TYPES=1), never by hand.\n\n";
        let declarations: Vec<&str> = self.declared.values().map(|(_, text)| text.as_str()).collect();
        format!("{header}{}\n\n{}\n", declarations.join("\n\n"), targets())
    }
}

impl TypeVisitor for Declarations {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if let Some(path) = T::output_path() {
            let name = T::ident(&self.cfg);
            if let Some((id, _)) = self.declared.get(&name) {
                assert!(*id == TypeId::of::<T>(), "two types are named {name}");
                return;
            }
            T::export(&self.cfg).unwrap();
            let file = std::fs::read_to_string(self.folder.join(path)).unwrap();
            let own =
                file.lines().filter(|line| !line.starts_with("import ") && !line.starts_with("// This file"));
            let text = own.collect::<Vec<_>>().join("\n").trim().to_owned();
            self.declared.insert(name, (TypeId::of::<T>(), text));
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
    }
}

/// The ids of the actions the page asks for, a deck's apart, each number in them left open:
/// `deck${number}.hotcue${number}`.
fn targets() -> String {
    let open = |id: &str| {
        let mut opened = String::new();
        for (at, c) in id.char_indices() {
            if !c.is_ascii_digit() {
                opened.push(c);
            } else if !id[..at].ends_with(|c: char| c.is_ascii_digit()) {
                opened.push_str("${number}");
            }
        }
        opened
    };
    let (mut deck, mut global) = (BTreeSet::new(), BTreeSet::new());
    for target in Target::all() {
        let id = target.to_string();
        match target.deck() {
            Some(0) => deck.insert(open(id.split_once('.').expect("deckN.action").1)),
            Some(_) => false,
            None => global.insert(open(&id)),
        };
    }
    let union = |ids: BTreeSet<String>| {
        let quoted =
            ids.iter().map(|id| if id.contains('$') { format!("`{id}`") } else { format!("\"{id}\"") });
        quoted.map(|id| format!("\n  | {id}")).collect::<String>()
    };
    format!(
        "/**\n * An action of a deck, after its `deck${{number}}.`.\n */\n\
         export type DeckActionId ={};\n\n\
         /**\n * An action of no deck.\n */\n\
         export type GlobalActionId ={};\n\n\
         /**\n * An action the page asks the backend for (`perform_action`).\n */\n\
         export type ActionId = `deck${{number}}.${{DeckActionId}}` | GlobalActionId;",
        union(deck),
        union(global)
    )
}

#[test]
fn the_page_has_the_types_the_backend_declares() {
    let folder = std::env::temp_dir().join(format!("prisme-types-{}", std::process::id()));
    let mut types = Declarations::new(&folder);
    types
        .of::<StatusDto>()
        .of::<ControlStateDto>()
        .of::<AppError>()
        // what the commands take and answer
        .of::<AudioDraftDto>()
        .of::<AudioChangeDto>()
        .of::<BackendChoiceDto>()
        .of::<DeviceDto>()
        .of::<LatencyChannelsDto>()
        .of::<LatencyDto>()
        .of::<TimecodeMakerDto>()
        .of::<Encoding>()
        .of::<Band>()
        .of::<VinylChangeDto>()
        .of::<Drive>()
        .of::<GridChange>()
        .of::<ExportSummaryDto>()
        .of::<ImportSummaryDto>()
        .of::<DroppedDto>()
        .of::<StoragePlaceDto>()
        .of::<DirListingDto>()
        .of::<Pick>()
        .of::<LibraryMenuDto>()
        .of::<QuickAddDto>()
        .of::<QuickAddedDto>()
        .of::<QuickPickDto>()
        .of::<SeparateDto>()
        .of::<LiveSource>()
        .of::<NewVersionDto>()
        .of::<crate::updates::UpdateState>()
        .of::<Setting>()
        .of::<KeyPreference>()
        .of::<TakenKeyDto>()
        .of::<ScreenDto>()
        .of::<TargetDto>()
        .of::<PadPageDto>()
        // what the events tell
        .of::<CardOffer>()
        .of::<SchematicDto>()
        .of::<DeviceSettingsDto>()
        .of::<prisme_rig::Rig>()
        .of::<OpenedDto>()
        .of::<PluggedIn>()
        .of::<UiActionDto>()
        .of::<ProgressDto>()
        .of::<crate::commands::Outcome<()>>()
        .of::<crate::actions::Edge>();
    let text = types.text();
    std::fs::remove_dir_all(&folder).unwrap();
    if std::env::var_os("PRISME_WRITE_TYPES").is_some() {
        std::fs::write(TYPES, &text).unwrap();
    }
    let written = std::fs::read_to_string(TYPES).unwrap_or_default().replace("\r\n", "\n");
    assert!(written == text, "backend.ts is behind: run the test again with PRISME_WRITE_TYPES=1");
}
