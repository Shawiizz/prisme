# Controller profiles, second format

Design of the rework of the controller profiles (branch `controllers`). The first format grew
into a small programming language written as configuration: modes and `when` emulating a
script's state, a knob's 128 positions written one by one, report bytes, SysEx nibbles, meters
LED by LED. The S4 MK3's profile was 2 000 lines, the LPD8's 1 400 controls.

The rule of the second format: **a profile tells what the controller has and what each control
does; how the controller speaks is code.**

| Pilot | First format | Second format | Its driver |
| --- | --- | --- | --- |
| Pioneer DDJ-SB2 | 592 lines | 134 | `pioneer-ddj`: meters, init |
| Akai LPD8 | 1 454 | 74 | none |
| Numark Mixtrack Platinum | 481 | 114 | `numark`: screens, rings, meters |
| Traktor Kontrol S4 MK3 | 2 009 | 97 | `native-instruments`: HID fields, colours, meters |

## Two halves

| | Where | What |
| --- | --- | --- |
| Layout and bindings | the profile (JSON) | the controls, by name, their address on a plain MIDI controller; the sides and the decks they drive; the action of each control in each layer and pad page; the values of plain lights |
| Protocol | a driver (Rust, `crates/prisme-control/src/driver/`) | HID reports and their fields, SysEx, screens, meters, rings, colours, init and close messages, a jog's resolution |

A profile without `driver` is a plain MIDI controller: notes and controllers in, values on the
same notes out. A driver is written for a family and knows each model of it by the profile's
`name`.

The layout is read (`Layout::profile`, `layout.rs`) into the profile the controllers have always
run on: its sides and pages become modes, its deck controls one mapping per deck. The reader,
the lights and the learning are unchanged; a profile of the first format is still read, so the
DJ's own profiles and exports keep working.

## The profile

```json
{
  "name": "Pioneer DDJ-SB2",
  "ports": ["DDJ-SB2"],
  "driver": "pioneer-ddj",
  "channels": { "deck": [0, 1, 2, 3], "pads": [7, 8, 9, 10] },
  "sides": [{ "name": "left", "decks": [1, 3] }, { "name": "right", "decks": [2, 4] }],
  "deck": {
    "shift": { "note": 63, "do": "shift" },
    "play": { "note": 11, "do": "play" },
    "cue-shifted": { "note": 72, "do": "start", "shows": "cue" },
    "sync": { "note": 88, "do": ["sync.once", "sync.off"], "hold": { "do": "sync", "ms": 275 } },
    "trim": { "cc": 4, "fine": 36, "do": "trim", "shift": "fx.knob1" },
    "hotcue1": { "note": 0, "channel": "pads", "do": "hotcue1" }
  },
  "controls": {
    "crossfader": { "cc": 31, "channel": 6, "fine": 63, "do": "mixer.crossfader" }
  }
}
```

- **`deck`**: the controls of one side, written once; their actions name no deck (`play`), each
  drives the deck its side is on. `"library.load{deck}"` names the deck in another action; an
  action of `general`, `mixer`, `library`, `autodj`, `sampler` or `main` is the controller's.
- **`channels`**: `deck` the MIDI channel of each deck (the controller tells the deck by it);
  other lists a deck's controls name (`"channel": "pads"`). Without `deck`, each side has a
  `channel` and changes decks itself, by keys doing `deck.next`, `deck.first`, `deck.second`
  or `deck.<n>`.
- **`sides`**: the halves of the controller. A deck control doing `shift` is its side's shift.
- **`pages`**: the actions of a control (a row of pads, `"note": [0, 1, …]`) in each page, the
  first shown first; `null` where it does nothing (dark there). Keys doing `page.<name>` show
  a page on every control of their scope that has it; with `"toggle": true`, pressed on their
  own page they go back to the first; `held` and `once` as before. A side that changes decks
  keeps its pages over them; a deck with a channel of its own has its own. An entry may be an
  object with its own gestures (`{ "do": "hotcue1", "shift": "hotcue1.delete" }`).
- **`controls`**: the controls of no side, with full actions.
- **Gestures**: `shift` (its action while shift is held, or an object with its own gestures,
  as an encoder's `left`/`right`), `while` (its action while a key doing `shift.<name>` is held:
  `{ "grid": "grid.later" }`), `hold`, `double` (an action, or `{ "do", "ms" }`), `chord`
  (`{ "with": "<control>", "do" }`), `alone`, `latch`, `set`, `encoding`, `fine`, `invert`,
  `scale`, `step`, `positions` (a switch, or a knob in steps: `{ "0-12": "page.bank1" }`),
  `left`/`right` (an encoder pressing keys).
- **Lights**: a control lights by its action's state at 127 and 0, or at its `light` values, or
  at the profile's `lights`; `shows` lights it by another action's state; a control with only
  `shows` is a light alone.
- **Names**: the key of a control is its name; a driver's controls have no address, the driver
  names them on each side.

## Drivers

What a driver tells before the controller opens (`driver::hardware`): its controls by side and
name, its HID device (ids, reports, which field lights each key), the values of its lights by
colour, its decks' colours, its jogs' steps. What it does while it is open (`Driver`): what it
sends on opening and closing, and what it shows at each tick of the decks (`Shown`: a deck's
measures, the levels and their clipping) through `Out` (whole messages, and lights sent only
when they change). Each driver is tested with the bytes of its controller.

## Learnt mappings and published profiles

Learnt mappings bind controls by their address, as before: a named control is an address the
reader knows, so nothing learnt is to be carried over.

Profiles are published with the version of their format (5 for the second): a Prisme that reads
an older format leaves them, and keeps those it has.

## Next

1. The other profiles, family by family, from the Mixxx mappings again, with the drivers their
   families need (Pioneer, Numark, Denon, Hercules, Native Instruments, Reloop…).
2. The first format's protocol fields gone from the profile once no shipped profile uses them;
   this file becomes the README.
