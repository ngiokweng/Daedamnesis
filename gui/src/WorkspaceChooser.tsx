import { ArrowUpRight, ChevronDown, FolderInput, FolderOpen, LayoutGrid, List, Plus, RefreshCw, Search, Terminal, Unlink } from 'lucide-react';
import './chooser.css';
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
  const [search, setSearch] = useState('');
  const [view, setView] = useState<'grid' | 'list'>('grid');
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

  const term = search.trim().toLowerCase();
  const results = listing?.workspaces.filter(({ name, path }) =>
    name.toLowerCase().includes(term) || path.toLowerCase().includes(term)
  ) ?? [];

  return <main className="chooser">
    <div className="heading-row">
      <h1 id="content" tabIndex={-1}>Choose a workspace</h1>
      <div className="registry-actions">
        <button disabled={busy} aria-label="Register existing workspace" aria-expanded={mode === 'register'} aria-controls="registration-form" onClick={() => { setMode('register'); setOperationError(''); }}><FolderInput />Register existing</button>
        <button className="primary" disabled={busy} aria-label="Initialize new workspace" aria-expanded={mode === 'initialize'} aria-controls="registration-form" onClick={() => { setMode('initialize'); setOperationError(''); }}><Plus />New workspace</button>
      </div>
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
        <button type="submit" className="primary" disabled={busy}>{busy ? 'Saving…' : mode === 'initialize' ? 'Initialize and open' : 'Register and open'}</button>
        <button type="button" disabled={busy} onClick={() => { setMode(undefined); setOperationError(''); }}>Cancel</button>
      </div>
    </form>}
    {operationError && <p ref={errorRef} tabIndex={-1} role="alert" className="error">{operationError}</p>}
    {notice && <p role="status">{notice}</p>}
    <div className="registry-toolbar">
      <div className="search-field">
        <Search aria-hidden="true" />
        <input type="search" value={search} aria-label="Search workspaces" placeholder="Search by name or path" onChange={event => { setSearch(event.target.value); setRemoving(undefined); }} />
      </div>
      <span className="registry-count" aria-live="polite">{listing && `${results.length} ${results.length === 1 ? 'workspace' : 'workspaces'}`}</span>
      <button className="icon-button" disabled={busy} title="Refresh registry" aria-label="Refresh registry" onClick={() => setRevision(x => x + 1)}><RefreshCw /></button>
      <div className="segmented" role="group" aria-label="Workspace layout">
        <button aria-label="Grid view" title="Grid view" aria-pressed={view === 'grid'} onClick={() => setView('grid')}><LayoutGrid /></button>
        <button aria-label="List view" title="List view" aria-pressed={view === 'list'} onClick={() => setView('list')}><List /></button>
      </div>
    </div>
    {error && <p role="alert" className="error">{error}</p>}
    {!listing && !error && <p>Loading registered workspaces…</p>}
    {listing && <>
      <div className={`workspace-grid ${view === 'list' ? 'list-view' : ''}`}>
        {results.map(workspace => <article className="workspace-card" key={workspace.name}>
          <div className="folder-symbol" aria-hidden="true"><FolderOpen /></div>
          <div className="card-title">
            <h2><a href={workspaceUrl(workspace.name, workspace.path)} aria-label={`Open ${workspace.name}`}>{workspace.name}<ArrowUpRight /></a></h2>
            {workspace.current && <span className="badge cli-badge"><Terminal />CLI saved selection</span>}
          </div>
          <code className="workspace-path">{workspace.path}</code>
          <button id={`remove-${workspace.name}`} className="icon-button unregister-trigger" title="Remove registration" disabled={busy} aria-expanded={removing === workspace.name} onClick={() => { setRemoving(workspace.name); setOperationError(''); }} aria-label={`Remove registration ${workspace.name}`}><Unlink /></button>
          {removing === workspace.name ? <div className="unregister-confirmation">
            <p>Experiences, Bundles and evidence remain on disk.</p>
            <p>The CLI saved workspace remains unchanged. You can register this directory again.</p>
            <div className="registry-actions">
              <button className="danger" disabled={busy} onClick={() => remove(workspace.name)} aria-label={`Confirm removal ${workspace.name}`}>Remove registration</button>
              <button disabled={busy} onClick={() => { setRemoving(undefined); document.getElementById(`remove-${workspace.name}`)?.focus(); }}>Keep registration</button>
            </div>
          </div> : null}
        </article>)}
      </div>
      {listing.workspaces.length === 0 && <div className="empty"><FolderOpen /><h2>No registered workspaces</h2></div>}
      {listing.workspaces.length > 0 && !results.length && <div className="empty"><Search /><h2>No matching workspaces</h2><button onClick={() => setSearch('')}>Clear search</button></div>}
      <details className="chooser-note">
        <summary><Terminal /><span>Register a workspace with the CLI</span><ChevronDown /></summary>
        <pre><code>{'ddm --workspace PATH init\nddm workspace add NAME PATH'}</code></pre>
      </details>
    </>}
  </main>;
}
