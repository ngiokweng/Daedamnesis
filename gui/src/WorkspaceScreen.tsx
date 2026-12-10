import { useEffect, useState } from 'react';
import { get, type WorkspaceContext } from './api';

/** Opens a real workspace and presents its context in the retained A workbench layout. */
export function WorkspaceScreen({ name }: { name: string }) {
  const [context, setContext] = useState<WorkspaceContext>();
  const [error, setError] = useState('');
  const [selected, setSelected] = useState<'location' | 'access'>('location');
  useEffect(() => {
    const abort = new AbortController();
    document.title = `${name} · Daedamnesis`;
    setContext(undefined);
    setError('');
    get<WorkspaceContext>(`/api/workspaces/${encodeURIComponent(name)}/context`, abort.signal).then(setContext).catch(error => {
      if (!abort.signal.aborted) setError(error.message);
    });
    return () => abort.abort();
  }, [name]);

  return <div className="workbench">
    <aside className="sidebar">
      <p className="eyebrow">WORKSPACE</p><strong className="sidebar-name">{name}</strong>
      <nav aria-label="Workspace"><a href={`/workspace?${new URLSearchParams({ workspace: name })}`} aria-current="page">Overview</a><a href="/">Switch workspace</a></nav>
      <p className="sidebar-foot">Shared Rust core<br />Local workspace storage</p>
    </aside>
    <main className="workspace-main">
      <div className="breadcrumb">Workspaces <span aria-hidden="true">/</span> <strong>{name}</strong></div>
      <div className="workspace-body">
        <p className="eyebrow">WORKSPACE OVERVIEW</p><h1 id="content" tabIndex={-1}>{name}</h1>
        <p className="intro">Your selected knowledge workspace and its local access context.</p>
        {error && <div className="empty"><p role="alert" className="error">{error}</p><a href="/">Choose another workspace</a></div>}
        {!context && !error && <p>Opening workspace…</p>}
        {context && <>
          <div className="context-bar"><span className="ready">Workspace ready</span><code>{context.path}</code></div>
          <div className="workspace-panel">
            <div className="panel-heading"><h2>Workspace context</h2><span>Persisted core connection</span></div>
            <div className="table-split">
              <div className="table-wrap" role="region" aria-label="Workspace context table" tabIndex={0}>
                <table><caption className="visually-hidden">Workspace context</caption><thead><tr><th scope="col">Context</th><th scope="col">Value</th></tr></thead><tbody>
                  <tr className={selected === 'location' ? 'selected' : ''}><th scope="row"><button className="item-title" aria-pressed={selected === 'location'} onClick={() => setSelected('location')}>Workspace location</button></th><td><code>{context.path}</code></td></tr>
                  <tr className={selected === 'access' ? 'selected' : ''}><th scope="row"><button className="item-title" aria-pressed={selected === 'access'} onClick={() => setSelected('access')}>CLI access</button></th><td>Available independently</td></tr>
                </tbody></table>
              </div>
              <aside className="inspector" aria-label="Context details">
                <p className="eyebrow">CONTEXT DETAILS</p>
                {selected === 'location' ? <><h2>Workspace location</h2><p>The shared application core opened this initialized workspace successfully.</p><code className="workspace-path">{context.path}</code><p>All navigation in this window refers to <strong>{name}</strong>.</p></>
                  : <><h2>CLI access</h2><p>Agents can use this workspace directly while the GUI is closed.</p><pre><code>{`ddm --workspace "${context.path}" open`}</code></pre><p>Choosing this workspace in the browser does not change the CLI saved selection.</p></>}
                <details><summary>Connection details</summary><dl><dt>Workspace</dt><dd>{context.name}</dd><dt>Storage</dt><dd>Local filesystem</dd><dt>Application core</dt><dd>Shared with ddm</dd></dl></details>
              </aside>
            </div>
          </div>
          <p className="availability">Experience management and Agent Reports are not yet available in this interface. Use the CLI for knowledge operations.</p>
        </>}
      </div>
    </main>
  </div>;
}
