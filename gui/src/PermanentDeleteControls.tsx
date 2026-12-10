import { useId, useRef, useState } from 'react';
import { get, mutate } from './api';
import { experiencesUrl, type CurrentExperience } from './experiences';
import './deletion.css';

type Reference = { collection: string; record_id: string };
type Outcome = { value: { status: 'deleted'; experience_id: string } | { status: 'referenced'; experience_id: string; references: Reference[] }; replayed: boolean };
const names: Record<string, string> = { experiences: 'Experience provenance', feedback: 'Feedback', traces: 'Retrieval Trace', conflicts: 'Conflict declaration', agent_reports: 'Agent Report', application_snapshots: 'Application Snapshot' };

/** Confirms permanent deletion separately from lifecycle removal and explains retained evidence. */
export function PermanentDeleteControls({ workspace, current, onDeleted, onChanged }: {
  workspace: string; current: CurrentExperience; onDeleted: () => void; onChanged: (value: CurrentExperience) => void;
}) {
  const id = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const attempt = useRef<{ token: string; requestId: string } | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [references, setReferences] = useState<Reference[]>([]);
  const url = `${experiencesUrl(workspace)}/${encodeURIComponent(current.experience.id)}`;

  async function remove() {
    if (busy) return;
    if (attempt.current?.token !== current.state_token) attempt.current = { token: current.state_token, requestId: crypto.randomUUID() };
    setBusy(true); setError(''); setReferences([]);
    try {
      const outcome = await mutate<Outcome>(`${url}/permanent-delete`, 'POST', { request_id: attempt.current.requestId, expected_state: attempt.current.token });
      if (outcome.value.status === 'deleted') {
        dialog.current?.close(); onDeleted();
      } else {
        setError('Permanent deletion refused: retained records reference this Experience. Use Remove Experience to set Retired and retain the evidence.');
        setReferences(outcome.value.references);
      }
    } catch (error) { setError((error as Error).message); }
    finally { setBusy(false); }
  }

  async function reload() {
    setBusy(true);
    try {
      onChanged(await get<CurrentExperience>(url));
      attempt.current = undefined; setError(''); setReferences([]);
      dialog.current?.close();
    } catch (error) { setError((error as Error).message); }
    finally { setBusy(false); }
  }

  return <section className="permanent-delete" aria-labelledby={`${id}-section`}>
    <h3 id={`${id}-section`}>Permanent deletion</h3>
    <p>Delete an unreferenced Experience and its local edit history permanently. For ordinary removal, use Remove Experience to set Retired.</p>
    <button type="button" onClick={() => dialog.current?.showModal()}>Permanently delete Experience</button>
    <dialog ref={dialog} aria-labelledby={`${id}-heading`} aria-describedby={`${id}-description`}>
      <h1 id={`${id}-heading`}>Permanently delete Experience?</h1>
      <p id={`${id}-description`}>Delete <strong>{current.experience.title}</strong> and its local edit history? This cannot be undone. Retained evidence is checked again when you confirm.</p>
      <p><code>{current.experience.id}</code></p>
      <form method="dialog"><button autoFocus type="submit">Keep Experience</button></form>
      <button type="button" disabled={busy || references.length > 0} onClick={remove}>{busy ? 'Checking and deleting…' : 'Delete permanently'}</button>
      {error && <>
        <p role="alert" className="error">{error}</p>
        {references.length > 0 && <ul>{references.map(reference => <li key={`${reference.collection}/${reference.record_id}`}>{names[reference.collection] ?? reference.collection}: <code>{reference.record_id}</code></li>)}</ul>}
        <p>For an uncertain result, retry this same deletion. Reload to review the latest Experience before making a new decision.</p>
        <button type="button" disabled={busy} onClick={reload}>Reload before reconsidering</button>
      </>}
    </dialog>
  </section>;
}
