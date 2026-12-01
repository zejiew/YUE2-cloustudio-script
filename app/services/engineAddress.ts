/**
 * The engine the studio makes songs on: this computer's, or another one's.
 *
 * An engine on another computer is what a laptop without a graphics card uses:
 * the songs are made where the card is, and the window here only asks. The
 * service keeps the address, so the choice outlives the window and every screen
 * follows it - the frontend never talks to the engine itself.
 */

import { apiUrl } from './apiBase';

export interface EngineAddressStatus {
  /** The address in effect now. */
  url: string;
  /** What Settings saved; null when nothing was saved. */
  saved: string | null;
  /** Whether the engine is another computer's. */
  remote: boolean;
  /** The address of this computer's engine, for the "use this one" button. */
  localDefault: string;
  /** Where the address came from: settings, environment, or the default. */
  source: 'settings' | 'environment' | 'default';
}

export interface EngineProbe {
  ok: boolean;
  kind: 'engine' | 'other' | 'unreachable' | 'timeout' | 'props' | 'address' | 'network';
  target: string;
  detail: string;
  model?: unknown;
  vae?: unknown;
  context?: unknown;
}

/** The address as the service will read it: trimmed, without a trailing slash. */
export function normaliseEngineAddress(input: string): string {
  return input.trim().replace(/\/+$/, '');
}

/**
 * Whether a typed address is one the service would accept. Checked here so the
 * button can say why before a round trip, and so a pasted address with a path
 * is corrected rather than refused.
 */
export function isEngineAddress(input: string): boolean {
  const address = normaliseEngineAddress(input);
  if (!/^https?:\/\//i.test(address)) return false;
  const host = address.replace(/^https?:\/\//i, '').split('/')[0];
  if (!host) return false;
  return true;
}

export async function fetchEngineAddress(): Promise<EngineAddressStatus | null> {
  const response = await fetch(apiUrl('/v1/engine/address'));
  if (!response.ok) return null;
  return (await response.json()) as EngineAddressStatus;
}

export async function saveEngineAddress(address: string): Promise<EngineAddressStatus> {
  const response = await fetch(apiUrl('/v1/engine/address'), {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ address: normaliseEngineAddress(address) || null }),
  });
  const answer = await response.json().catch(() => null);
  if (!response.ok) throw new Error(answer?.error || `HTTP ${response.status}`);
  return answer as EngineAddressStatus;
}

/** Asks an address whether a `yue-server` answers there, without saving it. */
export async function testEngineAddress(address: string): Promise<EngineProbe> {
  try {
    const response = await fetch(apiUrl('/v1/engine/address/test'), {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ address: normaliseEngineAddress(address) }),
    });
    if (!response.ok) {
      const answer = await response.json().catch(() => null);
      return { ok: false, kind: 'network', target: address, detail: answer?.error || `HTTP ${response.status}` };
    }
    return (await response.json()) as EngineProbe;
  } catch (reason) {
    return { ok: false, kind: 'network', target: address, detail: reason instanceof Error ? reason.message : String(reason) };
  }
}
