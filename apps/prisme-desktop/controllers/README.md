# Controller profiles

A profile maps a controller model, MIDI or HID, as soon as it is turned on in Settings →
Controllers, before anything is learnt on it. Learning a control on it takes the profile's
place for that control and that action; removing an action removes it from the profile's
controls too.

A profile tells what the controller has and what each control does; how the controller speaks
beyond its notes and controllers (HID reports, SysEx, screens, colours, what it is sent on
opening and closing) is its **driver**, code in `crates/prisme-control/src/driver/`. A profile
(`crates/prisme-control/src/profile.rs`) is read into the model the controllers run on
(`model.rs`): its mappings, the modes its sides and pages are, its lights, meters and rings.

## Where profiles come from

Three layers, each replacing the one before it for the same file name
(`src/controller_profiles.rs`):

1. The profiles shipped with the version of Prisme (this folder, compiled in).
2. The profiles published since, fetched from this folder on GitHub once a day (or from
   Settings → Controllers → Look for updates) into the data folder's
   `controller-updates`. `index.json` lists them: of each file, the digest of its text, its
   revision (raised at each change) and the version of the format it was written in. A
   Prisme takes a published profile only if it is a later revision than the one it ships, in
   a format it reads (`PROFILE_FORMAT` in `crates/prisme-control`, raised when profiles may use
   what an older Prisme does not read).
3. The DJ's own, in the data folder's `controllers` (Settings → Controllers → Open the
   folder): a file of the same name as a shipped one replaces it, another adds a model.
   **Export as a profile**, beside a controller in use, writes there what it drives now: its
   model's profile, with the controls the DJ learnt (`learnt`) and the actions taken off it
   (`off`); a start for a profile of one's own, or one to send.

## Schema

`profile.schema.json` is the format below as a JSON Schema, generated from the types Prisme
reads, with the actions of the app (`targets.json`, from `crates/prisme-control/src/listed.rs`)
offered where an action is written. A profile naming it as its `"$schema"` is checked and
completed by editors such as VS Code.

