# Prisme design system

**White light for the interface, the spectrum for the music.** A prism splits white light into
its colours; Prisme splits music into its frequencies and its harmony. The interface itself is
colourless glass, and colour appears only where it carries information.

The DJ looks at the screen between two gestures on the records, in the dark, often a metre
away. Everything here serves that glance.

## Files

| File | Role |
|---|---|
| `frontend/src/styles/tokens.css` | Every colour, size and duration. **The source of truth.** |
| `frontend/src/styles/components.css` | Ready-made classes `.pr-*`: buttons, choices, key chips, readouts, pads, fields, dialogs, tables. |
| `frontend/src/styles/fonts.css` | Instrument Sans and Martian Mono, shipped in `styles/fonts` (OFL): the app works offline. |
| `design/reference/main-screen.html` | The Decks view at 1280 × 800. **The exact visual model.** |
| `design/reference/main-screen-library.html` | The Library view. |
| `design/reference/design-system.html` | Every token and component on one board. |
| `design/logo.svg` | The logo, a glass prism, with its glow: the app icon and large sizes. |
| `design/logo-mark.svg` | The same prism tight around it, without the glow: the title bar and small sizes. |

The reference pages load the app's own stylesheets: open them in a browser from the repository,
they always show the current system.

## Using it

The build loads the three stylesheets before `styles.scss` (`angular.json`), so every component
can use the classes and the tokens.

- Components use the `.pr-*` classes for what they cover, and the `--pr-*` tokens for anything
  else. **No colour or size is written in a component**, not even in a canvas painter: read the
  token (`getComputedStyle`).

## Colours

Three families that never mix, plus three states.

| Role | Token | Value |
|---|---|---|
| Background, behind the waveforms | `--pr-void` | `#0A0B0D` |
| Panels, bands, sidebar | `--pr-base` | `#111316` |
| Set pads, fields | `--pr-raise` | `#181B1F` |
| Hover, selected row | `--pr-raise-2` | `#20242A` |
| Lines between rows / separations / outlines | `--pr-line-soft` / `--pr-line` / `--pr-line-2` | `#16191D` / `#23272D` / `#333840` |
| Text / secondary / labels | `--pr-text` / `--pr-text-2` / `--pr-text-3` | `#E7E8EA` / `#A1A6AE` / `#6B717A` |
| **Light**: on, main action, playhead | `--pr-light` | `#F3F1EB` |
| Glyphs on the light | `--pr-on-light` | `#0B0C0E` |
| OK: record signal, audio running | `--pr-ok` | `oklch(0.80 0.15 155)` |
| Warning: weak signal, last 30 s | `--pr-warn` | `oklch(0.84 0.15 80)` |
| Alert: lost signal, dropout, recording, last 10 s | `--pr-alert` | `oklch(0.66 0.21 27)` |

**Light is the only accent.** A toggle that is on, the selected choice, the main action of a
zone and the playhead are in the light, with dark glyphs on it. Nothing else is bright.

### The music

Used for the music only.

- **Bands**: bass blue, mids orange, highs and voice white (`--pr-wave-low`, `--pr-wave-mid`,
  `--pr-wave-high`), as a DJ reads a waveform on rekordbox. The waveform draws them in three
  layers (Waveform, below).
- **Keys**: one hue per Camelot number, in the order of the wheel (`--pr-key-hue-1` to `-12`),
  so compatible keys have neighbouring colours. `.pr-key` makes minor keys deep and major keys
  pale. In the library, keys compatible with the reference deck are filled, the others
  outlined.
- **Tags**: the eight colours of hot cues and tracks, in the usual DJ order (`--pr-tag-red` to
  `--pr-tag-pink`). Colours imported from Serato or rekordbox are shown as they are.

Decks have **no colour**: A and B are told apart by their letter and their place.

## Type

| Use | Face | Size / weight |
|---|---|---|
| Screen and dialog titles | Instrument Sans, narrow (`--pr-narrow`) | 30 (dialogs 22) / 600 |
| Track titles | Instrument Sans | 15 / 600 |
| Interface | Instrument Sans | 13 / 400 |
| Labels (REMAINING, BPM, KEY) | Instrument Sans, capitals, 0.09 em | 10.5 / 600 |
| Remaining time | Martian Mono (`--pr-mono-width`) | 27 / 500 |
| BPM, key | Martian Mono | 20 / 500 |
| Table numbers | Martian Mono | 12 / 400 |

**Every number that changes is in Martian Mono** (`.pr-num`): with fixed widths, a running time
never shakes its line. Two weights only, 400 and 600; 500 is for the mono numbers. Never under
10.5 px.

