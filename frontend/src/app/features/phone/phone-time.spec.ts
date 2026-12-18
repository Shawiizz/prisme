import { formatLeft, formatWhole } from './phone-time';

describe('phone time', () => {
  it('reads whole seconds, the minutes unpadded', () => {
    expect(formatWhole(127.9)).toBe('2:07');
    expect(formatWhole(0)).toBe('0:00');
    expect(formatWhole(3725)).toBe('62:05');
  });

  it('counts the time left up, with a true minus sign', () => {
    expect(formatLeft(126.2)).toBe('−2:07');
    expect(formatLeft(0.2)).toBe('−0:01');
    expect(formatLeft(0)).toBe('−0:00');
  });
});
