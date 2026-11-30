# Controller profiles, second format

Design of the rework of the controller profiles (branch `controllers`). The first format grew
into a small programming language written as configuration: modes and `when` emulating a
script's state, a knob's 128 positions written one by one, report bytes, SysEx nibbles, meters
LED by LED. The S4 MK3's profile is 2 000 lines, the LPD8's 1 400 controls.

The rule of the second format: **a profile tells what the controller has and what each control
does; how the controller speaks is code.**

## Two halves

| | Where | What |
| --- | --- | --- |
| Layout and bindings | the profile (JSON) | the controls, by name, their address on a plain MIDI controller; the sides and the decks they drive; the action of each control in each layer and pad page; the values of plain lights |
| Protocol | a driver (Rust, `crates/prisme-control/src/driver/`) | HID reports, SysEx, screens, meters, rings, colours, init and keep-alive messages, a jog's resolution, and a model's own behaviours no profile field tells |

A profile without `driver` is a plain MIDI controller: notes and controllers in, values on the
same notes out. A driver is written for a family (Native Instruments HID, Numark screens, Pioneer
DDJ) and knows each model of it; a model whose protocol is plain needs none.

## The profile

```json
{
  "name": "Pioneer DDJ-SB2",
  "ports": ["DDJ-SB2"],
  "credits": "From the Pioneer DDJ-SB2 mapping of Mixxx by …",
  "driver": "pioneer-ddj",
  "decks": { "channels": [0, 1, 2, 3], "pads": [7, 9, 11, 13] },
  "sides": [{ "name": "left", "decks": [1, 3] }, { "name": "right", "decks": [2, 4] }],
  "deck": {
    "play":  { "note": 11, "do": "play", "shift": "start" },
    "cue":   { "note": 12, "do": "cue" },
    "sync":  { "note": 88, "do": "sync.once", "hold": "sync" },
    "jog":   { "cc": 34, "encoding": "relativeOffset", "do": "jog" },
    "shift": { "note": 63, "do": "shift" },
    "pad":   { "note": [0, 7], "channel": "pads" }
  },
  "pages": {
    "keys":  { "cues": { "note": 27 }, "roll": { "note": 30 } },
    "cues":  ["hotcue1", "hotcue2", "hotcue3", "hotcue4", "hotcue5", "hotcue6", "hotcue7", "hotcue8"],
    "roll":  ["roll.0.0625", "roll.0.125", "roll.0.25", "roll.0.5", "roll.1", "roll.2", "roll.4", "roll.8"]
  },
  "controls": {
    "crossfader": { "cc": 31, "channel": 6, "do": "mixer.crossfader", "fine": 63 },
    "quantize":   { "note": 92, "do": "general.quantize" }
  },
  "lights": { "off": 1 }
}
```

- **`deck`**: the controls of one side, written once. Their actions name no deck (`play`): each
  drives the deck its side is on. Its address is on the deck's channel (`decks.channels`), or
  on another channel list it names (`"channel": "pads"`).
- **`decks.channels`**: the controller tells the deck by the channel (DDJ-SB2: deck 3 sends on
  channel 2). Without it, a side changes decks itself: its `decks` and a control doing
  `deck.next` (or `deck.1` … `deck.4`).
- **`sides`**: the halves of the controller. A control of `deck` is one per side; a shift held on
  a side shifts that side (the named shifts of the first format, without naming them).
- **`pages`**: the pad pages. `keys` choose them (a page key lights while its page is shown);
  each page gives the pads' actions in order. A page key held shows its page while held
  (`"held": true`), as a mode key does now.
- **`controls`**: the controls of no side (mixer, library, effects), with full actions.
- **Gestures** of a control, kept because they are bindings: `shift` (its action in the second
  layer), `hold`, `double`, `also` (`"do": ["a", "b"]`), `latch`, `set`, `encoding`, `fine`,
  `invert`, `scale`, `step`, `positions` (a switch: the action of each position, in place of
  `onValue`), `left`/`right` (an encoder pressing keys, in place of `down`).
- **Lights**: a control with an action that has a state lights by it, at 127 and 0, or at the
  values of `light` (`{ "on": 127, "off": 1, "paused": … }`), or the profile's `lights`. Colours
  (a hot cue's) are the driver's.
- **Names**: the key of a control is its name (`play`, `pad3`); the interface shows it, and a
  learnt mapping refers to it.

On a driver's controller, a control has no address: the driver names its controls (`play`,
`jog`, `pad1` of each side, `crossfader`), and the profile binds them. A driver may give a
model's whole profile in code when its layout is fixed by the hardware.

### Gone from the profile

| First format | Now |
| --- | --- |
| `modes`, `when`, `held`/`once` selects | `sides` and `pages`; anything else a model does is its driver |
| `onValue` (one entry per value) | `positions` |
| `down` | `left` / `right` |
| named shifts, `alone` | a shift per side; `alone` in a driver |
| `init`, `close`, `keepAlive` | the driver |
| `displays`, `outputs`, `meters` | the driver |
| light values as whole messages, `palette` | the driver |
| `hid` and HID fields | the driver |
| `jogStepsPerTurn` | the driver, or `"jog": { …, "steps": 720 }` on a plain MIDI controller |
| `chord` | `shift` with a side's or a named key (`"shift": "pad-mode"`) |

## Drivers

```rust
pub trait Driver: Send {
    /// The controls it reads from the bytes the controller sent.
    fn read(&mut self, bytes: &[u8], out: &mut Vec<Event>);
    /// What to send when the controller is opened, and on each tick (keep-alive).
    fn open(&mut self, out: &mut Outgoing);
    fn close(&mut self, out: &mut Outgoing);
    /// The lights of its controls, and what it shows of the decks: meters, rings, screens.
    fn show(&mut self, lights: &Lights, decks: &DeckView, out: &mut Outgoing);
}
```

Events are named controls with a value, as the plain MIDI reader gives them from a profile's
addresses: the rest of the path (layers, pages, holds, actions, pickup) is the same for both.
A driver is unit-tested with the bytes of its controller, as `end_to_end.rs` does now.

## Learnt mappings

Learning binds a control by its name when its profile names it, by its address otherwise
(`note 0 36`). The first format's learnt mappings are read once and rewritten: their address
becomes the profile's name for it when there is one.

## Published profiles

The app fetches profile updates every day. The second format is published under a new path
(`controllers/2/`), so that the versions already out keep reading the first one, which is no
longer updated.

## Order of the work

1. The format: types, reader to the runtime mappings, schema, tests.
2. The driver trait, the plain MIDI driver, and the four pilots: DDJ-SB2 (plain MIDI), Mixtrack
   Platinum (screens), S4 MK3 (HID), LPD8 (pages).
3. Learnt mappings and the user's own profiles carried over; the interface (assign panel,
   settings) on control names.
4. The other profiles, family by family, from the Mixxx mappings again.
5. The first format removed; this file becomes the README.
