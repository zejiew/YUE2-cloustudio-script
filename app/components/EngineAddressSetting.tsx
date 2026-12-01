import React, { useEffect, useState } from 'react';
import { Check, Loader2, Monitor, Server, X } from 'lucide-react';
import { useI18n } from '../context/I18nContext';
import {
  fetchEngineAddress,
  isEngineAddress,
  saveEngineAddress,
  testEngineAddress,
  type EngineAddressStatus,
  type EngineProbe,
} from '../services/engineAddress';

/**
 * Where the songs are made: on this computer, or on another one.
 *
 * A laptop without a graphics card points this at the machine that has one.
 * The address is the service's, not the window's, so the choice outlives the
 * window and every screen follows it. Nothing is saved before the address has
 * answered as a `yue-server`: saving a wrong one would leave the studio
 * pointing at nothing with no way back but the file.
 *
 * The local engine's own launch options are not shown while a remote one is
 * set: they are flags of a process this computer is not running.
 */

const INPUT =
  'w-full rounded-lg border-2 border-zinc-300 bg-white px-3 py-2 font-mono text-xs text-zinc-900 outline-hidden focus:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-800 dark:text-white';

const BUTTON =
  'shrink-0 rounded-md border border-zinc-200 px-3 py-1.5 text-xs font-medium hover:border-pink-400 hover:text-pink-600 disabled:opacity-50 dark:border-white/10';

export const EngineAddressSetting: React.FC = () => {
  const { t } = useI18n();
  const tt = t as unknown as (key: string) => string;
  const [status, setStatus] = useState<EngineAddressStatus | null>(null);
  const [typed, setTyped] = useState('');
  const [probe, setProbe] = useState<EngineProbe | null>(null);
  const [busy, setBusy] = useState<'test' | 'save' | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void fetchEngineAddress().then(answer => {
      setStatus(answer);
      if (answer) setTyped(answer.saved ?? '');
    });
  }, []);

  if (!status) return null;

  const valid = typed.trim() === '' || isEngineAddress(typed);
  const looksLikeCurrent = typed.trim() === '' ? !status.remote : status.saved === typed.trim().replace(/\/+$/, '');

  const run = async (what: 'test' | 'save') => {
    setError(null);
    setProbe(null);
    if (!valid) {
      setError(tt('engineAddressInvalid'));
      return;
    }
    setBusy(what);
    try {
      if (what === 'test') {
        const answer = await testEngineAddress(typed);
        setProbe(answer);
        if (!answer.ok) setError(answer.detail);
      } else {
        const answer = await saveEngineAddress(typed);
        setStatus(answer);
        setTyped(answer.saved ?? '');
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="space-y-2">
      <span className="flex items-center gap-2 text-sm font-semibold text-zinc-900 dark:text-white">
        {status.remote ? <Server size={14} aria-hidden="true" /> : <Monitor size={14} aria-hidden="true" />}
        {tt('engineAddress')}
      </span>
      <p className="text-xs text-zinc-500 dark:text-zinc-400">{tt('engineAddressHint')}</p>

      <div className="space-y-1.5 rounded-lg border border-zinc-200 p-2 text-xs dark:border-white/10">
        <div className="flex items-center gap-2">
          <span className="shrink-0 text-zinc-500">{tt('engineAddressNow')}</span>
          <code className="min-w-0 flex-1 truncate font-mono text-zinc-800 dark:text-zinc-100">{status.url}</code>
          <span className={status.remote ? 'shrink-0 rounded bg-indigo-100 px-1.5 py-0.5 text-indigo-700 dark:bg-indigo-950 dark:text-indigo-300' : 'shrink-0 rounded bg-zinc-100 px-1.5 py-0.5 text-zinc-600 dark:bg-white/10 dark:text-zinc-300'}>
            {status.remote ? tt('engineAddressRemote') : tt('engineAddressLocal')}
          </span>
        </div>
        {status.source === 'environment' && (
          <p className="text-amber-600 dark:text-amber-300">{tt('engineAddressFromEnv')}</p>
        )}
      </div>

      <label className="block space-y-1">
        <span className="text-xs text-zinc-500">{tt('engineAddressLabel')}</span>
        <input
          value={typed}
          onChange={event => {
            setTyped(event.target.value);
            setProbe(null);
            setError(null);
          }}
          placeholder={status.localDefault}
          spellCheck={false}
          className={INPUT}
        />
      </label>
      <p className="text-[11px] text-zinc-500 dark:text-zinc-400">{tt('engineAddressBlankHint').replace('{local}', status.localDefault)}</p>

      <div className="flex flex-wrap items-center gap-2">
        <button type="button" disabled={busy !== null || !valid || typed.trim() === ''} onClick={() => void run('test')} className={BUTTON}>
          {busy === 'test' ? <Loader2 size={12} className="inline animate-spin" aria-hidden="true" /> : null} {tt('engineAddressTest')}
        </button>
        <button type="button" disabled={busy !== null || !valid || looksLikeCurrent} onClick={() => void run('save')} className={BUTTON}>
          {busy === 'save' ? <Loader2 size={12} className="inline animate-spin" aria-hidden="true" /> : null} {tt('engineAddressSave')}
        </button>
        {status.remote && (
          <button type="button" disabled={busy !== null} onClick={() => { setTyped(''); setProbe(null); setError(null); }} className={BUTTON}>
            {tt('engineAddressUseLocal')}
          </button>
        )}
      </div>

      {probe?.ok && (
        <p className="flex items-center gap-1 text-xs text-emerald-600 dark:text-emerald-400">
          <Check size={12} aria-hidden="true" /> {tt('engineAddressAnswered')}
        </p>
      )}
      {error && (
        <p className="flex items-start gap-1 text-xs text-rose-600 dark:text-rose-300">
          <X size={12} className="mt-0.5 shrink-0" aria-hidden="true" /> <span>{error}</span>
        </p>
      )}
      <p className="text-[11px] text-zinc-500 dark:text-zinc-400">{tt('engineAddressRestartHint')}</p>
    </div>
  );
};
