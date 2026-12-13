import { Select } from './Select';
import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { get, mutate, requestAttempt } from './api';
import { BundleInspector } from './BundleInspector';
import { bundlesUrl, pinKey, type BundleReference, type BundleVersion } from './bundles';
import { experiencesUrl, type CurrentExperience } from './experiences';
import './bundles.css';

const supportsStyledOptions = CSS.supports('(appearance: base-select) and selector(::picker(select))');

type Row = { key: string; value: string };
type Outcome = { value: CurrentExperience; replayed: boolean };

/** Saves the complete exact pin set with meaningful context, a captured token, and durable retry identity. */
export function PinControls({ workspace, current, onChanged }: {
  workspace: string; current: CurrentExperience; onChanged: (value: CurrentExperience) => void;
}) {
  const id = useId();
  const [base, setBase] = useState(current);
  const [rows, setRows] = useState<Row[]>(() => current.experience.bundle_references.map(reference => ({ key: crypto.randomUUID(), value: pinKey(reference) })));
  const [versions, setVersions] = useState<BundleVersion[]>([]);
  const [catalogError, setCatalogError] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [inspected, setInspected] = useState<BundleReference>();
  const [reason, setReason] = useState('');
  const [summary, setSummary] = useState('');
  const [feedback, setFeedback] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const attempt = useRef<ReturnType<typeof requestAttempt>>(undefined);
  const url = `${experiencesUrl(workspace)}/${encodeURIComponent(current.experience.id)}`;

  useEffect(() => {
    const abort = new AbortController();
    setCatalogError('');
    get<BundleVersion[]>(bundlesUrl(workspace), abort.signal).then(setVersions).catch(error => { if (!abort.signal.aborted) setCatalogError(error.message); });
    return () => abort.abort();
  }, [workspace, refresh]);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    if (!reason.trim() || !summary.trim()) {
      setError('Enter a nonblank reason and summary for this meaningful pin change.');
      (event.currentTarget.elements.namedItem(!reason.trim() ? 'reason' : 'summary') as HTMLTextAreaElement).focus();
      return;
    }
    const references = rows.map(row => versions.find(value => pinKey(value.reference) === row.value)?.reference);
    if (references.some(value => !value)) { setError('Select an available exact published version for every pin.'); return; }
    const input = { expected_state: base.state_token, references, context: { reason, summary, triggering_feedback: feedback.trim() || null } };
    attempt.current = requestAttempt(attempt.current, input);
    setBusy(true); setError(''); setMessage('');
    try {
      const result = await mutate<Outcome>(`${url}/pins`, 'POST', { ...input, request_id: attempt.current.requestId });
      setBase(result.value); onChanged(result.value);
      setRows(result.value.experience.bundle_references.map(reference => ({ key: crypto.randomUUID(), value: pinKey(reference) })));
      setReason(''); setSummary(''); setFeedback(''); setMessage('Bundle pins saved.'); attempt.current = undefined;
    } catch (error) { setError((error as Error).message); }
    finally { setBusy(false); }
  }

  async function reload() {
    setBusy(true);
    try {
      const value = await get<CurrentExperience>(url);
      setBase(value); onChanged(value); attempt.current = undefined; setError('');
      setMessage('Current pin context reloaded. Review your proposed pins and reason before saving.');
    } catch (error) { setError((error as Error).message); }
    finally { setBusy(false); }
  }

  return <section className="bundle-controls">
    <form aria-labelledby={`${id}-heading`} action={`${url}/pins`} method="post" onSubmit={submit}>
      <h3 id={`${id}-heading`}>Maintain Bundle pins</h3>
      <p>Pin changes are meaningful revisions. Published versions stay exact until explicitly changed.</p>
      <p>Current persisted pins:</p>
      {current.experience.bundle_references.length ? <ul>{current.experience.bundle_references.map(reference => <li key={pinKey(reference)}><button type="button" onClick={() => setInspected(reference)}>Inspect pinned {reference.version}</button> <code>{reference.id}</code></li>)}</ul> : <p>No pinned Bundle versions.</p>}
      <fieldset disabled={busy}>
        <legend>Proposed complete pin set</legend>
        {rows.map((row, index) => <div className="pin-row" key={row.key}>
          <label htmlFor={`${id}-${row.key}`}>Pinned version {index + 1}</label>
          <Select id={`${id}-${row.key}`} name={`pin_${index}`} required value={row.value} onChange={event => setRows(rows.map(value => value.key === row.key ? { ...value, value: event.target.value } : value))}>
            <option value="">Choose an exact published version</option>
            {row.value && !versions.some(value => pinKey(value.reference) === row.value) && <option value={row.value}>{row.value} (unavailable)</option>}
            {versions.map(({ reference, name }) => {
              const label = `${name} · ${reference.version}`;
              const fullLabel = `${label} · ${reference.id}`;
              return <option key={pinKey(reference)} value={pinKey(reference)} data-id={reference.id} aria-label={fullLabel}>
                {supportsStyledOptions ? label : fullLabel}
              </option>;
            })}
          </Select>
          <div className="pin-actions"><button type="button" disabled={!versions.some(value => pinKey(value.reference) === row.value)} onClick={() => setInspected(versions.find(value => pinKey(value.reference) === row.value)!.reference)}>Inspect proposed pin {index + 1}</button><button type="button" onClick={() => setRows(rows.filter(value => value.key !== row.key))}>Remove pin {index + 1}</button></div>
        </div>)}
        <button type="button" onClick={() => setRows([...rows, { key: crypto.randomUUID(), value: '' }])}>Add Bundle pin</button>
        <label htmlFor={`${id}-reason`}>Pin change reason (required)</label><textarea id={`${id}-reason`} name="reason" required rows={3} value={reason} onChange={event => setReason(event.target.value)} />
        <label htmlFor={`${id}-summary`}>Pin change summary (required)</label><textarea id={`${id}-summary`} name="summary" required rows={2} value={summary} onChange={event => setSummary(event.target.value)} />
        <label htmlFor={`${id}-feedback`}>Triggering Feedback identity (optional)</label><input id={`${id}-feedback`} name="triggering_feedback" value={feedback} spellCheck={false} autoCapitalize="none" onChange={event => setFeedback(event.target.value)} />
        <button type="submit">{busy ? 'Saving pins…' : 'Save Bundle pins'}</button>
      </fieldset>
      {error && <><p role="alert" className="error">{error}</p><p>Retry the same decision if the result is uncertain. Reload to review intervening changes while retaining this proposal.</p><button type="button" disabled={busy} onClick={reload}>Reload current pins context</button></>}
      {message && <p role="status">{message}</p>}
    </form>
    <button type="button" onClick={() => setRefresh(value => value + 1)}>Refresh published versions</button>
    {catalogError && <p role="alert" className="error">{catalogError}</p>}
    {inspected && <BundleInspector key={pinKey(inspected)} versions={versions} reference={inspected} />}
  </section>;
}
