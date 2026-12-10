import { useEffect, useState } from 'react';
import { get, workspaceUrl, type RegistryListing } from './api';

/** Lists the existing CLI registry without changing its saved selection. */
export function WorkspaceChooser() {
  const [listing, setListing] = useState<RegistryListing>();
  const [error, setError] = useState('');
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    document.title = 'Choose a workspace · Daedamnesis';
    const abort = new AbortController();
    setError('');
    get<RegistryListing>('/api/workspaces', abort.signal).then(setListing).catch(error => {
      if (!abort.signal.aborted) setError(error.message);
    });
    return () => abort.abort();
  }, [revision]);

  return <main className="chooser">
    <div className="eyebrow">YOUR KNOWLEDGE COLLECTIONS</div>
    <div className="heading-row"><h1 id="content" tabIndex={-1}>Choose a workspace</h1><button onClick={() => setRevision(x => x + 1)}>Refresh registry</button></div>
    <p className="intro">Open a collection to start reviewing its context. Each window keeps its own workspace.</p>
    {error && <p role="alert" className="error">{error}</p>}
    {!listing && !error && <p>Loading registered workspaces…</p>}
    {listing && <>
      <div className="workspace-grid">
        {listing.workspaces.map(workspace => <article className="workspace-card" key={workspace.name}>
          <div className="card-top"><span className="workspace-symbol" aria-hidden="true">W</span>{workspace.current && <span className="badge">CLI saved selection</span>}</div>
          <h2><a href={workspaceUrl(workspace.name)} aria-label={`Open ${workspace.name}`}>{workspace.name}<span aria-hidden="true"> ↗</span></a></h2>
          <p>Registered local workspace</p>
          <code className="workspace-path">{workspace.path}</code>
        </article>)}
      </div>
      {listing.workspaces.length === 0 && <div className="empty"><h2>No registered workspaces</h2><p>Initialize and register a workspace with the CLI to open it here.</p></div>}
      <div className="chooser-note"><p>Uses the same registry as <code>ddm workspace list</code>. Opening a workspace here keeps your CLI saved selection unchanged.</p>
        <details><summary>Register a workspace with the CLI</summary><pre><code>{'ddm --workspace PATH init\nddm workspace add NAME PATH'}</code></pre></details>
      </div>
    </>}
  </main>;
}
