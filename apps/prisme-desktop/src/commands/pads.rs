//! A deck's pads on the screen: what each mode's pads perform, are called and say.

use prisme_actions::pads::Page;
use prisme_control::{beats_text, Beats, DeckAction, Label, Target, CUT_BEATS, PAD_FX, ROLL_BEATS};
use serde::Serialize;

/// A mode of a deck's pads on the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PadPageNames"))]
pub struct PadPageDto {
    pub page: Page,
    pub pads: Vec<PadDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PadName"))]
pub struct PadDto {
    /// Its action, of whichever deck (`loop.0.25`).
    pub action: String,
    /// What it is called, as short as on a controller.
    pub name: &'static str,
    /// Its beats, or its number.
    pub caption: String,
    pub label: Label,
}

impl PadDto {
    fn of(action: DeckAction) -> Self {
        let (name, caption) = match action {
            DeckAction::LoopBeats(Beats(beats)) => ("LOOP", beats_text(beats)),
            DeckAction::JumpBeats(Beats(beats)) => ("JUMP", beats_text(beats)),
            DeckAction::Roll(roll) => ("ROLL", beats_text(ROLL_BEATS[roll])),
            DeckAction::Cut(cut) => ("CUT", beats_text(CUT_BEATS[cut])),
            DeckAction::Slice(slice) => ("SLICE", (slice + 1).to_string()),
            DeckAction::PadFx(pad) => {
                (PAD_FX[pad].name(), PAD_FX[pad].beats.map_or(String::new(), beats_text))
            }
            _ => ("", String::new()),
        };
        Self { action: action.to_string(), name, caption, label: Target::Deck(0, action).label() }
    }
}

/// The modes of pads the screen shows by their action, in the order of `Page::ALL`.
#[tauri::command]
pub fn pad_pages() -> Vec<PadPageDto> {
    let pads = |page: Page| page.actions().into_iter().map(PadDto::of).collect();
    Page::ALL.into_iter().map(|page| PadPageDto { page, pads: pads(page) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modes_of_pads_name_each_pad_by_its_action_and_its_beats_or_number() {
        let pages = pad_pages();
        let pad = |page: Page, at: usize| {
            let pad = &pages.iter().find(|p| p.page == page).unwrap().pads[at];
            [pad.action.as_str(), pad.name, &pad.caption]
        };
        assert_eq!(pad(Page::Loops, 0), ["loop.0.25", "LOOP", "1/4"]);
        assert_eq!(pad(Page::Jump, 0), ["jump.-32", "JUMP", "-32"]);
        assert_eq!(pad(Page::Slice, 0), ["slice1", "SLICE", "1"]);
        assert_eq!(pad(Page::Fx, 3), ["padfx4", "V.BRAKE", "3/4"]);
        assert_eq!(pad(Page::Fx, 14), ["padfx15", "SPACE", ""]);
        assert_eq!(pages.iter().find(|p| p.page == Page::Cut).map(|p| p.pads.len()), Some(4));
    }
}
