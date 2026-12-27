import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { NavigationService } from '../../core/services/navigation.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { ScreensService } from '../../core/services/screens.service';
import { ViewService } from '../../core/services/view.service';
import { Menubar } from './menubar';

describe('Menubar', () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
    localStorage.clear();
  });

  function shown() {
    mockIPC(() => undefined);
    const engine = TestBed.inject(EngineService);
    engine.controls.set({
      mainView: 'library',
      preferences: { ui: { theme: 'light' }, shortcuts: [], library: {} },
      folders: { progress: { running: false }, rescanning: false },
    } as unknown as ControlState);
    const fixture = TestBed.createComponent(Menubar);
    fixture.detectChanges();
    return fixture;
  }

  const root = (fixture: ComponentFixture<Menubar>) => fixture.nativeElement as HTMLElement;
  const titles = (fixture: ComponentFixture<Menubar>) =>
    Array.from(root(fixture).querySelectorAll<HTMLButtonElement>('.title'));
  const rows = (fixture: ComponentFixture<Menubar>) =>
    Array.from(root(fixture).querySelectorAll<HTMLButtonElement>('.drop .row'));
  const row = (fixture: ComponentFixture<Menubar>, label: string) =>
    rows(fixture).find((r) => r.textContent?.includes(label))!;
  const press = (fixture: ComponentFixture<Menubar>, target: HTMLElement, key: string) => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    fixture.detectChanges();
  };

  it('names its three menus in a menu bar', () => {
    const fixture = shown();
    expect(root(fixture).querySelector('[role="menubar"]')).not.toBeNull();
    expect(titles(fixture).map((t) => t.textContent?.trim())).toEqual(['File', 'View', 'Help']);
    expect(rows(fixture)).toEqual([]);
  });

  it('opens a menu on a click and closes it on a second one', () => {
    const fixture = shown();
    titles(fixture)[1].click();
    fixture.detectChanges();
    expect(titles(fixture)[1].getAttribute('aria-expanded')).toBe('true');
    expect(root(fixture).querySelector('[role="menu"]')).not.toBeNull();
    titles(fixture)[1].click();
    fixture.detectChanges();
    expect(root(fixture).querySelector('[role="menu"]')).toBeNull();
  });

  it('switches to the menu the pointer reaches only while one is open', () => {
    const fixture = shown();
    titles(fixture)[2].dispatchEvent(new PointerEvent('pointerenter'));
    fixture.detectChanges();
    expect(root(fixture).querySelector('[role="menu"]')).toBeNull();
    titles(fixture)[0].click();
    titles(fixture)[2].dispatchEvent(new PointerEvent('pointerenter'));
    fixture.detectChanges();
    expect(titles(fixture).map((t) => t.getAttribute('aria-expanded'))).toEqual([
      'false',
      'false',
      'true',
    ]);
  });

  it('closes a menu the pointer only passed over once it leaves, not one pressed', () => {
    vi.useFakeTimers();
    const fixture = shown();
    const enter = (selector: string) => {
      const reached = root(fixture).querySelector(selector)!;
      reached.dispatchEvent(new PointerEvent('pointerenter'));
      vi.advanceTimersByTime(300);
      fixture.detectChanges();
    };
    const open = () => root(fixture).querySelector('[role="menu"]')?.getAttribute('aria-label');
    titles(fixture)[0].click();
    fixture.detectChanges();
    enter('.pr-veil');
    expect(open()).toBe('File');
    enter('[data-menu="view"] > .title');
    enter('.drop');
    expect(open()).toBe('View');
    titles(fixture)[1].click();
    enter('.pr-veil');
    expect(open()).toBe('View');
    enter('[data-menu="help"] > .title');
    enter('.pr-veil');
    expect(open()).toBeUndefined();
    vi.useRealTimers();
  });

  it('ticks the parts of the screen and keeps the menu open to tick the next', () => {
    const fixture = shown();
    const view = TestBed.inject(ViewService);
    titles(fixture)[1].click();
    fixture.detectChanges();
    const pads = row(fixture, 'Pads');
    expect(pads.getAttribute('role')).toBe('menuitemcheckbox');
    expect(pads.getAttribute('aria-checked')).toBe('true');
    pads.click();
    fixture.detectChanges();
    expect(view.pads()).toBe(false);
    expect(row(fixture, 'Pads').getAttribute('aria-checked')).toBe('false');
    expect(root(fixture).querySelector('[role="menu"]')).not.toBeNull();
    row(fixture, 'Reset the view').click();
    fixture.detectChanges();
    expect(view.whole()).toBe(true);
    expect(row(fixture, 'Pads').getAttribute('aria-checked')).toBe('true');
  });

  it('checks the view and the theme shown, and changes them', () => {
    const fixture = shown();
    const navigation = TestBed.inject(NavigationService);
    const preferences = TestBed.inject(PreferencesService);
    const set = vi.spyOn(preferences, 'set').mockResolvedValue();
    const show = vi.spyOn(navigation, 'showView').mockImplementation(() => undefined);
    titles(fixture)[1].click();
    fixture.detectChanges();
    expect(row(fixture, 'Library').getAttribute('role')).toBe('menuitemradio');
    expect(row(fixture, 'Library').getAttribute('aria-checked')).toBe('true');
    expect(row(fixture, 'Decks').getAttribute('aria-checked')).toBe('false');
    expect(row(fixture, 'Light').getAttribute('aria-checked')).toBe('true');
    row(fixture, 'Contrast').click();
    expect(set).toHaveBeenCalledWith('theme', 'contrast');
    row(fixture, 'Decks').click();
    expect(show).toHaveBeenCalledWith('whole');
  });

  it('ticks the decks on the second screen while their window is open, and toggles it', () => {
    const fixture = shown();
    const screens = TestBed.inject(ScreensService);
    const toggle = vi.spyOn(screens, 'toggle').mockResolvedValue();
    titles(fixture)[1].click();
    fixture.detectChanges();
    const decks = () => row(fixture, 'Decks on the second screen');
    expect(decks().getAttribute('role')).toBe('menuitemcheckbox');
    expect(decks().getAttribute('aria-checked')).toBe('false');
    screens.open.set(true);
    fixture.detectChanges();
    expect(decks().getAttribute('aria-checked')).toBe('true');
    decks().click();
    fixture.detectChanges();
    expect(toggle).toHaveBeenCalled();
    expect(root(fixture).querySelector('[role="menu"]')).toBeNull();
  });

  it('closes after an action, and runs it', () => {
    const fixture = shown();
    const navigation = TestBed.inject(NavigationService);
    titles(fixture)[0].click();
    fixture.detectChanges();
    row(fixture, 'Import…').click();
    fixture.detectChanges();
    expect(navigation.importing()).toBe(true);
    expect(root(fixture).querySelector('[role="menu"]')).toBeNull();
  });

  it('moves with the arrows, from a menu to the next and along a menu', async () => {
    const fixture = shown();
    titles(fixture)[0].focus();
    press(fixture, titles(fixture)[0], 'ArrowRight');
    expect(document.activeElement).toBe(titles(fixture)[1]);
    press(fixture, titles(fixture)[1], 'ArrowDown');
    await fixture.whenStable();
    expect(titles(fixture)[1].getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(rows(fixture)[0]);
    press(fixture, rows(fixture)[0], 'ArrowDown');
    expect(document.activeElement).toBe(rows(fixture)[1]);
    press(fixture, rows(fixture)[1], 'ArrowUp');
    press(fixture, rows(fixture)[0], 'ArrowUp');
    expect(document.activeElement).toBe(
      rows(fixture)
        .filter((r) => !r.disabled)
        .at(-1),
    );
    press(fixture, document.activeElement as HTMLElement, 'ArrowRight');
    await fixture.whenStable();
    expect(titles(fixture)[2].getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(rows(fixture)[0]);
  });

  it('closes on Escape', () => {
    const fixture = shown();
    titles(fixture)[0].click();
    fixture.detectChanges();
    TestBed.tick();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    fixture.detectChanges();
    expect(root(fixture).querySelector('[role="menu"]')).toBeNull();
  });
});
