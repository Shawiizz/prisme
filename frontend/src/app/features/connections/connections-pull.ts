import type {
  PortEnd,
  RigCable,
  Schematic,
  SchematicCable,
  SchematicPort,
} from '../../core/models/backend';
import { portIndex, portLabel } from './connections-model';

/** A cable the DJ holds by one end: a new one from a port, or one picked up from where it is
 * plugged, which then goes where it is dropped, or is cut. */
export interface Pull {
  /** The port the press began on. */
  grabbed: string;
  /** The port at the other end of the cable picked up, else `grabbed`. */
  anchor: string;
  /** The cable picked up. */
  lifted: SchematicCable | null;
  /** The ports it can be dropped on. */
  targets: readonly string[];
}

/** What letting go of a cable does. */
export type Outcome =
  | { kind: 'connect'; cable: RigCable; replaced: RigCable | null }
  | { kind: 'cut'; cable: RigCable }
  | { kind: 'none' };

/** The cables of a port, those of control aside: a control cable is Prisme's own. */
function cablesOn(schematic: Schematic, port: string): SchematicCable[] {
  return schematic.cables.filter((c) => c.cable && (c.from === port || c.to === port));
}

/** The cable that is alone on `port`, if one is. */
export function soleCable(schematic: Schematic, port: string): SchematicCable | null {
  const cables = cablesOn(schematic, port);
  return cables.length === 1 ? cables[0] : null;
}

/** What a press on `port` takes in hand. Where something plays from, a new cable, whatever is
 * plugged there already: it plays on as many ports as it is cabled to. Where a cable arrives, the
 * one that is alone on it, which can be put on a port the same as this one (this end moves) or the
 * same as the other end (the other end moves). Nothing for a port that has nowhere to go. */
export function beginPull(schematic: Schematic, port: string): Pull | null {
  const index = portIndex(schematic);
  const grabbed = index.get(port)?.port;
  if (!grabbed || grabbed.end.flow === 'control') return null;
  const lifted = grabbed.end.flow === 'sink' ? soleCable(schematic, port) : null;
  if (!lifted) {
    return grabbed.targets.length > 0
      ? { grabbed: port, anchor: port, lifted: null, targets: grabbed.targets }
      : null;
  }
  const anchor = lifted.from === port ? lifted.to : lifted.from;
  const targets = new Set([...(index.get(anchor)?.port.targets ?? []), ...grabbed.targets]);
  return { grabbed: port, anchor, lifted, targets: [...targets] };
}

/** The cable that joins two ports, whichever way round they are given. */
function joining(a: SchematicPort, b: SchematicPort): RigCable | null {
  if (a.end.flow === 'source' && b.end.flow === 'sink') {
    return { from: a.end.source, to: b.end.sink };
  }
  if (a.end.flow === 'sink' && b.end.flow === 'source') {
    return { from: b.end.source, to: a.end.sink };
  }
  return null;
}

/** Which end of a cable picked up stays where it is when it is put on a port of kind `onto`: the
 * other end if `onto` is of the kind of the end grabbed (that end moves), else the end grabbed
 * (the other end moves). */
export function staysAt(grabbed: PortEnd['flow'], onto: PortEnd['flow']): 'grabbed' | 'anchor' {
  return onto === grabbed ? 'anchor' : 'grabbed';
}

/** What letting go of `pull` over `target` (`null`: over nothing) does: a new cable between the
 * ports, the one picked up cut at the end that moved; or, over nothing, that one cut. */
export function dropOutcome(schematic: Schematic, pull: Pull, target: string | null): Outcome {
  const cut: Outcome = pull.lifted?.cable
    ? { kind: 'cut', cable: pull.lifted.cable }
    : { kind: 'none' };
  if (target === null || !pull.targets.includes(target)) return cut;
  if (target === pull.grabbed || target === pull.anchor) return { kind: 'none' };
  const index = portIndex(schematic);
  const grabbed = index.get(pull.grabbed)?.port;
  const anchor = index.get(pull.anchor)?.port;
  const onto = index.get(target)?.port;
  if (!grabbed || !anchor || !onto) return { kind: 'none' };
  const stays = staysAt(grabbed.end.flow, onto.end.flow) === 'anchor' ? anchor : grabbed;
  const cable = joining(stays, onto);
  if (!cable) return { kind: 'none' };
  const [from, to] = stays.end.flow === 'source' ? [stays.id, target] : [target, stays.id];
  if (schematic.cables.some((c) => c.from === from && c.to === to)) return { kind: 'none' };
  return { kind: 'connect', cable, replaced: pull.lifted?.cable ?? null };
}

/** What a cable is called: the port of Prisme it joins. */
export function cableName(schematic: Schematic, cable: SchematicCable): string {
  const index = portIndex(schematic);
  const ends = [cable.from, cable.to].flatMap((id) => index.get(id) ?? []);
  const ours = ends.find(({ node }) => node.kind === 'prisme') ?? ends[0];
  return ours ? portLabel(ours.node, ours.port) : '';
}