## Buttons

Three heights, one per use. Two buttons side by side always share one.

| Size | Height | Use |
|---|---|---|
| `.pr-btn--lg` | 40 | What is touched while mixing: pads, loops, beat jumps, loading |
| (default) | 32 | Everything else |
| `.pr-btn--sm` | 24 | Dialogs and toolbars only |

| Variant | Use |
|---|---|
| `.pr-btn--light` | The main action of a zone: one per zone |
| (default, outlined) | Every other action |
| `.pr-btn--ghost` | Title bar, cancel, minor actions |
| `.pr-btn--danger` | Deleting |
| `.pr-btn--rec` | Recording; red with `.is-on` while it records |
| `.pr-btn--icon` | A square symbol button: always an `aria-label` |
| `.pr-reach` (`--y`) | On a touch screen, a key smaller than a finger: it answers 44 px around its middle (`--y`: above and below only), looking the same |

A toggle is a button with `.is-on` when on. Radius 3 px, no shadow, no glow.

## Controls

| Class | Use |
|---|---|
| `.pr-seg` (`--lg`) | One choice among a few: INT / REL / ABS, A / B. Buttons `role="radio"` with `aria-checked`. |
| `.pr-switch` | A setting on or off: `<button role="switch" aria-checked>` with a `<span>`. |
| `.pr-check` | A box in a list of options. |
| `.pr-input`, `.pr-select`, `.pr-field` | Fields: 32 high, label above, help below. Native `<select>`. |
| `app-fader` | Tempo, volumes, crossfader: a thin track filled from its start or from a centre detent, a cap with a line of light. Drag (Shift: fine), click the track, scroll, arrow keys, double-click to reset. The tempo is a `slot`: a bed as high as the keys beside it, marked on both edges, lit from the middle to its cap. |
| `app-knob` | Trim, EQ, filter, effects, headphones, stem levels: a cap with a line of light in a ring filled with the value, a detent when bipolar. Its label shows the value (dB, %) while touched. A stem's label mutes it at its level (`dimmed`), and blinks while the change waits for the bar. |
| `.pr-group` > `.pr-card` > `.pr-row` | Settings: a row per setting, its name and a line of help on the left, its control on the right. A row pointed out from the palette lights up once (`.is-pointed`). |
| `.pr-pad` (`--set`, `.is-hot`) | Hot cues and samples: empty dashed, set with its tag (`--tag`), in the light while held. |
| `.pr-dialog` in `.pr-backdrop` | Dialogs: head, scrolling body, foot with the actions. The only shadow of the app. |
| `.pr-table` | Rows on a grid (`--pr-cols`): `.is-selected`, `.is-played` (dimmed, never hidden). |
| `.pr-tooltip` | Tooltips: they name the keyboard shortcut of the control. |

## Readouts and indicators

- **Per deck, three readouts read from afar**: remaining time (27), BPM and key (20). Under each,
  a small line: elapsed and length, original BPM and pitch, key name.
- **Remaining time** (`.pr-readout`): `--warn` for the last 30 seconds, `--alert` and blinking
  at 1 Hz for the last 10. The only blinking of the app.
- **Record signal** (`.pr-sig`): full green when fine, hollow amber when weak, hollow red when
  lost. At the end of the record the deck goes to INT by itself, in the light, until it is handed
  back.
- **Audio health** (`.pr-chip`): driver, latency, dropouts; `--warn` from the first dropout.
- **Level meter** (`.pr-meter`): 24 segments, grey to −6 dB, amber to 0, red beyond.
- **Pitch → A** in the library: the pitch to set on the turntable to match a track to the
  reference deck. Dimmed beyond ±8 %, the travel of a turntable pitch fader.

## Waveform

- **One envelope in three nested silhouettes**: the backend gives each slice a height and the
  balance of its bands as a colour (the low band lights the red, the mid the green, the high the
  blue, scaled to the strongest). The screen works each band's level back from them (the
  loudness counts the low band twice and grows as the amplitude to the power 0.6) and draws it
  as a filled shape mirrored about the centre line: the bass in blue behind, the widest body;
  the mids in orange inside it; the highs and the voice in white at the core, the sharpest.
  The three are opaque, never blended, so no grey mixes where they overlap. Each band's
  envelope is smoothed over a few pixels (the bass the most, the highs the least, so that the
  transients stay sharp; more where a slice spans several pixels): one continuous outline,
  no gap between columns, no spike of a pixel. Tiles of the scrolling view overlap their
  smoothing, so no seam shows between them.
