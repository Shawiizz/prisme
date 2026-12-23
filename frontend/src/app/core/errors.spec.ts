import { errorText } from './errors';

describe('errorText', () => {
  it('words a failure of the backend from its code', () => {
    expect(errorText({ code: 'noTrack', deck: 1 })).toBe('No track on deck B');
  });

  it('names the USB card the DJ is asked for, or refused', () => {
    expect(errorText({ code: 'usbAsked', card: 'UMC404HD 192k' })).toBe(
      'Allow Prisme to use the card UMC404HD 192k',
    );
    expect(errorText({ code: 'usbRefused', card: 'UMC404HD 192k' })).toBe(
      'The card UMC404HD 192k was not allowed: cable it again in the connections',
    );
  });

  it('shows the message of a failure it does not word', () => {
    expect(errorText({ code: 'library', message: 'database is locked' })).toBe(
      'database is locked',
    );
  });

  it('shows anything else as it says it', () => {
    expect(errorText('the updater is offline')).toBe('the updater is offline');
  });
});
