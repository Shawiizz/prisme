describe('gapStep', () => {
  /** The gap's place, the platter's module loaded where canvases can be measured. */
  async function gapStep(positionS: number) {
    vi.stubGlobal('ResizeObserver', class {});
    const platter = await import('./platter');
    vi.unstubAllGlobals();
    return platter.gapStep(positionS);
  }

  it('turns as a record at 33⅓ does, from the top at the start of the track', async () => {
    expect(await gapStep(0)).toBe(0);
    expect(await gapStep(0.45)).toBe(512);
    expect(await gapStep(1.8)).toBe(0);
  });

  it('turns backwards before the start', async () => {
    expect(await gapStep(-0.45)).toBe(1536);
  });
});
