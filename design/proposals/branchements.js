/* Branchements: the connections screen as a mockup. One graph of devices and cables; the
   scenarios are data. Drag a port to move a cable, a header to move a device, click a device,
   the table or a turntable for its settings. */
(() => {
  'use strict';
  const NS = 'http://www.w3.org/2000/svg';

  const ICONS = {
    controller:
      '<rect x="2" y="5" width="16" height="10" rx="1.5"/><circle cx="6.5" cy="10" r="2.2"/><circle cx="13.5" cy="10" r="2.2"/>',
    card: '<rect x="2" y="6" width="16" height="8" rx="1.5"/><path d="M5 10h2M9 10h2M13 10h2"/>',
    laptop:
      '<rect x="4" y="4" width="12" height="8" rx="1"/><path d="M2 15.5h16"/>',
    headphones:
      '<path d="M4 12v-1.5a6 6 0 0112 0V12"/><rect x="3" y="12" width="3.2" height="5" rx="1"/><rect x="13.8" y="12" width="3.2" height="5" rx="1"/>',
    record: '<circle cx="10" cy="10" r="7"/><circle cx="10" cy="10" r="2"/>',
    mic: '<rect x="7.5" y="2.5" width="5" height="9" rx="2.5"/><path d="M4.5 9.5a5.5 5.5 0 0011 0M10 15v3"/>',
    line: '<path d="M2 10h4M14 10h4"/><rect x="6" y="6" width="8" height="8" rx="1.5"/>',
    booth: '<rect x="5" y="2.5" width="10" height="15" rx="1.5"/><circle cx="10" cy="12.5" r="2.6"/><circle cx="10" cy="6" r="1"/>',
    plus: '<path d="M10 4v12M4 10h12"/>',
    back: '<path d="M12 4l-6 6 6 6"/>',
    close: '<path d="M5 5l10 10M15 5L5 15"/>',
    more: '<circle cx="4.5" cy="10" r="1"/><circle cx="10" cy="10" r="1"/><circle cx="15.5" cy="10" r="1"/>',
  };
  const icon = (name) => `<span class="ico"><svg viewBox="0 0 20 20" aria-hidden="true">${ICONS[name]}</svg></span>`;

  /* what each port of Prisme is, and the colour of its cable */
  const OUT = {
    master: { label: 'Master', wire: 'var(--pr-light)' },
    cue: { label: 'Casque', wire: 'var(--pr-cue)' },
    booth: { label: 'Cabine', wire: 'var(--pr-text-2)' },
    deckA: { label: 'Deck A', wire: 'var(--pr-text-2)' },
    deckB: { label: 'Deck B', wire: 'var(--pr-text-2)' },
  };
  const IN = {
    deckA: { label: 'Platine A', wire: 'var(--pr-ok)', record: true },
    deckB: { label: 'Platine B', wire: 'var(--pr-ok)', record: true },
    mic: { label: 'Micro', wire: 'var(--pr-text-2)' },
    aux: { label: 'Ligne aux', wire: 'var(--pr-text-2)' },
  };
  const CONTROL_WIRE = 'var(--pr-text-3)';

  /* the scenarios */
  const SCENARIOS = {
    flx4: {
      mix: 'prisme',
      dvs: false,
      extras: [],
      devices: [
        {
          id: 'flx4',
          icon: 'controller',
          name: 'DDJ-FLX4',
          sub: 'Contrôleur et carte son · USB',
          play: [
            { n: '1-2', hint: 'principale' },
            { n: '3-4', hint: 'casque' },
          ],
          control: 'MIDI',
          present: true,
          pos: { desktop: [958, 158], phone: [584, 22] },
        },
      ],
      links: [
        ['out:master', 'flx4:play:1-2'],
        ['out:cue', 'flx4:play:3-4'],
      ],
      pos: { desktop: [420, 150], phone: [28, 14] },
      health: 'AAudio · 4,0 ms · aucun craquement',
    },
    vinyl: {
      mix: 'external',
      dvs: true,
      extras: [],
      devices: [
        {
          id: 'umc-in',
          group: 'umc',
          icon: 'card',
          name: 'UMC404HD',
          sub: 'Carte son · entrées',
          cap: [{ n: '1-2' }, { n: '3-4' }],
          present: true,
          pos: { desktop: [42, 158], phone: [0, 0] },
          side: 'left',
        },
        {
          id: 'umc-out',
          group: 'umc',
          icon: 'card',
          name: 'UMC404HD',
          sub: 'Carte son · sorties',
          play: [{ n: '1-2' }, { n: '3-4' }],
          present: true,
          pos: { desktop: [958, 158], phone: [0, 0] },
        },
        {
          id: 'flx4',
          icon: 'controller',
          name: 'DDJ-FLX4',
          sub: 'Contrôleur et carte son · débranchée',
          play: [
            { n: '1-2', hint: 'principale' },
            { n: '3-4', hint: 'casque' },
          ],
          control: 'MIDI',
          present: false,
          remembered: true,
          pos: { desktop: [958, 450], phone: [0, 0] },
        },
      ],
      links: [
        ['umc-in:cap:1-2', 'in:deckA'],
        ['umc-in:cap:3-4', 'in:deckB'],
        ['out:deckA', 'umc-out:play:1-2'],
        ['out:deckB', 'umc-out:play:3-4'],
      ],
      pos: { desktop: [420, 150], phone: [0, 0] },
      health: 'ASIO · 5,3 ms · aucun craquement',
    },
    solo: {
      mix: 'prisme',
      dvs: false,
      extras: [],
      devices: [
        {
          id: 'laptop',
          icon: 'laptop',
          name: 'Haut-parleurs',
          sub: 'Ordinateur · sortie par défaut',
          play: [{ n: '1-2' }],
          present: true,
          pos: { desktop: [958, 158], phone: [584, 22] },
        },
      ],
      links: [['out:master', 'laptop:play:1-2']],
      pos: { desktop: [420, 150], phone: [28, 14] },
      health: 'WASAPI · 12,0 ms · aucun craquement',
    },
  };

  const FLX4_PLUGGED = {
    title: 'DDJ-FLX4 branchée',
    text: 'Master sur ses sorties 1-2, casque sur 3-4. Ses faders pilotent la table de Prisme.',
  };

  const ADDABLE = [
    { id: 'booth', icon: 'booth', name: 'Cabine', note: 'sortie' },
    { id: 'mic', icon: 'mic', name: 'Micro', note: 'entrée' },
    { id: 'aux', icon: 'line', name: 'Ligne aux', note: 'entrée' },
    { id: 'sim', icon: 'record', name: 'Platine simulée', note: 'pour essayer' },
  ];

  const kindOf = (key) =>
    key.startsWith('out:') ? 'out' : key.startsWith('in:') ? 'in' : key.split(':')[1] ?? 'ctl';
  const isPrismePort = (key) => key.startsWith('out:') || key.startsWith('in:');
  const FIT = { out: 'play', play: 'out', in: 'cap', cap: 'in' };

  class Graph {
    constructor(root, { layout, scenario, drawer, toasts, menu, onStatus }) {
      this.root = root;
      this.layout = layout;
      this.drawer = drawer;
      this.toasts = toasts;
      this.menu = menu;
      this.onStatus = onStatus;
      this.svg = document.createElementNS(NS, 'svg');
      this.svg.setAttribute('class', 'cables');
      this.held = document.createElementNS(NS, 'svg');
      this.held.setAttribute('class', 'cables-drag');
      this.nodes = document.createElement('div');
      root.append(this.svg, this.nodes, this.held);
      root.addEventListener('pointerdown', (e) => this.down(e));
      this.load(scenario);
      this.live();
    }

    load(name, entering = false) {
      this.s = structuredClone(SCENARIOS[name]);
      this.s.name = name;
      this.s.sim = false;
      this.s.links = this.s.links.map(([a, b]) => ({ a, b }));
      this.render(entering);
      this.closeDrawer();
    }

    /* ----- the ports Prisme shows ----- */
    outs() {
      const base = this.s.mix === 'prisme' ? ['master', 'cue'] : ['deckA', 'deckB'];
      return this.s.extras.includes('booth') ? [...base, 'booth'] : base;
    }
    ins() {
      const decks = this.s.dvs || this.s.sim ? ['deckA', 'deckB'] : [];
      return [...decks, ...this.s.extras.filter((x) => x === 'mic' || x === 'aux')];
    }
    linkOf(key) {
      return this.s.links.find((l) => l.a === key || l.b === key);
    }
    present(key) {
      if (isPrismePort(key)) return true;
      const d = this.s.devices.find((d) => d.id === key.split(':')[0]);
      return !d || d.present;
    }

    /* ----- markup ----- */
    render(entering = false) {
      const s = this.s;
      const devices = [...s.devices];
      if (s.sim) {
        devices.push({
          id: 'sim',
          icon: 'record',
          name: 'Platine simulée',
          sub: 'Pour essayer, sans platine',
          cap: [{ n: 'A' }],
          present: true,
          side: 'left',
          pos: { desktop: [42, 158], phone: [0, 0] },
        });
      }
      this.devices = devices;
      this.nodes.innerHTML = '';
      this.nodes.append(this.prismeEl(entering));
      devices.forEach((d, i) => this.nodes.append(this.deviceEl(d, entering, i)));
      if (this.layout === 'desktop' && !this.ins().length) {
        const drop = document.createElement('button');
        drop.className = 'drop';
        drop.dataset.menu = '';
        drop.style.left = '42px';
        drop.style.top = '158px';
        drop.innerHTML = `${icon('plus')}<b>Ajouter une entrée</b><small>Platines, micro, ligne aux</small>`;
        this.nodes.append(drop);
      }
      this.root.querySelectorAll('.pr-meter').forEach((m) => {
        m.innerHTML = '<i></i>'.repeat(m.classList.contains('pr-meter--vertical') ? 10 : 14);
      });
      this.status();
      requestAnimationFrame(() => this.draw(entering));
    }

    slotState(key) {
      if (key === 'ctl' || key.endsWith(':ctl')) {
        const owner = key === 'ctl' ? null : this.devices.find((d) => d.id === key.split(':')[0]);
        const present = owner ? owner.present : true;
        return { linked: present, wire: CONTROL_WIRE, broken: !present };
      }
      const l = this.linkOf(key);
      const wire = isPrismePort(key) ? this.wireOf(key) : l ? this.wireOf(l.a === key ? l.b : l.a) : '';
      const broken = l && !this.present(l.a === key ? l.b : l.a) || (l && !this.present(key));
      return { linked: !!l, wire, broken: !!broken };
    }
    wireOf(key) {
      if (key.startsWith('out:')) return OUT[key.slice(4)].wire;
      if (key.startsWith('in:')) return IN[key.slice(3)].wire;
      return CONTROL_WIRE;
    }
    busName(key) {
      const l = this.linkOf(key);
      const p = l && (isPrismePort(l.a) ? l.a : isPrismePort(l.b) ? l.b : null);
      if (!p) return '';
      return p.startsWith('out:') ? OUT[p.slice(4)].label : IN[p.slice(3)].label;
    }

    slot(key, side, html, extra = '') {
      const st = this.slotState(key);
      const cls = ['slot', side === 'right' ? 'slot--right' : 'slot--left', st.linked ? 'is-linked' : '', st.broken ? 'is-broken' : '', extra]
        .filter(Boolean)
        .join(' ');
      const style = st.wire ? ` style="--wire:${st.wire}"` : '';
      return `<div class="${cls}" data-port="${key}" data-kind="${kindOf(key)}"${style}><button class="port" aria-label="${key}"><i class="dot"></i></button>${html}</div>`;
    }

    prismeEl(entering) {
      const s = this.s;
      const el = document.createElement('div');
      el.className = `node prisme${this.ins().length ? '' : ' no-ins'}`;
      el.dataset.id = 'prisme';
      el.style.left = `${(s.pos?.[this.layout] ?? [440, 62])[0]}px`;
      el.style.top = `${(s.pos?.[this.layout] ?? [440, 62])[1]}px`;
      const outs = this.outs()
        .map((k) => {
          const st = this.slotState(`out:${k}`);
          const tag = st.linked ? '' : '<span class="bus pr-label">libre</span>';
          const meter = st.linked && !st.broken ? '<div class="pr-meter" data-level="' + (k === 'cue' ? 'cue' : 'main') + '"></div>' : '';
          return this.slot(`out:${k}`, 'right', `<span class="pt">${OUT[k].label}</span>${tag}${meter}`);
        })
        .join('');
      const ins = this.ins()
        .map((k) => {
          const st = this.slotState(`in:${k}`);
          const sig = st.linked ? `<span class="pr-sig ${st.broken ? 'pr-sig--none' : 'pr-sig--ok'}" title="Signal du disque"></span>` : '';
          const rec = `<span class="pt"${IN[k].record ? ` data-open="${k}"` : ''}>${IN[k].label}</span>`;
          return this.slot(`in:${k}`, 'left', `${rec}${sig}`, 'is-turntable');
        })
        .join('');
      const ctl = this.devices.filter((d) => d.control && d.present);
      const ctlSlot = ctl.length
        ? `<div class="divider"><span class="pr-label">Contrôle</span></div>${this.slot('ctl', 'right', '<span class="pt">Contrôleurs</span>', 'is-fixed').replace('class="port"', 'class="port" data-fixed')}`
        : '';
      const core =
        s.mix === 'prisme'
          ? `<div class="strips"><div class="strip"><span class="pr-tile pr-tile--outline">A</span><div class="pr-meter pr-meter--vertical" data-level="deck"></div></div><div class="strip"><span class="pr-tile pr-tile--outline">B</span><div class="pr-meter pr-meter--vertical" data-level="deck2"></div></div><div class="xfade"><i></i></div></div><span class="pr-label">Table Prisme</span>`
          : `<div class="lanes"><div class="lane"><span class="pr-tile pr-tile--outline">A</span><i></i></div><div class="lane"><span class="pr-tile pr-tile--outline">B</span><i></i></div></div><span class="pr-label">Table externe</span>`;
      el.innerHTML = `
        <header class="node__head" data-drag>
          <img src="../logo-mark.svg" alt="" />
          <div class="titles"><b>Prisme</b></div>
          <span class="pr-label">Table</span>
          <div class="pr-seg" role="radiogroup" data-mix>
            <button role="radio" aria-checked="${s.mix === 'prisme'}" data-v="prisme">Prisme</button><button role="radio" aria-checked="${s.mix === 'external'}" data-v="external">Externe</button>
          </div>
        </header>
        <div class="body">
          <div class="ins">${ins}</div>
          <div class="core" data-open="table">${core}</div>
          <div class="outs">${outs}${ctlSlot}</div>
        </div>`;
      if (entering) el.classList.remove('is-entering');
      return el;
    }

    deviceEl(d, entering, index) {
      const el = document.createElement('div');
      el.className = `node device${d.present ? '' : ' is-ghost'}${entering && d.id !== 'laptop' ? ' is-entering' : ''}`;
      el.dataset.id = d.id;
      const [x, y] = d.pos[this.layout];
      el.style.left = `${x}px`;
      el.style.top = `${y}px`;
      if (entering) el.style.setProperty('--delay', `${index * 80}ms`);
      const side = d.side === 'left' ? 'right' : 'left';
      const play = (d.play ?? [])
        .map((p) => {
          const key = `${d.id}:play:${p.n}`;
          const bus = this.busName(key);
          const linked = !!this.linkOf(key);
          const tag = bus ? `<span class="bus pr-label">${bus}</span>` : '';
          const meter = linked && d.present ? `<div class="pr-meter" data-level="${bus === 'Casque' ? 'cue' : 'main'}"></div>` : '';
          return this.slot(key, 'left', `<span class="pt">Sorties <b class="pr-num">${p.n}</b>${p.hint ? `<span class="role">${p.hint}</span>` : ''}</span>${tag}${meter}`);
        })
        .join('');
      const cap = (d.cap ?? [])
        .map((p) => {
          const key = `${d.id}:cap:${p.n}`;
          const bus = this.busName(key);
          const tag = bus ? `<span class="bus pr-label">${bus}</span>` : '';
          return this.slot(key, 'right', `<span class="pt">${d.id === 'sim' ? 'Disque' : 'Entrées'} <b class="pr-num">${p.n}</b></span>${tag}`);
        })
        .join('');
      const control = d.control
        ? `<div class="sect"><span class="pr-label">Contrôle</span>${this.slot(`${d.id}:ctl`, 'left', `<span class="pt">${d.control}</span><span class="pr-sig ${d.present ? 'pr-sig--ok' : 'pr-sig--none'}"></span>`).replace('class="port"', 'class="port" data-fixed')}<div class="opt">Ses faders pilotent la table<button class="pr-switch" role="switch" aria-checked="true" aria-label="Ses faders pilotent la table"><span></span></button></div></div>`
        : '';
      const compact = !d.present && d.remembered;
      const status = d.present ? '<span class="pr-sig pr-sig--ok" title="Prête"></span>' : '';
      const firstOfGroup = this.devices.find((o) => (o.group ?? o.id) === (d.group ?? d.id)) === d;
      const foot = d.present || !firstOfGroup
        ? ''
        : `<div class="node__foot"><button class="pr-btn pr-btn--sm" data-forget="${d.id}">Oublier</button></div>`;
      el.innerHTML = `
        <header class="node__head" data-drag data-open="${d.group ?? d.id}">
          ${icon(d.icon)}
          <div class="titles"><b>${d.name}</b><small>${d.sub}</small></div>
          ${status}
        </header>
        ${compact ? '' : play + cap + control}${foot}`;
      el.dataset.side = side;
      return el;
    }

    /* ----- cables ----- */
    centre(key) {
      const dot = this.root.querySelector(`[data-port="${key}"] .dot`);
      if (!dot) return null;
      const r = dot.getBoundingClientRect();
      const rr = this.root.getBoundingClientRect();
      const k = rr.width / this.root.offsetWidth;
      return [(r.left + r.width / 2 - rr.left) / k, (r.top + r.height / 2 - rr.top) / k];
    }
    path([x1, y1], [x2, y2]) {
      const dx = Math.max(56, Math.abs(x2 - x1) * 0.45);
      return `M${x1} ${y1} C${x1 + dx} ${y1} ${x2 - dx} ${y2} ${x2} ${y2}`;
    }
    draw(entering = false) {
      this.svg.innerHTML = '';
      const links = [...this.s.links];
      for (const d of this.devices) if (d.control && d.present) links.push({ a: 'ctl', b: `${d.id}:ctl`, control: true });
      links.forEach((l, i) => {
        const a = this.centre(l.a);
        const b = this.centre(l.b);
        if (!a || !b) return;
        const [from, to] = a[0] <= b[0] ? [a, b] : [b, a];
        const p = document.createElementNS(NS, 'path');
        const prisme = isPrismePort(l.a) ? l.a : isPrismePort(l.b) ? l.b : null;
        const broken = !l.control && (!this.present(l.a) || !this.present(l.b));
        p.setAttribute('d', this.path(from, to));
        p.setAttribute('class', `cable${l.control ? ' is-control' : ''}${broken ? ' is-broken' : ''}`);
        p.style.setProperty('--wire', l.control ? CONTROL_WIRE : this.wireOf(prisme));
        this.svg.append(p);
        if (entering && !l.control) {
          p.style.setProperty('--len', `${p.getTotalLength()}`);
          p.style.setProperty('--delay', `${260 + i * 140}ms`);
          p.classList.add('is-drawn');
        }
      });
    }

    /* ----- gestures ----- */
    scale() {
      return this.root.getBoundingClientRect().width / this.root.offsetWidth;
    }
    point(e) {
      const rr = this.root.getBoundingClientRect();
      const k = this.scale();
      return [(e.clientX - rr.left) / k, (e.clientY - rr.top) / k];
    }
    down(e) {
      if (e.button !== 0) return;
      const port = e.target.closest('.port');
      if (port && !port.hasAttribute('data-fixed')) return this.pullCable(port, e);
      const head = e.target.closest('[data-drag]');
      if (head && !e.target.closest('button')) return this.moveNode(head.closest('.node'), e);
    }
    pullCable(portEl, e) {
      e.preventDefault();
      const slot = portEl.closest('.slot');
      let key = slot.dataset.port;
      if (!this.present(key)) return;
      const link = this.linkOf(key);
      let displaced = null;
      if (link) {
        displaced = link;
        this.s.links = this.s.links.filter((l) => l !== link);
        key = link.a === key ? link.b : link.a;
        this.drawNow();
      }
      const anchorKind = kindOf(key);
      const fit = FIT[anchorKind];
      const targets = [...this.root.querySelectorAll('.slot')].filter(
        (el) => el.dataset.kind === fit && this.present(el.dataset.port) && !el.querySelector('[data-fixed]'),
      );
      targets.forEach((t) => t.classList.add('is-target'));
      this.root.classList.add('is-dragging');
      const from = this.centre(key);
      const wire = this.wireOf(isPrismePort(key) ? key : displaced ? (isPrismePort(displaced.a) ? displaced.a : displaced.b) : key);
      const p = document.createElementNS(NS, 'path');
      p.setAttribute('class', 'cable is-held');
      p.style.setProperty('--wire', wire);
      this.held.append(p);
      let over = null;
      const move = (ev) => {
        const pt = this.point(ev);
        const hit = document.elementFromPoint(ev.clientX, ev.clientY)?.closest('.slot.is-target');
        if (over !== hit) {
          over?.classList.remove('is-hover');
          hit?.classList.add('is-hover');
          over = hit;
        }
        const end = over ? this.centre(over.dataset.port) : pt;
        const [a, b] = from[0] <= end[0] ? [from, end] : [end, from];
        p.setAttribute('d', this.path(a, b));
      };
      const up = () => {
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', up);
        targets.forEach((t) => t.classList.remove('is-target', 'is-hover'));
        this.root.classList.remove('is-dragging');
        p.remove();
        if (over) this.connect(key, over.dataset.port);
        else if (displaced) {
          this.render();
          const bus = this.busName2(displaced);
          this.toast(`<b>${bus}</b> débranché`, 'Annuler', () => {
            this.s.links.push(displaced);
            this.render();
          });
        }
      };
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up);
      move(e);
    }
    busName2(l) {
      const p = isPrismePort(l.a) ? l.a : l.b;
      return p.startsWith('out:') ? OUT[p.slice(4)].label : IN[p.slice(3)].label;
    }
    drawNow() {
      this.draw();
    }
    connect(a, b) {
      const [prisme, dev] = isPrismePort(a) ? [a, b] : [b, a];
      const before = this.s.links.map((l) => ({ ...l }));
      const taken = this.s.links.filter((l) => l.a === dev || l.b === dev || l.a === prisme || l.b === prisme);
      this.s.links = this.s.links.filter((l) => !taken.includes(l));
      this.s.links.push({ a: prisme, b: dev });
      const bumped = taken.map((l) => (isPrismePort(l.a) ? l.a : l.b)).filter((p) => p !== prisme);
      this.render();
      if (bumped.length) {
        const label = bumped.map((p) => (p.startsWith('out:') ? OUT[p.slice(4)].label : IN[p.slice(3)].label)).join(', ');
        this.toast(`<b>${label}</b> n’a plus de sortie<span>Sa paire vient d’être prise par ${this.busName2({ a: prisme, b: dev })}.</span>`, 'Annuler', () => {
          this.s.links = before;
          this.render();
        });
      }
    }
    moveNode(node, e) {
      const start = this.point(e);
      const [x0, y0] = [node.offsetLeft, node.offsetTop];
      let moved = false;
      const move = (ev) => {
        const [x, y] = this.point(ev);
        if (!moved && Math.hypot(x - start[0], y - start[1]) < 4) return;
        moved = true;
        node.classList.add('is-moving');
        node.style.left = `${Math.max(0, x0 + x - start[0])}px`;
        node.style.top = `${Math.max(0, y0 + y - start[1])}px`;
        this.draw();
      };
      const up = () => {
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', up);
        node.classList.remove('is-moving');
        const d = this.s.devices.find((d) => d.id === node.dataset.id);
        const pos = [node.offsetLeft, node.offsetTop];
        if (d) d.pos[this.layout] = pos;
        else if (node.dataset.id === 'prisme') (this.s.pos ??= {})[this.layout] = pos;
        if (moved) {
          this.suppress = true;
          setTimeout(() => (this.suppress = false));
        }
      };
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up);
    }

    /* ----- changes ----- */
    setMix(mix) {
      if (this.s.mix === mix) return;
      this.s.mix = mix;
      const pairs = [];
      for (const d of this.devices) if (d.present && d.play) for (const p of d.play) pairs.push(`${d.id}:play:${p.n}`);
      this.s.links = this.s.links.filter((l) => !l.a.startsWith('out:'));
      const outs = this.outs();
      outs.slice(0, pairs.length).forEach((o, i) => this.s.links.push({ a: `out:${o}`, b: pairs[i] }));
      this.render();
      this.closeDrawer();
    }
    add(id) {
      if (id === 'sim') {
        this.s.sim = true;
        this.s.links = this.s.links.filter((l) => l.a !== 'in:deckA');
        this.s.links.push({ a: 'sim:cap:A', b: 'in:deckA' });
      } else if (!this.s.extras.includes(id)) this.s.extras.push(id);
      this.render();
    }
    forget(id) {
      const first = this.s.devices.find((d) => d.id === id);
      const group = first.group ?? first.id;
      const gone = this.s.devices.filter((d) => (d.group ?? d.id) === group);
      const links = this.s.links.filter((l) => gone.some((d) => l.a.startsWith(`${d.id}:`) || l.b.startsWith(`${d.id}:`)));
      this.s.devices = this.s.devices.filter((d) => !gone.includes(d));
      this.s.links = this.s.links.filter((l) => !links.includes(l));
      this.render();
      this.toast(`<b>${first.name}</b> oubliée<span>Elle reviendra comme une nouvelle carte à son prochain branchement.</span>`, 'Annuler', () => {
        this.s.devices.push(...gone);
        this.s.links.push(...links);
        this.render();
      });
    }
    unplug(group) {
      this.s.devices.forEach((d) => {
        if ((d.group ?? d.id) === group) d.present = false;
      });
      this.render();
      const d = this.s.devices.find((d) => (d.group ?? d.id) === group);
      this.toast(`<b>${d.name} n’est plus là</b><span>Prisme attend son retour. En attendant, le son sort par l’ordinateur.</span>`, 'Utiliser l’ordinateur', () => {});
    }
    replug(group) {
      this.s.devices.forEach((d) => {
        if ((d.group ?? d.id) === group) d.present = true;
      });
      this.render();
    }
    status() {
      const problems = [];
      const outs = this.outs();
      const required = this.s.mix === 'prisme' ? ['master'] : ['deckA', 'deckB'];
      for (const k of required) if (!this.linkOf(`out:${k}`)) problems.push(`${OUT[k].label} n’a pas de sortie`);
      for (const d of this.devices) {
        if (!d.present && this.s.links.some((l) => l.a.startsWith(`${d.id}:`) || l.b.startsWith(`${d.id}:`)))
          problems.push(`${d.name} est débranchée`);
      }
      this.onStatus?.(problems, this.s.health, outs);
    }

    /* ----- toasts, menu, drawer ----- */
    toast(html, label, run) {
      const t = document.createElement('div');
      t.className = 'toast';
      t.innerHTML = `<p>${html}</p>${label ? `<button class="pr-btn pr-btn--sm">${label}</button>` : ''}<button class="pr-btn pr-btn--sm pr-btn--ghost pr-btn--icon" aria-label="Fermer">${icon('close')}</button>`;
      const close = () => t.remove();
      t.querySelector('.pr-btn:not(.pr-btn--icon)')?.addEventListener('click', () => {
        run?.();
        close();
      });
      t.querySelector('.pr-btn--icon').addEventListener('click', close);
      this.toasts.replaceChildren(t);
      clearTimeout(this.toastTimer);
      this.toastTimer = setTimeout(close, 9000);
    }
    openDrawer(what) {
      const d = this.s.devices.find((d) => (d.group ?? d.id) === what);
      let title;
      let body;
      if (what === 'table') [title, body] = ['Table', this.tableDrawer()];
      else if (what.startsWith('deck')) [title, body] = [IN[what]?.label ?? 'Platine', this.turntableDrawer(what)];
      else if (d) [title, body] = [d.name, this.deviceDrawer(d, what)];
      else return;
      const sub = what === 'table' ? this.s.mix === 'prisme' ? 'Mixage par Prisme' : 'Mixage externe' : d ? d.sub : '';
      this.drawer.innerHTML = `
        <header><h3>${title}<small>${sub}</small></h3><button class="pr-btn pr-btn--ghost pr-btn--icon" data-close aria-label="Fermer">${icon('close')}</button></header>
        <div class="scroll">${body}</div>
        ${this.drawerFoot(what, d)}`;
      this.drawer.classList.add('is-open');
    }
    closeDrawer() {
      this.drawer?.classList.remove('is-open');
    }
    drawerFoot(what, d) {
      if (what === 'table' || what.startsWith('deck')) return '<footer><button class="pr-btn pr-btn--light" data-close>Terminé</button></footer>';
      if (d.id === 'sim') return '<footer><button class="pr-btn pr-btn--light" data-close style="margin-left:auto">Terminé</button></footer>';
      const group = d.group ?? d.id;
      const actions = d.present
        ? `<button class="pr-btn" data-unplug="${group}">Simuler un débranchement</button>`
        : `<button class="pr-btn" data-replug="${group}">Simuler un rebranchement</button>`;
      return `<footer>${actions}<button class="pr-btn pr-btn--light" data-close style="margin-left:auto">Terminé</button></footer>`;
    }
    deviceDrawer(d) {
      const isCard = !!(d.play || d.cap);
      const sound = isCard
        ? `<div class="set"><div class="line"><span class="name">Pilote</span><span class="pr-label">Choisi pour vous · ASIO</span></div>
            <div class="pr-seg pr-seg--lg" role="radiogroup" data-seg><button role="radio" aria-checked="true">Auto</button><button role="radio" aria-checked="false">ASIO</button><button role="radio" aria-checked="false">WASAPI</button></div></div>
           <div class="set"><div class="line"><span class="name">Réactivité</span><span class="pr-num" data-ms>4,0 ms</span></div>
            <div class="pr-seg pr-seg--lg" role="radiogroup" data-seg data-react><button role="radio" aria-checked="false" data-ms="2,7 ms">Rapide</button><button role="radio" aria-checked="true" data-ms="4,0 ms">Équilibrée</button><button role="radio" aria-checked="false" data-ms="8,0 ms">Stable</button></div></div>
           <div class="set"><div class="line"><span class="name">Fréquence</span><select class="pr-select"><option>48 000 Hz</option><option>44 100 Hz</option><option>96 000 Hz</option></select></div></div>
           <div class="set"><div class="line"><span class="name">Latence</span><span><button class="pr-btn pr-btn--sm" data-measure>Mesurer</button> <span class="pr-chip" data-latency hidden></span></span></div></div>`
        : '';
      const control = d.control
        ? `<div class="set"><div class="line"><span class="name">Profil</span><span class="pr-chip">${d.name} · officiel</span></div></div>
           <div class="set"><div class="line"><span class="name">Ses faders pilotent la table de Prisme</span><button class="pr-switch" role="switch" aria-checked="true" aria-label="Ses faders pilotent la table"><span></span></button></div></div>
           <div class="set"><div class="line"><span class="name">Voyants</span><button class="pr-switch" role="switch" aria-checked="true" aria-label="Voyants"><span></span></button></div></div>`
        : '';
      return sound + control;
    }
    tableDrawer() {
      return `<div class="set"><div class="line"><span class="name">Mixage</span></div>
          <div class="pr-seg pr-seg--lg" role="radiogroup" data-mix><button role="radio" aria-checked="${this.s.mix === 'prisme'}" data-v="prisme">Table Prisme</button><button role="radio" aria-checked="${this.s.mix === 'external'}" data-v="external">Table externe</button></div></div>
        <div class="set"><div class="line"><span class="name">Courbe du crossfader</span></div><input class="pr-range" type="range" min="0" max="100" value="35" aria-label="Courbe du crossfader" /><div class="ends"><span>Douce</span><span>Sèche</span></div></div>
        <div class="set"><div class="line"><span class="name">Limiteur du master</span><button class="pr-switch" role="switch" aria-checked="true" aria-label="Limiteur"><span></span></button></div></div>
        <div class="set"><div class="line"><span class="name">Talkover</span><span class="pr-num">−12 dB</span></div><input class="pr-range" type="range" min="0" max="100" value="55" aria-label="Talkover" /></div>
        <div class="set"><div class="line"><span class="name">Format d’enregistrement</span></div><div class="pr-seg pr-seg--lg" role="radiogroup" data-seg><button role="radio" aria-checked="true">FLAC</button><button role="radio" aria-checked="false">WAV</button></div></div>`;
    }
    turntableDrawer() {
      return `<div class="set"><div class="line"><span class="name">Signal du disque</span><span><span class="pr-sig pr-sig--ok"></span> <span class="pr-num">Bon</span></span></div></div>
        <div class="set"><div class="line"><span class="name">Disque</span><select class="pr-select"><option>Serato CV02.5</option><option>Traktor MK2</option><option>Mixvibes DVS</option></select></div></div>
        <div class="set"><div class="line"><span class="name">Continuer après la fin du disque</span><button class="pr-switch" role="switch" aria-checked="false" aria-label="Continuer après la fin du disque"><span></span></button></div></div>`;
    }

    /* ----- live levels ----- */
    live() {
      let t = 0;
      setInterval(() => {
        t += 1;
        const levels = {
          main: 0.62 + 0.14 * Math.sin(t / 3) + 0.05 * Math.sin(t * 1.7),
          cue: 0.34 + 0.1 * Math.sin(t / 4 + 1),
          deck: 0.7 + 0.12 * Math.sin(t / 3.2),
          deck2: 0.4 + 0.1 * Math.sin(t / 2.4 + 2),
        };
        this.root.querySelectorAll('.pr-meter').forEach((m) => {
          const v = Math.max(0, Math.min(1, levels[m.dataset.level] ?? 0.5));
          const bars = [...m.children];
          const lit = Math.round(v * bars.length);
          bars.forEach((b, i) => {
            b.className = i < lit ? (i >= bars.length - 1 ? 'is-clip' : i >= bars.length - 3 ? 'is-hot' : 'is-lit') : '';
          });
        });
      }, 110);
    }
  }

  /* ----- the page ----- */
  const toggleSeg = (btn) => {
    btn.parentElement.querySelectorAll('[role=radio]').forEach((b) => b.setAttribute('aria-checked', String(b === btn)));
  };
  const common = (graph, scope) => {
    scope.addEventListener('click', (e) => {
      const seg = e.target.closest('.pr-seg button');
      if (seg) {
        toggleSeg(seg);
        if (seg.parentElement.hasAttribute('data-mix')) graph.setMix(seg.dataset.v);
        if (seg.dataset.ms) scope.querySelector('[data-ms]').textContent = seg.dataset.ms;
        return;
      }
      const sw = e.target.closest('.pr-switch');
      if (sw) return sw.setAttribute('aria-checked', String(sw.getAttribute('aria-checked') !== 'true'));
      const open = e.target.closest('[data-open]');
      if (open && !graph.suppress && !e.target.closest('.port, .drawer')) return graph.openDrawer(open.dataset.open);
      if (e.target.closest('[data-close]')) return graph.closeDrawer();
      const forget = e.target.closest('[data-forget]');
      if (forget) return graph.forget(forget.dataset.forget);
      const unplug = e.target.closest('[data-unplug]');
      if (unplug) return graph.unplug(unplug.dataset.unplug);
      const replug = e.target.closest('[data-replug]');
      if (replug) return graph.replug(replug.dataset.replug);
      const measure = e.target.closest('[data-measure]');
      if (measure) {
        measure.textContent = 'Mesure…';
        setTimeout(() => {
          measure.textContent = 'Mesurer';
          const out = scope.querySelector('[data-latency]');
          out.hidden = false;
          out.innerHTML = '<span class="pr-num">4,0 ms</span> aller-retour';
        }, 900);
      }
      const add = e.target.closest('[data-add]');
      if (add) {
        graph.add(add.dataset.add);
        scope.querySelector('.menu').hidden = true;
      }
    });
  };

  const bind = (id, layout, scenario) => {
    const scope = document.getElementById(id);
    const status = scope.querySelector('[data-status]');
    const health = scope.querySelector('[data-health]');
    const graph = new Graph(scope.querySelector('.canvas'), {
      layout,
      scenario,
      drawer: scope.querySelector('.drawer'),
      toasts: scope.querySelector('.toasts'),
      menu: scope.querySelector('.menu'),
      onStatus: (problems, text) => {
        const ok = problems.length === 0;
        status.className = `pr-chip${ok ? '' : ' pr-chip--warn'}`;
        status.innerHTML = `<span class="pr-sig ${ok ? 'pr-sig--ok' : 'pr-sig--weak'}"></span>${ok ? 'Tout est branché' : problems[0]}`;
        if (health) health.textContent = text;
      },
    });
    common(graph, scope);
    const menu = scope.querySelector('.menu');
    scope.addEventListener('click', (e) => {
      if (!menu || !e.target.closest('[data-menu]')) return;
      menu.hidden = !menu.hidden;
      menu.querySelectorAll('[data-add]').forEach((b) => {
        const id = b.dataset.add;
        b.disabled = id === 'sim' ? graph.s.sim : graph.s.extras.includes(id);
      });
    });
    scope.querySelector('[data-tidy]')?.addEventListener('click', () => graph.load(graph.s.name));
    scope.querySelector('[data-back]')?.addEventListener('click', () => graph.closeDrawer());
    return graph;
  };

  document.fonts.ready.then(() => {
    const desktop = bind('desktop', 'desktop', 'flx4');
    bind('phone', 'phone', 'flx4');
    const sim = document.querySelector('.sim');
    sim.addEventListener('click', (e) => {
      const seg = e.target.closest('.pr-seg button');
      if (seg) {
        toggleSeg(seg);
        desktop.load(seg.dataset.scenario);
        updateActions();
      }
      if (e.target.closest('[data-plug]')) {
        desktop.load('flx4', true);
        desktop.toast(`<b>${FLX4_PLUGGED.title}</b><span>${FLX4_PLUGGED.text}</span>`, 'Défaire', () => desktop.load('solo'));
        sim.querySelectorAll('.pr-seg button').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.scenario === 'flx4')));
        updateActions();
      }
      if (e.target.closest('[data-unplug-umc]')) {
        const umc = desktop.s.devices.find((d) => d.group === 'umc');
        if (umc.present) desktop.unplug('umc');
        else desktop.replug('umc');
        updateActions();
      }
    });
    function updateActions() {
      const name = desktop.s.name;
      sim.querySelector('[data-plug]').hidden = name !== 'solo';
      const un = sim.querySelector('[data-unplug-umc]');
      un.hidden = name !== 'vinyl';
      const umc = desktop.s.devices.find((d) => d.group === 'umc');
      un.textContent = umc && !umc.present ? 'Rebrancher la UMC404HD' : 'Débrancher la UMC404HD';
    }
    updateActions();
    window.__bx = desktop;
    const only = new URLSearchParams(location.search).get('only');
    if (only) [...document.body.children].forEach((c) => (c.hidden = c.tagName !== 'SCRIPT' && c.id !== only));
    // a link may open a scenario, a drawer or a state: ?s=vinyl&open=umc&unplug=1
    const q = new URLSearchParams(location.search);
    if (q.get('s')) {
      desktop.load(q.get('s'));
      sim.querySelectorAll('.pr-seg button').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.scenario === q.get('s'))));
    }
    if (q.get('mix')) desktop.setMix(q.get('mix'));
    if (q.get('add')) q.get('add').split(',').forEach((a) => desktop.add(a));
    if (q.get('unplug')) desktop.unplug(q.get('unplug'));
    if (q.get('open')) desktop.openDrawer(q.get('open'));
    if (q.get('plug')) {
      desktop.load('flx4', true);
      desktop.toast(`<b>${FLX4_PLUGGED.title}</b><span>${FLX4_PLUGGED.text}</span>`, 'Défaire', () => desktop.load('solo'));
    }
    updateActions();
  });
})();
