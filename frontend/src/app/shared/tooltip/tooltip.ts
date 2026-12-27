import { Component, DestroyRef, ElementRef, inject, viewChild } from '@angular/core';

/** The mouse rests this long on an element (ms) before its tip shows. */
const SHOW_MS = 400;
/** Room between the tip, the element it tells of and the edges of the window (px). */
const GAP = 6;

/**
 * The tips of the page, in its own look: what an element's `title` says, under it (over it
 * near the bottom of the window) while the mouse rests on it. The title is held aside
 * meanwhile, so that the system never shows its own tip too: given again by the page, it is
 * held aside at once, and an element drawn anew under the mouse (a row of a list that
 * changed) is taken up in its place. So is that of what has the focus: the system would show it
 * for as long as it keeps it.
 */
@Component({
  selector: 'app-tooltip',
  template: `<div #tip class="tip" role="tooltip" hidden></div>`,
  styles: `
    .tip {
      position: fixed;
      z-index: var(--pr-z-tip);
      max-width: 320px;
      padding: 6px 10px;
      font: 500 12px / 1.4 var(--pr-font);
      letter-spacing: 0.01em;
      color: var(--pr-text);
      white-space: pre-line;
      background: var(--pr-raise-2);
      border: 1px solid var(--pr-line-2);
      border-radius: var(--pr-radius-sm);
      box-shadow: 0 8px 24px var(--pr-shadow);
      pointer-events: none;
      animation: tip-in 130ms cubic-bezier(0.34, 1.5, 0.64, 1);
    }
    @keyframes tip-in {
      from {
        opacity: 0;
        transform: translateY(-3px) scale(0.96);
      }
    }
    @media (prefers-reduced-motion: reduce) {
      .tip {
        animation: none;
      }
    }
  `,
})
export class Tooltip {
  private readonly tip = viewChild.required<ElementRef<HTMLElement>>('tip');
  /** The element the mouse rests on, its title held aside. */
  private over: HTMLElement | null = null;
  /** The element that has the focus, its title held aside too. */
  private focused: HTMLElement | null = null;
  /** The titles held aside. */
  private readonly titles = new WeakMap<HTMLElement, string>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  /** Where the mouse is, to find the element drawn anew under it. */
  private at = { x: 0, y: 0 };
  /** Watches the page while the mouse rests on an element: its title given again, or it
   * drawn anew. */
  private readonly watch = new MutationObserver(() => this.follow());
  /** Watches what has the focus: its title given again. */
  private readonly watchFocused = new MutationObserver(() => this.hold(this.focused!));

  constructor() {
    const listeners: [string, (event: Event) => void][] = [
      ['pointerover', (e) => this.enter(e as PointerEvent)],
      ['pointerout', (e) => this.out(e as PointerEvent)],
      ['pointermove', (e) => this.moved(e as PointerEvent)],
      ['pointerdown', () => this.hide()],
      ['wheel', () => this.hide()],
      ['keydown', () => this.hide()],
      ['focusin', (e) => this.focus(e.target as HTMLElement)],
      ['focusout', () => this.focus(null)],
    ];
    for (const [type, listener] of listeners) {
      document.addEventListener(type, listener, { capture: true, passive: true });
    }
    inject(DestroyRef).onDestroy(() => {
      this.leave();
      this.focus(null);
      for (const [type, listener] of listeners) {
        document.removeEventListener(type, listener, { capture: true });
      }
    });
  }

  private enter(event: PointerEvent) {
    this.at = { x: event.clientX, y: event.clientY };
    const target = event.target as Element;
    if (this.over?.contains(target)) return;
    this.leave();
    const over = event.pointerType === 'mouse' ? this.titled(target) : null;
    if (over) this.rest(over);
  }

  private focus(element: HTMLElement | null) {
    const before = this.focused;
    this.focused = element;
    this.watchFocused.disconnect();
    if (before) this.giveBack(before);
    if (!element) return;
    this.hold(element);
    this.watchFocused.observe(element, { attributeFilter: ['title'] });
  }

  /** `element`, or the nearest around it, that has something to say. */
  private titled(element: Element | null): HTMLElement | null {
    for (let at = element; at instanceof HTMLElement; at = at.parentElement) {
      if (at.title || this.titles.get(at)) return at;
    }
    return null;
  }

  private hold(element: HTMLElement) {
    if (!element.hasAttribute('title')) return;
    this.titles.set(element, element.title);
    element.removeAttribute('title');
  }

  /** Its title given back to `element`, unless it is still held aside, or the page gave it one
   * meanwhile. */
  private giveBack(element: HTMLElement) {
    if (element === this.over || element === this.focused) return;
    const title = this.titles.get(element);
    this.titles.delete(element);
    if (title && !element.hasAttribute('title')) element.title = title;
  }

  /** The mouse resting on `over`: its title held aside, its tip shown in a moment. */
  private rest(over: HTMLElement) {
    this.over = over;
    this.hold(over);
    this.watch.observe(document.body, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ['title'],
    });
    this.timer = setTimeout(() => this.show(), SHOW_MS);
  }

  private out(event: PointerEvent) {
    const to = event.relatedTarget as Node | null;
    if (this.over && !(to && this.over.contains(to))) this.leave();
  }

  private moved(event: PointerEvent) {
    this.at = { x: event.clientX, y: event.clientY };
    this.follow();
  }

  /** A title given again is held aside too; an element gone is followed by the one drawn in
   * its place under the mouse, if it has a title, else takes its tip along. */
  private follow() {
    const over = this.over;
    if (!over) return;
    if (!over.isConnected) {
      const shown = !this.tip().nativeElement.hidden;
      const under = this.titled(document.elementFromPoint(this.at.x, this.at.y));
      this.leave();
      if (!under) return;
      this.rest(under);
      if (shown) {
        clearTimeout(this.timer);
        this.show();
      }
    } else if (over.hasAttribute('title')) {
      this.hold(over);
      if (!this.tip().nativeElement.hidden) this.show();
    }
  }

  private show() {
    const over = this.over;
    const title = over && this.titles.get(over);
    if (!over?.isConnected || !title) return;
    const tip = this.tip().nativeElement;
    tip.textContent = title;
    tip.hidden = false;
    const at = over.getBoundingClientRect();
    const { width, height } = tip.getBoundingClientRect();
    const left = at.left + at.width / 2 - width / 2;
    const below = at.bottom + GAP;
    tip.style.left = `${Math.min(Math.max(left, GAP), innerWidth - width - GAP)}px`;
    tip.style.top = `${below + height > innerHeight - GAP ? at.top - GAP - height : below}px`;
  }

  /** A press or a key: the tip goes, and comes back only on another element. */
  private hide() {
    clearTimeout(this.timer);
    this.tip().nativeElement.hidden = true;
  }

  private leave() {
    this.hide();
    this.watch.disconnect();
    const over = this.over;
    this.over = null;
    if (over) this.giveBack(over);
  }
}
