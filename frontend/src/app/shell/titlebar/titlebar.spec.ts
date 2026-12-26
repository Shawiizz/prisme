import { Component } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { EngineService } from '../../core/services/engine.service';
import { NavigationService } from '../../core/services/navigation.service';
import { schematic } from '../../features/connections/patch-fixtures';
import { Menubar } from '../menubar/menubar';
import { Titlebar } from './titlebar';
import type { ControlState } from '../../core/models/engine';
import type { EngineStatus, Schematic } from '../../core/models/backend';

@Component({ selector: 'app-menubar', template: '' })
class Menus {}

describe('Titlebar', () => {
  let fixture: ComponentFixture<Titlebar>;

  beforeEach(() => {
    mockWindows('main');
    mockIPC(() => null);
    TestBed.overrideComponent(Titlebar, {
      remove: { imports: [Menubar] },
      add: { imports: [Menus] },
    });
  });
  afterEach(() => {
    fixture.destroy();
    clearMocks();
  });

  function show(rig: Schematic) {
    const engine = TestBed.inject(EngineService);
    engine.controls.set({
      audio: { info: { backend: 'wasapi', device: 'Speakers' }, asked: null, busy: null },
      rig,
      routing: { recordOptions: [] },
      folders: { folders: [] },
      controllers: { controllers: [] },
      preferences: { ui: {}, dj: {}, shortcuts: [] },
      mixer: { lastRecording: null },
    } as unknown as ControlState);
    const status = { audioRunning: true, decks: [], meters: { main: 0 } };
    engine.status.set(status as unknown as EngineStatus);
    fixture = TestBed.createComponent(Titlebar);
    fixture.detectChanges();
  }
  const key = () => fixture.nativeElement.querySelector('.audio') as HTMLElement;
  const asks = () => key().querySelector('.is-asking') !== null;

  it('asks to open the connections while nothing Prisme plays goes to an output', () => {
    show(schematic());
    expect(key().textContent).toContain('No output is cabled');
    expect(asks()).toBe(true);
    key().click();
    fixture.detectChanges();
    expect(TestBed.inject(NavigationService).connections()).toBe(true);
    expect(asks()).toBe(false);
  });

  it('records what is cabled to the recording at once, and offers a choice with nothing cabled', () => {
    show(schematic());
    const engine = TestBed.inject(EngineService);
    const call = vi.spyOn(engine, 'call').mockImplementation(async () => true);
    const press = (recordCabled: boolean) => {
      const controls = engine.controls()!;
      engine.controls.set({ ...controls, routing: { ...controls.routing, recordCabled } });
      fixture.detectChanges();
      fixture.nativeElement.querySelector('.rec button').click();
      fixture.detectChanges();
    };
    press(true);
    expect(call).toHaveBeenCalledWith('start_recording', { source: { kind: 'cabled' } });
    expect(fixture.nativeElement.querySelector('.rec .menu')).toBeNull();
    press(false);
    expect(call).toHaveBeenCalledTimes(1);
    expect(fixture.nativeElement.querySelector('.rec .menu')).not.toBeNull();
  });

  it('is still once the sound goes somewhere', () => {
    show(schematic([], [], { heard: true }));
    expect(asks()).toBe(false);
    expect(TestBed.inject(NavigationService).connections()).toBe(false);
  });
});
