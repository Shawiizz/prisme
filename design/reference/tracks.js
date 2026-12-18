/* The demo library shared by the mockups. cols: which columns to show, in order. */
(function () {
  const T = [
    ['Afterglow Theory', 'Lumen Varga', 'Meridian EP', 'House', 124, '3B', '5:12', 4, '#5b6ad6', '#8f5bd6'],
    ['Blue Hour Drive', 'Arlo Penmarch', 'Blue Hour', 'House', 123, '12B', '4:48', 3, '#5bd67a', '#5bb0d6'],
    ['Copper Sun', 'The Halden Unit', 'Copper Sun', 'House', 124, '8A', '3:22', 5, '#d6945b', '#f5d547', 'B'],
    ['Chrome Daylight', 'Arlo Penmarch', 'Blue Hour', 'Tech House', 126, '12B', '6:01', 4, '#d6a05b', '#d65b5b', null, true],
    ['Echo Valley', 'Mira Solenne', 'Crossings', 'Deep House', 120, '12A', '5:33', 3, '#5b9fd6', '#5bd6c4'],
    ['Fold the Sky', 'Sable & Fenn', 'Tidal Lines', 'Melodic House', 122, '6B', '4:20', 4, '#d65b8f', '#d6945b'],
    ['Glass Meridian', 'Lumen Varga', 'Meridian EP', 'House', 124, '7A', '3:06', 5, '#8f5bd6', '#e86bd6', 'A'],
    ['Harbour Lights', 'Okko Brandt', 'Saltwater', 'House', 125, '12B', '5:55', 3, '#5b6ad6', '#5bb0d6'],
    ['Heatwave Protocol', 'Dessa Vire', 'Low Orbit', 'Techno', 129, '7A', '6:40', 4, '#d65b5b', '#d6a05b'],
    ['Low Orbit Club', 'Dessa Vire', 'Low Orbit', 'Techno', 128, '7A', '5:48', 2, '#8f5bd6', '#5b6ad6'],
    ['Marble Steps', 'The Halden Unit', 'Copper Sun', 'House', 124, '5B', '4:36', 4, '#d6c45b', '#a6e25c'],
    ['Midnight Arcade', 'Kaito Mereau', 'Lanterns', 'House', 124, '2A', '5:02', 5, '#5bd6a0', '#a6e25c'],
    ['Neon Cartography', 'Ives Calder', 'Maps', 'Techno', 130, '11A', '6:15', 3, '#5bd6c4', '#5b9fd6'],
    ['Night Ferry', 'Mira Solenne', 'Crossings', 'Deep House', 122, '6B', '5:21', 4, '#5b6ad6', '#8f5bd6'],
    ['Paper Lanterns', 'Kaito Mereau', 'Lanterns', 'Deep House', 120, '12B', '4:55', 3, '#d6c45b', '#d65b8f'],
    ['Prism Rain', 'Celeste Arnaud', 'Refraction', 'Melodic House', 123, '4B', '5:40', 5, '#d6945b', '#d65b8f'],
    ['Quiet Machines', 'Rhea Toulon', 'Quiet Machines', 'Minimal', 126, '12B', '6:22', 2, '#8a8f99', '#5b6ad6'],
    ['Red Line Static', 'Dessa Vire', 'Low Orbit', 'Techno', 131, '8A', '6:05', 3, '#d65b5b', '#8f5bd6'],
  ];

  /* the keys that go with the track on deck A (7A): its neighbours on the wheel and its relative */
  const GOES = ['7A', '6A', '8A', '7B'];

  const COLS = {
    title: ['Titre', 21],
    artist: ['Artiste', 14],
    album: ['Album', 12],
    genre: ['Genre', 10],
    bpm: ['BPM', 9, 'num'],
    key: ['Tonalité', 7],
    dur: ['Durée', 6, 'num'],
    rating: ['Note', 8],
    preview: ['Aperçu', 13],
  };

  function chip(k) {
    const n = parseInt(k, 10);
    const major = k.endsWith('B');
    const fill = GOES.includes(k);
    return `<span class="pr-key${major ? ' pr-key--maj' : ''}${fill ? ' pr-key--fill' : ''}" style="--h:var(--pr-key-hue-${n})">${k}</span>`;
  }

  window.renderLibrary = function (table, cols, rows) {
    const head = cols.map((c) => `<th${COLS[c][2] ? ' class="num"' : ''}>${COLS[c][0]}</th>`).join('');
    const group = cols.map((c) => `<col style="width:${COLS[c][1]}%">`).join('');
    const body = T.slice(0, rows)
      .map((t, i) => {
        const loaded = t[10];
        const cells = {
          title: `<td>${loaded ? `<span class="tag">${loaded}</span>` : `<span class="cv" style="--a:${t[8]};--b:${t[9]}"></span>`}${t[0]}</td>`,
          artist: `<td class="sec">${t[1].replace('&', '&amp;')}</td>`,
          album: `<td class="sec">${t[2]}</td>`,
          genre: `<td class="sec">${t[3]}</td>`,
          bpm: `<td class="num">${t[4].toFixed(2)}</td>`,
          key: `<td>${chip(t[5])}</td>`,
          dur: `<td class="num">${t[6]}</td>`,
          rating: `<td class="stars">${'★'.repeat(t[7])}<i>${'★'.repeat(5 - t[7])}</i></td>`,
          preview: `<td class="pvcell"><canvas class="pv" data-seed="${i + 20}"></canvas></td>`,
        };
        return `<tr class="${loaded ? 'loaded' : ''} ${t[11] ? 'sel' : ''}">${cols.map((c) => cells[c]).join('')}</tr>`;
      })
      .join('');
    table.innerHTML = `<colgroup>${group}</colgroup><thead><tr>${head}</tr></thead><tbody>${body}</tbody>`;
    table.querySelectorAll('canvas.pv').forEach((c) =>
      drawWave(c, { seed: +c.dataset.seed, bar: 1, gap: 0, amp: 0.9, played: null }),
    );
  };
})();
