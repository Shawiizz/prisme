import { t } from './i18n/i18n';
import { decimal } from '../shared/time';
import type { SetLink } from './models/backend';

/** How a track follows the one before it, in words: its key on the wheel, then the change of
 * tempo, `+1 · +1,7 %`. */
export function linkWords(link: SetLink): string {
  const harmony = {
    same: t('same key'),
    up: '+1',
    down: '−1',
    relative: t('relative'),
    lift: '+2',
    far: t('far'),
    unknown: '',
  }[link.harmony];
  const percent = link.percent;
  const tempo =
    percent === null
      ? ''
      : `${percent > 0 ? '+' : percent < 0 ? '−' : ''}${decimal(Math.abs(percent), 1)} %`;
  return [harmony, tempo].filter(Boolean).join(' · ');
}

/** What the colour of a link says, for those who do not see it. */
export function linkEaseWords(link: SetLink): string {
  return {
    smooth: t('Follows on easily'),
    possible: t('Can follow on'),
    rough: t('Hard to follow on'),
    unknown: t('Not analysed'),
  }[link.ease];
}
