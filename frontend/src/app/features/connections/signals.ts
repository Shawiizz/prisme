import { t } from '../../core/i18n/i18n';
import type { SignalState } from '../../core/models/backend';

/** What the signal of a record is, as a mark (`.pr-sig`) and in words. */
export const SIGNALS: Record<SignalState, { mark: string; label: () => string }> = {
  ok: { mark: 'pr-sig--ok', label: () => t('locked') },
  bounce: { mark: 'pr-sig--weak', label: () => t('unsteady') },
  none: { mark: 'pr-sig--none', label: () => t('none') },
};
