# Layout proposals, second round (v2)

The first round (`../README.md`) kept every control on screen. Testers lost themselves in it, and found
rekordbox much clearer: too many buttons, too much shown by default, several display modes. These three start from
a blank page, with one layout and no modes. The controller plays; the screen shows.

Serve the repository folder and open them in a browser (they use the app's own tokens):

| File | Idea |
| --- | --- |
| `a-classique.html` | **Chosen** (now `reference/main-screen.html`). The rekordbox order, cut down: each deck's zoom wave with its whole-track wave under it, two decks and a slim mixer, the library below. Waves read like rekordbox's (bass blue, mids orange, highs and voice white). |
| `b-bibliotheque.html` (now `reference/main-screen-library.html`) | The other state of A's Decks / Library switch: each deck shrinks to one strip, the list takes the rest with more columns and a preview wave per row. |
| `c-colonnes.html` | The figures of each deck in a column beside the waves, as on turntables either side of a mixer. |

The chosen layout is the application's: `a-classique.html` and `b-bibliotheque.html` moved to
`../../reference/` (`main-screen.html` and `main-screen-library.html`), with the `mock.css`, `wave.js` and
`tracks.js` they share. `c-colonnes.html` stays here for the record.