- **Its height is loudness, against the track's own**, not the peak, which a limiter holds at
  the ceiling all along a loud master. Each slice's level is the energy of its bands (the low
  band averaged over 47 ms, two periods of a kick's fundamental, and counted twice: the kick
  and the bass carry the groove), to the power 0.6 as loudness grows. Once per track, the
  median slice with sound is set at 35 % of the height and the loudest 0.5 % at the top, the
  rest in proportion: a dynamic house track keeps its shape, a wall of schranz unfolds into its
  kicks.
  In the scrolling view the top is 88 % of the half height: the room left at the top and the
  bottom holds the beat grid's ticks and markers.
- **What has played** (left of the playhead) at 45 % opacity.
- **Edge fade**: the scrolling view dissolves into the background over its outer 6 % of the
  width at both ends (64 px at most), a mask on the canvas; the middle, the playhead included,
  stays crisp. It does not touch the overview.
- **The playhead** is a 2 px line of the light, dispersed on its edges: 1 px of `--pr-wave-low`
  on the left, 1 px of `--pr-wave-high` on the right.
- **Beat grid**, as on a CDJ's screen, over the waveform along the track only, read at a glance on
  a small screen too. On each beat a ¾ px tick (a device pixel at least) of `--pr-text` at 80 % at
  the top and the bottom edges, joined by a line half as wide at 25 %; on the first beat of each
  bar a line as wide as the ticks, of the bar colour (`--pr-alert`), at 75 % across the whole
  height, with a small triangle pointing in from the top and the bottom edges. **Beat grid
  lines**, in the settings, has them fainter (**Thin**), or the ticks and the bars twice as wide
  and brighter (**Thick**), for a small screen.
- **Hot cues**: a line and a numbered flag in the cue's tag colour, as on its pad; the main
  cue in the light, flagged C. **Loop**: a band of `--pr-light-veil` between two lines in the
  light; a stored loop as two `--pr-text-3` lines.
- **Overview**: the whole track in the same three silhouettes, each column the blend of its
  slices' highest and their mean, scaled so that the loud parts (the 99.5th percentile of the
  columns) fill the lane's height, centred, so the parts of the track read by their loudness; played part dimmed, cues as ticks, position in the light. A library
  row shows the same, small, for any analysed track: heard in the headphones or loaded, it is
  already known.
- **Phase strip** after the first deck: the beats of A at the top and of B at the bottom
  (with four decks, of the first two that play), around the playheads, with the offset in
  milliseconds. Matched, they meet. While both play, `--pr-warn` tells when the second will
  be a sixteenth off the first's beat.

## Logo

A prism of frosted glass: two faces carry the white light, the third is the spectrum, from the
red at the apex to the violet that the base shows through. The glass is lit from its corner
and catches the light on its edges.

- `logo.svg` on its own, from 64 px; the app icon puts it on a dark rounded tile
  (`apps/prisme-desktop/icons`, rendered from it at 1024 by `tauri icon`).
- `logo-mark.svg` under 64 px: the title bar draws it at 22 px beside the name, in Instrument
  Sans 600 narrow, lower case.
- On the dark backgrounds of the app only. The logo is the one place for glow and gradients.

## Layout

One layout and two states of it, switched by the DECKS / LIBRARY key of the title bar
(`general.library`). The screen is for looking, the controller plays: nothing is laid out that
a hand does better elsewhere.

- Title bar 36: logo, the audio device and the master meter (dropouts show from the first one),
  the DECKS / LIBRARY switch, the command palette, Rec, Assign and Settings (the turntables,
  MIDI and shortcuts are pages of the settings).
- **Decks**:
  - the waves across the window: the zoom of A, the zoom of B against it so that their beats are
    lined up by eye; the line under them drags them all lower or higher, the console as it is and
    the library taking the rest;
  - under them each deck's panel, A on the left and B on the right, with the little mixer
    between them (the level of each deck, and where the crossfader stands): the record turning
    with the track's cover and a ring for how much has played, the title, the remaining time,
    BPM and key, the whole track with the keys of its stems beside it, CUE / PLAY / SYNC and a
    strip of the track's eight first hot cues. On a record
    the three keys give way to INT / REL / ABS;
  - the library below.
- **Library**: each deck is one line (whether it plays, its title, its whole track, remaining,
  BPM, key) and the list takes the rest, with more columns (album, genre, year, plays, stems)
  and the waveform of each track.
- What is not on the screen: EQ, filter, pads, loops, effects, stems. A setting moved on a
  controller shows over the waves a moment; the deck's menu (right-click on its panel) holds
  what is done now and then; the command palette (Ctrl + K) reaches the rest.
