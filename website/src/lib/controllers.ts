import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/** The profiles shipped with the app: read at build time, so the site never lags behind. */
export const CONTROLLERS_DIR = resolve(process.cwd(), '../apps/prisme-desktop/controllers');

/** Brands named in more than one word; the others are a model name's first word. */
const BRANDS = [
	'Allen & Heath',
	'American Audio',
	'DJ TechTools',
	'Keith McMillen',
	'Kontrol DJ',
	'Native Instruments',
];

/** A model as `models.json` lists it, written from the profiles by the app's tests. */
interface Listed {
	file: string;
	name: string;
	credits: string;
	verified: boolean;
	variant: boolean;
	hid: boolean;
	controls: number;
	lights: number;
	meters: number;
	jog: boolean;
	/** What its screens show: `bpm`, `elapsed`, `tempo`… */
	screens: string[];
	/** What its rings of lights show: `turn`, `position`, `pitch`, or an action's place. */
	rings: string[];
}

export interface ControllerModel extends Omit<Listed, 'screens' | 'rings'> {
	brand: string;
	/** Its name without its brand, nor how it is spoken to. */
	model: string;
	/** What its screens show: `tempo`, `time`, `pitch`. */
	screens: string[];
	/** What its rings of lights show: `jog`, `position`, `tempo`, `knobs`. */
	rings: string[];
}

const SCREEN_OF: Record<string, string> = {
	bpm: 'tempo',
	elapsed: 'time',
	remaining: 'time',
	duration: 'time',
	tempo: 'pitch',
	tempoRange: 'pitch',
};

const RING_OF: Record<string, string> = { turn: 'jog', position: 'position', pitch: 'tempo' };

const kinds = (measures: string[], kindOf: (measure: string) => string) => [...new Set(measures.map(kindOf))];

export function controllerModels(): ControllerModel[] {
	const listed: Listed[] = JSON.parse(readFileSync(resolve(CONTROLLERS_DIR, 'models.json'), 'utf8'));
	return listed
		.map((m) => {
			const brand = BRANDS.find((b) => m.name.startsWith(b)) ?? m.name.split(' ')[0];
			return {
				...m,
				brand,
				model: m.name
					.slice(brand.length)
					.replace(/\(HID\)$/, '')
					.trim(),
				screens: kinds(m.screens, (s) => SCREEN_OF[s] ?? s),
				rings: kinds(m.rings, (r) => RING_OF[r] ?? 'knobs'),
			};
		})
		.sort((a, b) => a.name.localeCompare(b.name));
}

/** How many models the profiles map: one known both by MIDI and by HID counts once. */
export function modelCount(models = controllerModels()): number {
	return new Set(models.map((m) => `${m.brand} ${m.model}`)).size;
}

export function brands(models = controllerModels()): string[] {
	return [...new Set(models.map((m) => m.brand))];
}

export interface Target {
	id: string;
	group: string;
	label: string;
	kind: 'button' | 'fader' | 'encoder' | 'light';
}

export function targets(): Target[] {
	return JSON.parse(readFileSync(resolve(CONTROLLERS_DIR, 'targets.json'), 'utf8'));
}

/** An action as the reference lists it: those numbered alike (`deckN.hotcue1`…) in one row. */
export interface ActionRow {
	/** `deckN.` for a deck's action; `<n>` where a numbered action's number goes. */
	id: string;
	label: string;
	kind: Target['kind'];
	/** The numbers `<n>` takes, first and last. */
	numbers?: [number, number];
}

export interface ActionGroup {
	name: string;
	/** The actions of each deck, listed once. */
	deck: boolean;
	rows: ActionRow[];
}

/** The deck actions numbered one by one, as `deckN.<name><n><rest>`. */
const NUMBERED = /^deckN\.(hotcue|sample|slice)(\d+)((?:\.[a-z]+)*)$/;

/** The actions a control can drive, by group: those of deck A for every deck, as `deckN.`. */
export function actionGroups(all = targets()): ActionGroup[] {
	const groups = new Map<string, ActionGroup>();
	for (const t of all) {
		const deck = /^deck\d\./.test(t.id);
		if (deck && !t.id.startsWith('deck1.')) continue;
		const name = deck ? 'Decks' : t.group;
		const group = groups.get(name) ?? { name, deck, rows: [] };
		groups.set(name, group);
		const id = t.id.replace(/^deck1\./, 'deckN.');
		const numbered = NUMBERED.exec(id);
		if (!numbered) {
			group.rows.push({ id, label: t.label, kind: t.kind });
			continue;
		}
		const [, action, n, rest] = numbered;
		const template = `deckN.${action}<n>${rest}`;
		const row = group.rows.find((r) => r.id === template);
		if (row?.numbers) row.numbers[1] = Number(n);
		else {
			const label = t.label.replace(new RegExp(`\\b${n}\\b`), '<n>');
			group.rows.push({ id: template, label, kind: t.kind, numbers: [Number(n), Number(n)] });
		}
	}
	return [...groups.values()];
}
