import { useEffect, useRef, useState, type FormEvent } from 'react';
import { get, mutate, workspaceUrl, type RegistryListing, type WorkspaceContext } from './api';

/** Manages shared registrations while keeping every browser and the CLI selection independent. */
export function WorkspaceChooser() {
  const [listing, setListing] = useState<RegistryListing>();
  const [error, setError] = useState('');
  const [revision, setRevision] = useState(0);
  const [mode, setMode] = useState<'initialize' | 'register'>();
  const [name, setName] = useState('');
  const [path, setPath] = useState('');
  const [busy, setBusy] = useState(false);
  const [operationError, setOperationError] = useState('');
  const [removing, setRemoving] = useState<string>();
  const [notice, setNotice] = useState('');
  const errorRef = useRef<HTMLParagraphElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    document.title = 'Choose a workspace · Daedamnesis';
    const abort = new AbortController();
    setError('');
    get<RegistryListing>('/api/workspaces', abort.signal).then(setListing).catch(error => {
      if (!abort.signal.aborted) setError(error.message);
    });
    return () => abort.abort();
  }, [revision]);
  useEffect(() => { if (mode) nameRef.current?.focus(); }, [mode]);
  useEffect(() => { if (operationError) errorRef.current?.focus(); }, [operationError]);

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setBusy(true);
    setOperationError('');
    try {
      const context = await mutate<WorkspaceContext>(`/api/workspaces/${mode}`, 'POST', { name, path });
      location.assign(workspaceUrl(context.name, context.path));
    } catch (error) {
      setOperationError((error as Error).message);
      setBusy(false);
    }
  };
  const remove = async (name: string) => {
    setBusy(true);
    setOperationError('');
    try {
      const context = await mutate<WorkspaceContext>(`/api/workspaces/${encodeURIComponent(name)}/registration`, 'DELETE');
      setListing(await get<RegistryListing>('/api/workspaces'));
      setRemoving(undefined);
      setNotice(`Removed registration ${context.name}. Its data remains at ${context.path}.`);
    } catch (error) { setOperationError((error as Error).message); }
    finally { setBusy(false); }
  };

  return <main className="chooser">
    <div className="eyebrow">YOUR KNOWLEDGE COLLECTIONS</div>
    <div className="heading-row"><h1 id="content" tabIndex={-1}>Choose a workspace</h1><button disabled={busy} onClick={() => setRevision(x => x + 1)}>Refresh registry</button></div>
    <p className="intro">Open a collection to start reviewing its context. Each window keeps its own workspace.</p>
    <div className="registry-actions">
      <button disabled={busy} aria-expanded={mode === 'initialize'} aria-controls="registration-form" onClick={() => { setMode('initialize'); setOperationError(''); }}>Initialize new workspace</button>
      <button disabled={busy} aria-expanded={mode === 'register'} aria-controls="registration-form" onClick={() => { setMode('register'); setOperationError(''); }}>Register existing workspace</button>
    </div>
    {mode && <form id="registration-form" className="registration-form" aria-labelledby="registration-heading" method="post" action={`/api/workspaces/${mode}`} onSubmit={submit}>
      <h2 id="registration-heading">{mode === 'initialize' ? 'Initialize a new empty workspace' : 'Register an initialized workspace'}</h2>
      <p>{mode === 'initialize' ? 'Choose a missing or empty directory. Initialization creates the workspace, registers it and opens it in this window.' : 'Choose an existing initialized directory. Registration preserves its Experiences, Bundles and evidence.'}</p>
      <label htmlFor="registry-name">Registry name (required)</label>
      <p className="field-hint" id="name-help">A unique name without spaces or control characters; cannot start with a hyphen.</p>
      <input ref={nameRef} id="registry-name" name="name" required aria-describedby="name-help" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={name} disabled={busy} onChange={event => { setName(event.target.value); setOperationError(''); }} />
      <label htmlFor="registry-path">Absolute directory path (required)</label>
      <p className="field-hint" id="path-help">Enter the full local directory path on this computer.</p>
      <input id="registry-path" name="path" required aria-describedby="path-help" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={path} disabled={busy} onChange={event => { setPath(event.target.value); setOperationError(''); }} />
      <div className="registry-actions">
        <button type="submit" disabled={busy}>{busy ? 'Saving…' : mode === 'initialize' ? 'Initialize and open' : 'Register and open'}</button>
        <button type="button" disabled={busy} onClick={() => { setMode(undefined); setOperationError(''); }}>Cancel</button>
      </div>
    </form>}
    {operationError && <p ref={errorRef} tabIndex={-1} role="alert" className="error">{operationError}</p>}
    {notice && <p role="status">{notice}</p>}
    {error && <p role="alert" className="error">{error}</p>}
    {!listing && !error && <p>Loading registered workspaces…</p>}
    {listing && <>
      <div className="workspace-grid">
        {listing.workspaces.map(workspace => <article className="workspace-card" key={workspace.name}>
          <div className="card-top"><span className="workspace-symbol" aria-hidden="true">W</span>{workspace.current && <span className="badge">CLI saved selection</span>}</div>
          <h2><a href={workspaceUrl(workspace.name, workspace.path)} aria-label={`Open ${workspace.name}`}>{workspace.name}<span aria-hidden="true"> →</span></a></h2>
          <p>Registered local workspace</p>
          <code className="workspace-path">{workspace.path}</code>
          {removing === workspace.name ? <div className="unregister-confirmation">
            <p>Experiences, Bundles and evidence remain on disk.</p>
            <p>The CLI saved workspace remains unchanged. You can register this directory again.</p>
            <div className="registry-actions">
              <button disabled={busy} onClick={() => remove(workspace.name)} aria-label={`Confirm removal ${workspace.name}`}>Remove registration</button>
              <button disabled={busy} onClick={() => { setRemoving(undefined); document.getElementById(`remove-${workspace.name}`)?.focus(); }}>Keep registration</button>
            </div>
          </div> : null}
          <button id={`remove-${workspace.name}`} className="unregister-trigger" disabled={busy} aria-expanded={removing === workspace.name} onClick={() => { setRemoving(workspace.name); setOperationError(''); }} aria-label={`Remove registration ${workspace.name}`}>Remove registration</button>
        </article>)}
      </div>
      {listing.workspaces.length === 0 && <div className="empty"><h2>No registered workspaces</h2><p>Initialize a new workspace or register an existing directory to begin.</p></div>}
      <div className="chooser-note"><p>Uses the same registry as <code>ddm workspace list</code>. GUI registration, removal and navigation keep your CLI saved workspace unchanged.</p>
        <details><summary>Register a workspace with the CLI</summary><pre><code>{'ddm --workspace PATH init\nddm workspace add NAME PATH'}</code></pre></details>
      </div>
    </>}
  </main>;
}