- **Four decks** (a setting): the four waves stacked, the decks in two lower rows around a mixer
  of four channels (C A | B D). Each whole track is on its own deck, as with two decks: over and
  under the waves, they were read for those of the zooms beside them. A small window shows the
  controls of two at a time, the layer A B or C D, which follows a track loaded on the other
  layer; its keys are in the mixer, or between the decks where the mixer is put away. On an interface for two decks, C is layered over
  A and D over B: they share the outputs and the turntable, which the deck put on REL or ABS
  takes.
- The library: sidebar (230), a toolbar (search, the list or the whole library, the reference
  deck, what is done to the library as a whole behind one key) and the track table. A row has
  its preview key (the headphones' ▶) at its left; a double click loads it on the free deck.
- **Settings**: one window, a sidebar of pages with a search over every setting. Most
  settings apply at once; those that restart the audio or the interface wait in a bar with
  Apply, and the window does not close over them.
- **Command palette** (Ctrl + K, Ctrl + Shift + P): actions with their keys, settings, crates
  and tracks of the whole library; Enter runs, Alt + A / Alt + B loads a track on a deck.
- **External mixer first**: the little mixer shows the level sent to each deck's outputs; what
  the software mixer sets (trim, EQ, filter, volumes, effects) is on the controller.
- The window is 1280 × 640 at least (a 1080p laptop at 150 %).
- Spacing on a base of 4: 4, 8, 12, 16, 24, 32, 48.

## Reading a dense screen

A screen can hold many controls and stay clear (rekordbox's does) if it follows these rules. A new
control is placed by them before it is drawn.

1. **Bands, and one focus.** A deck is three bands read top to bottom: who it is, what is in it,
   how it is played. One object draws the eye in each deck: the platter, with its BPM.
   Its ring is 2.6 % of its width, 2 px at least.
2. **A button looks like what it does.** Filled when on, outlined when off; in the colour of
   its family for what is hit (CUE, PLAY), white for what is switched (Q, MT, SLIP), a line for
   a pad. The keys beside the platter stand on the rows of the pads, all of one shape. Never a
   bare word in grey.
3. **One colour per family**, the same everywhere: cue (yellow), play (green), a hue per stem, the
   colour of each hot cue. Meaning is read before the text.
4. **A pad says what it does:** a named line with its value (`ECHO 1/2`), never a numbered
   square.
5. **The same deck twice.** Both decks have the same layout, not mirrored: what is learnt on one
   holds for the other.
6. **A strict grid and few sizes:** one height for a key (22), one for a pad row (28), one platter,
   two type sizes in a band (10 to 11 px for labels, 13 to 14 for names, mono for numbers).

## Ergonomic rules

1. **A on the left or at the top, B on the right or at the bottom**, everywhere, dialogs of the
   turntables and of MIDI included.
2. **External mixer first**: the screen belongs to the waveforms and the library.
3. **Remaining time at least 27 px**, BPM and key at least 20: the numbers looked for between
   two gestures.
4. **Every live number in mono**: time, BPM, pitch, latency. Nothing shakes while playing.
5. **No interface animation during playback.** Openings in 120 ms at most (`--pr-fast`). Only the
   last 10 seconds of a track blink. A load is seen on its deck: the waveform there drains, the
   new one fills, in 400 ms.
6. **An alert changes colour and shape** (hollow signal, amber then red time, dropout chip):
   seen in peripheral vision and without telling colours apart.
7. **The keyboard does everything.** Every control has a shortcut, named in its tooltip. The
   search answers Ctrl F and understands `124-128` and `5A`.
8. **What has been played fades**: tracks played tonight are dimmed in the library, never
   hidden.

## Never

Glows and neon. Gradients (the logo aside). Shadows, except under dialogs. Pure white, pure black. Colour as
decoration. A colour per deck. Emoji. Text under 10.5 px. Weight 700.

## Words

- English is the key of every text, French is in `core/i18n/fr.ts`. In French the interface
  says *vous* and uses the imperative (« Appliquez », « Glissez-y des morceaux »).
- French numbers use the decimal comma (126,00 · +0,8 %); the remaining time takes a true
  minus sign (−2:15,7).
- Name things as a DJ does: deck, cue, crate (« bac »), pitch, key lock. No engine words in the
  interface (callback, buffer underrun): a dropout is a dropout.

## Reference screens

| Model | Matches |
|---|---|
| `reference/main-screen.html` | The Decks view: `app.html`, `shell/titlebar`, `features/decks`, `features/library` |
| `reference/main-screen-library.html` | The Library view |
| `reference/design-system.html` | Every class of `components.css` |

The pages are static: the waveforms are sketched from synthetic music (`reference/wave.js`)
and the tracks are made up.
