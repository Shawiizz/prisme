import { DestroyRef, Signal, WritableSignal, inject, linkedSignal, untracked } from '@angular/core';

/** The least time after its last gesture a control keeps its own value over the backend's (ms):
 * the echo of its value is a frame or two away, echoes of older values may come before it. */
export const SETTLE_MS = 250;

/** The most it waits, after its last gesture, for the backend to tell the value it gave (ms):
 * an echo a long way behind (a busy screen) must not make it jump back to older values. */
export const GIVE_UP_MS = 1500;

/** The backend tells the value it was given when it stands this close to it (the values go from
 * 0 to 1, and a few are rounded on the way). */
const CLOSE = 0.005;

/** A control's value, and what tells it a gesture moved it or let go of it. */
export interface OwnValue {
  readonly current: WritableSignal<number>;
  moved(): void;
}

/**
 * A control's value: the backend's (`value`), but its own while it is `held` (grabbed) and after
 * each gesture until the backend has told the value it was given (at least `SETTLE_MS`, at most
 * `GIVE_UP_MS`), the backend's echoes of older values coming in between; the backend's again
 * after that, whatever it says then. Made in an injection context.
 */
export function ownValue(value: Signal<number>, held: () => boolean): OwnValue {
  let moving = false;
  let settled = true;
  let echoed = false;
  let given = 0;
  let settling: ReturnType<typeof setTimeout> | undefined;
  let giveUp: ReturnType<typeof setTimeout> | undefined;
  const told = (at: number) => Math.abs(at - given) <= CLOSE;
  const stop = () => {
    moving = false;
    clearTimeout(settling);
    clearTimeout(giveUp);
  };
  const current = linkedSignal<number, number>({
    source: value,
    computation: (now, before) => {
      if (!before || untracked(held)) return before ? before.value : now;
      if (!moving) return now;
      echoed ||= told(now);
      if (!settled || !echoed) return before.value;
      stop();
      return now;
    },
  });
  const release = () => {
    stop();
    if (!untracked(held)) current.set(untracked(value));
  };
  inject(DestroyRef).onDestroy(stop);
  return {
    current,
    moved() {
      moving = true;
      settled = false;
      given = untracked(current);
      echoed = told(untracked(value));
      clearTimeout(settling);
      clearTimeout(giveUp);
      settling = setTimeout(() => {
        settled = true;
        if (echoed) release();
      }, SETTLE_MS);
      giveUp = setTimeout(release, GIVE_UP_MS);
    },
  };
}
