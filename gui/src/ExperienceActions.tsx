import { Archive, ArchiveRestore, Trash2 } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { mutate, requestAttempt } from './api';
import { experiencesUrl, type CurrentExperience } from './experiences';

/** Keeps routine removal reversible and reserves permanent deletion for retired records. */
export function ExperienceActions({ workspace, current, onRemoved }: {
  workspace: string; current: CurrentExperience; onRemoved: () => void;
}) {
  const { experience, state_token } = current;
  const retired = experience.lifecycle === 'retired';
  const dialog = useRef<HTMLDialogElement>(null);
  const heading = useId();
  const [action, setAction] = useState<'Retire' | 'Restore' | 'Delete permanently'>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const request = useRef<ReturnType<typeof requestAttempt>>(undefined);

  function open(name: typeof action) {
    setAction(name);
    setError('');
  }

  useEffect(() => { if (action) dialog.current?.showModal(); }, [action]);

  async function confirm(form: FormData) {
    const deleting = action === 'Delete permanently';
    const input = deleting ? { expected_state: state_token } : {
      expected_state: state_token, target: retired ? 'active' : 'retired', reason: form.get('reason'),
    };
    request.current = requestAttempt(request.current, input);
    setBusy(true);
    setError('');
    try {
      const url = `${experiencesUrl(workspace)}/${experience.id}/${deleting ? 'permanent-delete' : 'lifecycle'}`;
      const result = await mutate<{ value: { status?: string } }>(url, 'POST', { ...input, request_id: request.current.requestId });
      if (result.value.status === 'referenced') {
        setError('Other records still refer to this experience. Its content and history have been kept.');
        return;
      }
      dialog.current?.close();
      onRemoved();
    } catch (error) { setError((error as Error).message); }
    finally { setBusy(false); }
  }

  return <>
    <button className="icon-button" title={retired ? 'Restore' : 'Retire'} aria-label={retired ? 'Restore' : 'Retire'}
      onClick={() => open(retired ? 'Restore' : 'Retire')}>{retired ? <ArchiveRestore /> : <Archive />}</button>
    {retired && <button className="icon-button" title="Delete permanently" aria-label="Delete permanently"
      onClick={() => open('Delete permanently')}><Trash2 /></button>}
    <dialog ref={dialog} onClose={() => setAction(undefined)} aria-labelledby={heading} onCancel={event => { if (busy) event.preventDefault(); }}>
      <h2 id={heading}>{action} “{experience.title}”?</h2>
      <form key={action} onSubmit={event => { event.preventDefault(); void confirm(new FormData(event.currentTarget)); }}>
        {action === 'Delete permanently' ? <p>This also deletes the edit history and cannot be undone.</p> : <>
          <p>{retired ? 'AI agents can use it again.' : 'Move to Retired and keep all usage history.'}</p>
          <label>Reason<input name="reason" required /></label>
        </>}
        {error && <p role="alert" className="error">{error}</p>}
        <div className="actions">
          <button autoFocus type="button" disabled={busy} onClick={() => dialog.current?.close()}>Cancel</button>
          <button className={action === 'Delete permanently' ? 'danger' : 'primary'} disabled={busy}>{action}</button>
        </div>
      </form>
    </dialog>
  </>;
}
