import { linkWords } from './set-link';

describe('linkWords', () => {
  it('says the step on the wheel, then the change of tempo with its sign', () => {
    expect(linkWords({ ease: 'smooth', harmony: 'up', percent: 1.7 })).toBe('+1 · +1.7 %');
    expect(linkWords({ ease: 'possible', harmony: 'down', percent: -3.9 })).toBe('−1 · −3.9 %');
    expect(linkWords({ ease: 'smooth', harmony: 'same', percent: 0 })).toBe('same key · 0.0 %');
    expect(linkWords({ ease: 'unknown', harmony: 'unknown', percent: null })).toBe('');
  });
});
