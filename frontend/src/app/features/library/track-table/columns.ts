import { Text, t } from '../../../core/i18n/i18n';
import type { SortColumn } from '../../../core/models/backend';

export type ColumnId =
  | 'play'
  | 'color'
  | 'cover'
  | 'title'
  | 'artist'
  | 'folder'
  | 'album'
  | 'genre'
  | 'year'
  | 'bpm'
  | 'pitch'
  | 'key'
  | 'duration'
  | 'rating'
  | 'plays'
  | 'stems'
  | 'wave';

export interface Column {
  id: ColumnId;
  /** In the column menu. */
  name: Text;
  /** In the header; none for the narrow columns. */
  header?: Text;
  /** Grid track. */
  width: string;
  sort?: SortColumn;
  /** Always shown. */
  fixed?: boolean;
  /** Shown on a wide table only: a narrow one gives its room to the titles. */
  wide?: boolean;
  /** Shown while the library is enlarged only. */
  large?: boolean;
  /** Shown only while the tracks listed come from more than one folder, always: where each one
   * is. */
  scattered?: boolean;
}

export const COLUMNS: readonly Column[] = [
  {
    id: 'play',
    name: () => t('Preview'),
    width: '28px',
    fixed: true,
  },
  {
    id: 'color',
    name: () => t('Colour'),
    width: '10px',
  },
  {
    id: 'cover',
    name: () => t('Cover'),
    width: '24px',
  },
  {
    id: 'title',
    name: () => t('Title'),
    header: () => t('Title'),
    width: 'minmax(120px, 1.6fr)',
    sort: 'title',
    fixed: true,
  },
  {
    id: 'artist',
    name: () => t('Artist'),
    header: () => t('Artist'),
    width: 'minmax(72px, 1fr)',
    sort: 'artist',
  },
  {
    id: 'folder',
    name: () => t('Folder'),
    header: () => t('Folder'),
    width: 'minmax(96px, 1.2fr)',
    scattered: true,
  },
  {
    id: 'album',
    name: () => t('Album'),
    header: () => t('Album'),
    width: 'minmax(72px, 1fr)',
    sort: 'album',
    large: true,
  },
  {
    id: 'genre',
    name: () => t('Genre'),
    header: () => t('Genre'),
    width: 'minmax(56px, 0.6fr)',
    sort: 'genre',
    large: true,
  },
  {
    id: 'year',
    name: () => t('Year'),
    header: () => t('Year'),
    width: '40px',
    sort: 'year',
    wide: true,
    large: true,
  },
  { id: 'bpm', name: () => 'BPM', header: () => 'BPM', width: '60px', sort: 'bpm' },
  // its header names the reference deck
  {
    id: 'pitch',
    name: () => t('Pitch to match'),
    width: '72px',
    sort: 'mix',
  },
  {
    id: 'key',
    name: () => t('Key'),
    header: () => t('Key'),
    width: '66px',
    sort: 'key',
  },
  {
    id: 'duration',
    name: () => t('Duration'),
    header: () => t('Duration'),
    width: '68px',
  },
  {
    id: 'rating',
    name: () => t('Rating'),
    header: () => t('Rating'),
    width: '74px',
    sort: 'rating',
  },
  {
    id: 'plays',
    name: () => t('Plays'),
    header: () => t('Plays'),
    width: '52px',
    sort: 'plays',
    wide: true,
    large: true,
  },
  {
    id: 'stems',
    name: () => t('Separated stems'),
    header: () => 'STEMS',
    width: '48px',
    wide: true,
    large: true,
  },
  {
    id: 'wave',
    name: () => t('Waveform'),
    header: () => t('Overview'),
    width: 'minmax(120px, 1fr)',
    wide: true,
  },
];

/** Grid tracks of a row: the play order of ordered lists, then the columns. */
export function gridTemplate(columns: readonly Column[], ordered: boolean): string {
  return [...(ordered ? ['30px'] : []), ...columns.map((c) => c.width)].join(' ');
}