The tests keep the published files in step: `PRISME_WRITE_TARGETS=1 cargo test -p
prisme-control listed` writes `targets.json`, then `PRISME_WRITE_PROFILES=1 cargo test -p
prisme-desktop controller_profiles` writes `index.json`, the schema and `models.json` (what
each profile drives, for the website's list of controllers). A profile changed or added gets a
later revision in the index then. `cargo run -p prisme-control --example compiled
-- <file>` prints the model a profile is read into, to compare two versions of it.

## Format

```json
{
  "name": "Pioneer DDJ-SB2",
  "ports": ["DDJ-SB2"],
  "driver": "pioneer",
  "channels": { "deck": [0, 1, 2, 3], "pads": [7, 8, 9, 10] },
  "sides": [{ "name": "left", "decks": [1, 3] }, { "name": "right", "decks": [2, 4] }],
  "deck": {
    "shift": { "note": 63, "do": "shift" },
    "play": { "note": 11, "do": "play" },
    "cue-shifted": { "note": 72, "do": "start", "shows": "cue" },
    "sync": { "note": 88, "do": "sync", "hold": { "do": "sync.once", "ms": 450 } },
    "trim": { "cc": 4, "fine": 36, "do": "trim", "shift": "fx.knob1" },
    "hotcue1": { "note": 0, "channel": "pads", "do": "hotcue1" }
  },
  "controls": {
    "crossfader": { "cc": 31, "channel": 6, "fine": 63, "do": "mixer.crossfader" }
  }
}
```

| Field | |
| --- | --- |
| `name` | The model, as the settings show it. A driver knows its models by it. |
| `ports` | The controller is the MIDI port whose name holds one of these, case aside; of several models, the longest name wins. None for a HID controller: its driver tells its ids. |
| `credits` | Where the mapping comes from, when it is not Prisme's own. |
| `verified` | `true` once tried on the controller itself; the settings tell a profile that is not. |
| `variant` | `true` for another profile of a model's ports (a firmware or an edition of its own): never found by itself, offered in Settings → Controllers for a controller its ports fit as closely as its model's, the choice kept for that controller. |
| `driver` | Its driver's family (`pioneer`, `numark`, `native-instruments-hid`…), for a model that speaks beyond notes and controllers lit by their values. |
| `jogSteps` | Steps in a turn of its jog wheels (720 when left out; a HID driver tells its own). |
| `channels` | The MIDI channel of each deck, from deck 1: `deck` the deck's controls', others a deck's controls name (`"channel": "pads"`). Without `deck`, each side has a `channel` and changes decks itself. |
| `sides` | The halves of the controller: `name`, its `decks` (the first at first), its `channel` when the decks have none. |
| `deck` | The controls of each side, by name, written once: their actions name no deck (`play`), each drives the deck its side is on. |
| `controls` | The controls of no side, by name, their actions whole (`mixer.crossfader`, `deck2.filter`). |
| `pages` | The actions of a control in each page (see Pages). |
| `layouts` | Pages many models share, by name (`["beatJump", "keyShift"]`), from `crates/prisme-control/src/layouts.json`: a layout gives its pages to the controls of the profile that have the names it uses (`jump`, `jump-shorter`…). A profile's own `pages` of a control win. |
| `lights` | The values of the lights by state for those that tell none (`{ "on": 1, "off": 0 }`). |
| `learnt` | The controls the DJ learnt, by name, as `controls` are written: before all the others, on top of them. |
| `off` | The actions the DJ took off: no control drives them but those learnt. |

### Controls

| Field | |
| --- | --- |
| `note`, `cc`, `pitchBend` | Where it is on a plain MIDI controller: a note or controller number, or a row of them (`[0, 1, 2, 3]`, a row of pads, one control each); `pitchBend: true` for the channel's pitch bend. A driver's controls have none: it names them. |
| `hid` | A field of a HID controller's reports its driver does not name (`{ "report": 1, "byte": 13, "bit": 2 }`): a control learnt. |
| `channel` | Its MIDI channel, or a list of `channels` (on a deck); a side's or 0 when left out. |
| `label` | What it is called on the controller, as printed there: the interface names it so. |
| `do` | Its action, or several driven together (`["fx.mix", "fx2.mix"]`). On a side: `play` for its deck's, `library.load{deck}` naming the deck, an action of `general`, `mixer`, `library`, `autodj`, `sampler` or `main` as it is; `shift` the side's shift (the controller's in `controls`), `shift.<name>` a key held by name (see `while`), `page.<name>` a page shown, `deck.first`, `deck.second`, `deck.next`, `deck.<n>` a side's deck chosen. |
| `shift` | What it does while shift is held: an action, or a control's fields (`{ "left": …, "right": … }`). |
| `while` | What it does while a key doing `shift.<name>` is held, by that name: `{ "grid": "grid.later" }`. |
| `hold` | Its action held down a while: an action (500 ms), or `{ "do", "ms" }`. |
| `double` | Its action pressed twice in a row: an action (300 ms), or `{ "do", "ms" }`. |
| `chord` | `{ "with": "<control>", "do" }`: its action pressed while that control is held. |
| `alone` | A shift key's action pressed and let go alone, no other control of the controller moved meanwhile (`"general.close"`). |
| `left`, `right` | An encoder pressing keys: a step to the left presses `left`, to the right `right`. |
| `positions` | A switch, or a knob in steps: the action of each of its values (`"127"`) or ranges of them (`"13-46"`), or a control's fields there (`{ "do": "mixer.crossfader", "set": 0.5 }`). |
| `encoding` | For encoders: `relative` (two's complement), `relativeOffset` (around 64), `relativeOffsetNoZero` (around 64 with no zero), `relativeSigned` (a sign bit), `relativeZero` (0 one step right, 127 one left), `absoluteWrap` (a position wrapping around, a jog's angle: its changes are the steps). An encoder may drive a fader's action: its steps move the setting. |
| `fine` | The controller number of the low half of a 14-bit control. |
| `invert` | A fader whose lowest value is at its top; an encoder turning the other way. |
| `scale` | An encoder's steps multiplied by this; below 1 they add up to whole steps. |
| `step` | How far a step of an encoder moves a fader's action, a share of its travel (1/64 when left out). |
| `set` | A key putting a fader's action, or several, at a position (`0.5`, lit while it stands there), or at each of two in turn (`[0, 1]`, lit at the second). |
| `latch` | A key driving an action while held, latched: a press holds it, the next lets it go. |
| `held`, `once` | A page key showing its page while held, or for one press of a control of the page. |
| `inUnit` | A knob the controller applies itself to what plays on its own sound card (HEADPHONES MIX, MASTER LEVEL): it drives its action only while that plays elsewhere. |
| `toggle` | A page key pressed on its own page goes back to the first; lit while its page shows. |
| `light` | Its values by state (see Lights). |
| `shows` | The action whose state its light shows, in place of its own; a control with only `shows` is a light alone. |
| `meter` | A level it shows: `of` (`deck` on a side, `deck1`…, `main`, `main.left`, `main.right`), `scale: "vu"` as most controllers' scripts show it (else straight, or raised to `curve`), from `min` to `max` or as one of `steps`, `clip` a while after the level reached full scale; or, an LED of a meter, lit from the share `from` of the level up, `clip` among its light's values. |
| `ring` | A value it shows from `min` to `max`: `of` a fader's action (`pitch` on a side), or a deck's track's `position` or record's `turn`. |

### Pages

`pages` gives, by control, its actions in each page, in order (a row's controls in turn),
`null` where it does nothing; the first page is shown first. An entry is an action or a
control's fields (`{ "do": "hotcue1", "shift": "hotcue1.delete" }`).

```json
"deck": {
  "pads": { "note": [0, 1, 2, 3], "channel": "pads" },
  "pad-mode": { "note": 11, "channel": "pads", "do": "page.hotcue", "shift": "page.sampler" }
},
"pages": {
  "pads": { "hotcue": ["hotcue1", "hotcue2", "hotcue3", "hotcue4"], "sampler": ["sample5", "sample6", "sample7", "sample8"] }
}
```

The controls with the same pages turn them together: a key doing `page.<name>` shows that page
on every control of its side (or of none, in `controls`) that has it. A side that changes decks
by a key keeps its pages over them; a deck with a channel of its own has its own. A key with
nothing to do in a page shows dark there. A control may have several sets of pages (a list of
them), each turned by keys of its own; where none gives it an action, it does its own.

### Lights

A light shows the state of its action: `on` and `off` for most, `off`, `loaded` and `playing`
for the sampler's pads, `on` (on the cue point), `paused` (stopped elsewhere) and `off` for
the cue key, `waiting` for a stem's key while its change waits for the next bar, and `pressed`
for any key while it is held, if it names it (let go, `off` if its action has no state of its
own). Its values by state are numbers, or `{ "blink": [a, b],
"ms": n }` for two in turn; on a HID light of three colours, `[r, g, b]`. A state it does not
name shows as `on`, but `off`, and `waiting`, which blinks between `on` and `off` (250 ms
each); without values, 127 and 0:

```json
"light": { "on": 127, "off": 1, "loaded": 56, "playing": { "blink": [9, 0], "ms": 250 } }
```

A hot cue's light takes its colour when its driver gives the model's values by colour.

## Drivers

A driver tells, before the controller opens, what the profile cannot (`driver::hardware`): its
controls by name, as fields of its HID reports; how it is found and written to over HID; the
values of its lights by colour; the colour of each deck; its jogs' steps. While the
controller is open (`Driver`), it sends what the model wants on opening and closing, and shows
what it shows of the decks at each tick: screens, meters LED by LED. Most models are a table
of their family (`driver/models/`): what each is sent (`messages.rs`), or, over HID, its
reports and fields (`reports.rs`); a few have code of their own (`pioneer.rs` the DDJ-SB2's
meters, `numark.rs` the jog wheels' screens, `native_instruments/` the S4 MK3). Each is tested
with the bytes its controller is sent.

## HID controllers

Many controllers speak HID rather than MIDI (Native Instruments' Traktor Kontrol, older
Hercules, Pioneer CDJs in HID mode). Prisme reads them through hidapi on Windows, macOS and
Linux (`src/controller_hid.rs`); on Linux, the DJ needs read and write access to the device's
`/dev/hidraw*` (a udev rule, as for Mixxx). Android and iOS have no HID controllers yet.

A HID device is named `<product> (HID <vendor>:<product id>)`, `2- ` before it for the second
of a model, and listed with the MIDI ports in Settings → Controllers. One of a model Prisme
knows is opened when plugged in, as a MIDI controller is (or waited for while another program
holds it); the others are listed apart, not offered, as most HID devices are no controllers
(keyboards, mice, touch screens and the computer's own are never listed). A controller seen
both as a MIDI port and as a HID device (a Hercules with its driver) is used one way only: by
HID if Prisme knows it so and not by MIDI, else by MIDI, its maker's driver then speaking to
the device itself.

### Learning

On a HID controller, the field that changes is the control learnt: a field its driver names if
it holds the change; else a key pressed is its bit, an encoder the nibble or byte that counts, a
fader the byte or two that changed. A fader of a model Prisme does not know is best given its
width in a driver.

### Without the controller

A debug build plugs in a simulated HID device, which Prisme takes as it takes a real one, by
its ids: commands feed it reports and read back what Prisme wrote to it, over CDP
(`window.__TAURI_INTERNALS__.invoke(...)`):

| Command | |
| --- | --- |
| `simulate_hid_plug` | `{ device: { product, vendorId, productId, interface?, usagePage?, usage?, numbered?, lengths: { "<report id>": <bytes> } } }`: plugged in; gives back `{ id, name }`. |
| `simulate_hid_report` | `{ id, report: [...] }`: a report, as the device would send it. |
| `simulate_hid_set` | `{ id, values: [{ control, value }] }`: the last report of each field's id, changed by the values. |
| `simulated_hid_written` | `{ id }`: the output reports written to it since last asked. |
| `simulate_hid_unplug` | `{ id }`. |

The input reports a model asks for when it is opened (`inputs`) are the last of their ids it was
fed, zeros before.

## Pioneer DDJ-SB2

`pioneer-ddj-sb2.json` comes from the Mixxx mapping by Be and Michael Stahl (DG3NEC),
GPL-2.0-or-later, read by hand with its script, its keys put since as the maker's hardware diagram
of the model for rekordbox has them; not yet tried on the controller. Decks 3 and 4 answer on their
own channels in four-deck mode, as the controller sends them.

- Transport: shift + PLAY plays from the cue, shift + CUE goes to the start, stopped. SYNC locks to the
  deck that leads or lets it go, shift + SYNC has the deck lead.
- Each side's shift shifts its own deck's knobs only.
- Jog wheels: VINYL chooses whether a touch scratches or only nudges; under shift, the platter and
  the ring search through the track. The ring sends nothing while it turns slowly. Shift + VINYL: slip.
- Shift + KEY LOCK: the range of the tempo fader. Shift + the headphones key: the deck behind's
  (1 and 3, 2 and 4). HEADPHONES MIX is the controller's own.
- Effects: unit 1 is deck A's chain, unit 2 deck B's. A key turns its effect on or off as it is
  pressed, and lights while it is on; under shift it changes the effect, held it focuses it.
  The knob is the three effects' levels together, their periods under shift; under shift, the
  gain, high and mid knobs of a side are its deck's three effect knobs (an effect's amount, or
  the focused one's amount, second knob and period).
- Browse knob: the tracks, under shift the lists; its click and BACK go from the lists to the
  tracks and back.
- Pads, as the controller pages them: hot cues 1-4 and 5-8, deleted under shift; auto loop (1, 2, 4
  and 8 beats; shifted: 1/16, 1/8, 1/4 and 1/2); manual loop (in and out, which give their edge to the
  jog wheel while the loop plays, exit, halve; shifted: the loop moved back or ahead by its length, its
  start again, double); rolls 1/16 to 8 (PAD FX 1 in rekordbox, ROLL on the key); the effects 1-4 and
  5-8 of PAD FX 1 while held (PAD FX 2 in rekordbox); sampler (play, stop under shift, load, eject
  under shift).
- Auto DJ keys: skip on the left, on/off on the right. Level meters per deck, red at clip.

Left out: the fader start under shift, the gradual return of the tempo, the focused effect's
fourth and fifth parameters (low EQ and filter knobs under shift), the chain presets, the
skin's panels, the meters twinkling under Auto DJ.

## Pioneer DDJ-FLX4 and DDJ-400

- The effects of the pads are `padfx1` to `padfx32`, in the order rekordbox has them: PAD FX 1 (1-8),
  the same under shift (9-16), PAD FX 2 (17-24) and the same (25-32), on the DDJ-FLX2 and the DDJ-FLX10
  too.
- Pads: the DDJ-FLX4 changes its pads only once the software sent the message of the mode key back:
  its driver does (`PadModes`, in `pioneer.rs`, for every model that needs it).
  Its pads under KEY SHIFT and BEAT JUMP are shared layouts. Its mode keys do `pads.<mode>` too: the pads of the
  deck on the screen follow.
- BEAT FX is the effect unit of Prisme's mixer (`unit.*`), on the deck or the decks CH SELECT points
  at; the pads' effects are the deck's own, whatever CH SELECT.
- IN and OUT blink while a loop plays; pressed then, or under shift, they give their edge to the jog
  wheel, blinking faster until pressed again. A loop of four beats is 4 BEAT/EXIT on the DDJ-FLX4, IN
  held for a second on the DDJ-400, which sends it as a key of its own.
- SYNC held for a second comes as a key of its own: the deck leads the others.
- HEADPHONES MIX, HEADPHONES LEVEL and MASTER LEVEL are the controller's own (`inUnit`): they drive
  Prisme only while the headphones, or the master, play elsewhere than on its sound card.

## Native Instruments Traktor Kontrol S4 MK2

`native-instruments-traktor-kontrol-s4-mk2.json` (HID) comes from the Mixxx mapping by Owen
Williams and Fayaaz Ahmed, GPL-2.0-or-later, read by hand with its script (its generator:
`prisme-controllers-staging/hid/`); not yet tried on the controller.

- Decks: the deck switch of each side flips it between A and C (left) or B and D (right), its
  light dim on A or B, full on C or D; the deck letters light. The mixer's channels are decks 1
  to 4.
- Transport: shift + PLAY the key lock, shift + CUE back to the start (stopped). SYNC tapped
  locks or lets go, held 300 ms matches once.
- Each side's shift shifts its own deck's keys; the mixer's, the browser's and the effect keys
  take either.
- Jog wheels: 1024 steps a turn (the counter's byte), the top touched; under shift, a search.
- Hot cues 1-4, deleted under shift, red on A and B and blue on C and D as the script has them,
  in their own colour when set. The remix pads: samples 1-4 of the deck (load, play, stop), emptied
  under shift.
- Loops: in and out, lit while a loop plays; the loop encoder doubles or halves the loop, or the
  size of the next one, under shift moves the key by a semitone; its push a loop of the size, under shift the key back. The move
  encoder jumps by the size, under shift doubles or halves it; its push reloops (and stops,
  under shift). SLIP slips; under shift the tempo fader's previous range, RESET its next.
- Effects: each side's unit is its deck's chain: its three keys turn the effects on and off (the
  next effect under shift), its three knobs their amounts, its mix knob their levels together.
  A channel's two FX assign keys turn its deck's chain on and off.
- Mixer: volume, EQ, filter, the gain encoder (0 dB on its push; under shift it moves the beat
  grid, under the browser's PLAY key its tempo), headphones, crossfader, cue mix. Six-LED meters
  per channel, the peak LEDs, the main clip LEDs, the loaded lights.
- Browser: the knob through the tracks, under shift the lists; its push loads or opens; PREVIEW,
  QUANTIZE, SNAP (the library), the record key and its lights.

Left out: the loop size shown on the seven-segment displays, the auto-slip mode (shift + PLAY
key of the browser), rounding the tempo, the effect units' mode keys, the remix pads as loop rolls
(a setting of the script), the internal clock's leader light.
