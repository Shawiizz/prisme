import { Injectable, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

/** The window of the page, full screen or not as the DJ switches it (its key, F11). */
@Injectable({ providedIn: 'root' })
export class WindowService {
  readonly fullscreen = signal(false);

  /** Follows the window as the system resizes it. */
  async init(): Promise<void> {
    await getCurrentWindow().onResized(() => void this.look());
    await this.look();
  }

  /** Full screen, or back as the window was. */
  async toggleFullscreen(): Promise<void> {
    await invoke('fill_screen', { full: !(await getCurrentWindow().isFullscreen()) });
    await this.look();
  }

  private async look() {
    this.fullscreen.set(await getCurrentWindow().isFullscreen());
  }
}
