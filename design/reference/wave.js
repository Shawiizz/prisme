/* Fake waveforms for the mockups, drawn the way rekordbox's 3-band wave reads:
   bass in blue behind, the mids in orange over it, the highs and the voice in white at the core. */
(function () {
  function rng(seed) {
    let s = seed >>> 0;
    return function () {
      s = (s * 1664525 + 1013904223) >>> 0;
      return s / 4294967296;
    };
  }

  const LOW = '#2f6bff';
  const MID = '#ff9d2e';
  const HIGH = '#ffffff';

  /* options: seed, bar (px), gap (px), amp (0..1), playhead (0..1 of width or null), markers [{at, colour, label}],
     played (0..1: dim before it), beats (px between beat lines), beatPhase */
  window.drawWave = function (canvas, o) {
    const dpr = 2;
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    const c = canvas.getContext('2d');
    c.scale(dpr, dpr);
    const bar = o.bar || 3;
    const gap = o.gap == null ? 1 : o.gap;
    const rnd = rng(o.seed || 1);
    const mid = h / 2;
    const beat = o.beats || 0;
    if (beat) {
      c.fillStyle = 'rgba(255,255,255,0.10)';
      for (let x = o.beatPhase || 0; x < w; x += beat) c.fillRect(Math.round(x), 0, 1, h);
    }
    const amp = (o.amp == null ? 0.92 : o.amp) * h;
    for (let x = 0, i = 0; x < w; x += bar + gap, i++) {
      const phase = (i % 16) / 16;
      const hit = phase < 0.12 ? 1 - phase / 0.12 : 0;
      const section = 0.58 + 0.42 * Math.sin((x / w) * 7.3 + (o.seed || 1));
      const low = Math.min(1, (0.5 + hit * 0.5 + rnd() * 0.08) * section);
      const midv = low * (0.5 + rnd() * 0.22);
      const high = midv * (0.35 + rnd() * 0.4 + (phase > 0.45 && phase < 0.55 ? 0.35 : 0));
      const layer = function (v, colour) {
        const bh = Math.max(1.5, v * amp);
        c.fillStyle = colour;
        c.fillRect(x, mid - bh / 2, bar, bh);
      };
      layer(low, LOW);
      layer(midv, MID);
      layer(Math.min(high, midv), HIGH);
    }
    if (o.played != null) {
      c.fillStyle = 'rgba(10,11,13,0.55)';
      c.fillRect(0, 0, Math.round(o.played * w), h);
    }
    (o.markers || []).forEach(function (m) {
      const x = Math.round(m.at * w);
      c.fillStyle = m.colour;
      c.fillRect(x, 0, 2, h);
      if (m.label) {
        c.fillRect(x, 0, 16, 14);
        c.fillStyle = '#0b0c0e';
        c.font = '700 10px sans-serif';
        c.fillText(m.label, x + 4, 11);
      }
    });
    if (o.playhead != null) {
      c.fillStyle = '#f3f1eb';
      c.fillRect(Math.round(o.playhead * w) - 1, 0, 2, h);
    }
  };

  /* Draws every canvas.wave from its data-* attributes. */
  window.drawAll = function (marks) {
    document.querySelectorAll('canvas.wave').forEach(function (c) {
      const d = c.dataset;
      drawWave(c, {
        seed: +d.seed, bar: +d.bar, gap: d.gap == null ? 1 : +d.gap, amp: d.amp ? +d.amp : undefined,
        beats: d.beats ? +d.beats : 0, beatPhase: d.beatphase ? +d.beatphase : 0,
        playhead: d.playhead != null ? +d.playhead : d.markers ? 0.5 : null,
        played: d.played != null ? +d.played : d.markers ? 0.5 : null,
        markers: d.markers && marks ? marks[d.markers] : [],
      });
    });
  };
})();
