import { useId, useRef, useState, type FormEvent } from 'react';
import { get, mutate } from './api';
import { experiencesUrl, type CurrentExperience, type Lifecycle } from './experiences';
import './lifecycle.css';

type Outcome = { value: CurrentExperience; replayed: boolean };

/** Maintains lifecycle with a required reason and preserves the request identity for an uncertain retry. */
export function LifecycleControls({ workspace, current, onChanged }: {
  workspace: string; current: CurrentExperience; onChanged: (value: CurrentExperience) => void;
}) {
  const id = useId();
  const [target, setTarget] = useState<Lifecycle>(current.experience.lifecycle);
  const [reason, setReason] = useState('');
  const [invalidReason, setInvalidReason] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const attempt = useRef<{ payload: string; requestId: string } | undefined>(undefined);
  const url = `${experiencesUrl(workspace)}/${encodeURIComponent(current.experience.id)}`;

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const reasonInput = event.currentTarget.elements.namedItem('reason') as HTMLTextAreaElement;
    if (!reason.trim()) {
      setInvalidReason(true);
      reasonInput.focus();
      return;
    }
    const submitter = (event.nativeEvent as SubmitEvent).submitter as HTMLButtonElement | null;
    const next = submitter?.value === 'retired' ? 'retired' : target;
    const input = { expected_state: current.state_token, target: next, reason };
    const payload = JSON.stringify(input);
    // A lost response can follow a durable commit. Retrying this exact decision must replay it.
    if (attempt.current?.payload !== payload) attempt.current = { payload, requestId: crypto.randomUUID() };
    setBusy(true);
    setError('');
    setMessage('');
    try {
      const outcome = await mutate<Outcome>(`${url}/lifecycle`, 'POST', { ...input, request_id: attempt.current.requestId });
      onChanged(outcome.value);
      setTarget(outcome.value.experience.lifecycle);
      setReason('');
      setMessage(`Lifecycle saved as ${outcome.value.experience.lifecycle}.`);
      attempt.current = undefined;
    } catch (error) {
      setError((error as Error).message);
    } finally { setBusy(false); }
  }

  async function reload() {
    setBusy(true);
    try {
      onChanged(await get<CurrentExperience>(url));
      attempt.current = undefined;
      setError('');
      setMessage('Current Experience reloaded. Review your proposed lifecycle and reason before saving.');
    } catch (error) { setError((error as Error).message); }
    finally { setBusy(false); }
  }

  return <form className="lifecycle-controls" aria-labelledby={`${id}-heading`} action={`${url}/lifecycle`} method="post" onSubmit={submit}>
    <h3 id={`${id}-heading`}>Maintain lifecycle</h3>
    <fieldset disabled={busy}>
      <legend>Set lifecycle</legend>
      <div className="lifecycle-options">{(['active', 'deprecated', 'retired'] as const).map(state => <label key={state}>
        <input type="radio" name="target" value={state} checked={target === state} onChange={() => setTarget(state)} />
        {state.charAt(0).toUpperCase() + state.slice(1)}
      </label>)}</div>
      <label htmlFor={`${id}-reason`}>Reason (required)</label>
      <textarea id={`${id}-reason`} name="reason" required rows={3} value={reason} aria-invalid={invalidReason} aria-describedby={invalidReason ? `${id}-reason-error` : undefined}
        onInvalid={() => setInvalidReason(true)}
        onBlur={event => setInvalidReason(event.currentTarget.matches(':user-invalid'))}
        onChange={event => { setReason(event.target.value); if (event.target.value.trim()) setInvalidReason(false); }} />
      {invalidReason && <p className="error" id={`${id}-reason-error`}>A reason is required.</p>}
      <p className="lifecycle-help">Remove sets Retired and retains content, maintenance history, and evidence. Retired Experiences remain available in the management list.</p>
      <div className="lifecycle-actions">
        <button type="submit">{busy ? 'Saving…' : 'Save lifecycle'}</button>
        <button type="submit" name="action" value="retired" disabled={current.experience.lifecycle === 'retired'}>Remove Experience</button>
      </div>
    </fieldset>
    {error && <><p className="error" role="alert">{error}</p><p>Retry the same action if its result is uncertain, or reload and review the current Experience.</p><button type="button" disabled={busy} onClick={reload}>Reload current Experience</button></>}
    {message && <p role="status">{message}</p>}
  </form>;
}
