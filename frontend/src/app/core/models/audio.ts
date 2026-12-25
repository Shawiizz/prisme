import { t } from '../i18n/i18n';
import type { AudioBackend } from './backend';

/** The backends as their systems call them, in the UI's language where it words them. */
export const BACKEND_NAMES: Record<AudioBackend, string> = {
  wasapi: 'WASAPI',
  get wasapiExclusive() {
    return t('WASAPI exclusive');
  },
  asio: 'ASIO',
  coreAudio: 'Core Audio',
  alsa: 'ALSA',
  pulse: 'PulseAudio',
  jack: 'JACK',
  aaudio: 'AAudio',
  usb: 'USB',
};
