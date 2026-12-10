import { useEffect, useState } from 'react';
import { get, workspaceUrl, type WorkspaceContext } from './api';
import { ExperienceBrowser } from './ExperienceBrowser';
import { ReportBrowser } from './ReportBrowser';
import './experiences.css';

/** Opens a real workspace and presents its Experiences in the retained A workbench layout. */
export function WorkspaceScreen({ name }: { name: string }) {
  const reports = new URLSearchParams(location.search).get('view') === 'reports';
  const [context, setContext] = useState<WorkspaceContext>();
  const [error, setError] = useState('');
  useEffect(() => {
    const abort = new AbortController();
    document.title = `${reports ? 'Agent Reports · ' : ''}${name} · Daedamnesis`;
    setContext(undefined);
    setError('');
    get<WorkspaceContext>(`/api/workspaces/${encodeURIComponent(name)}/context`, abort.signal).then(context => {
      if (abort.signal.aborted) return;
      const url = new URL(location.href);
      url.searchParams.set('path', context.path);
      history.replaceState(null, '', url);
      setContext(context);
    }).catch(error => {
      if (!abort.signal.aborted) setError(error.message);
    });
    return () => abort.abort();
  }, [name, reports]);

  return <div className="workbench">
    <aside className="sidebar">
      <p className="eyebrow">WORKSPACE</p><strong className="sidebar-name">{name}</strong>
      <nav aria-label="Workspace"><a href={workspaceUrl(name)} aria-current={!reports ? 'page' : undefined}>Experiences</a><a href={`${workspaceUrl(name)}&view=reports`} aria-current={reports ? 'page' : undefined}>Agent Reports</a><a href="/">Switch workspace</a></nav>
      <p className="sidebar-foot">Shared Rust core<br />Local workspace storage</p>
    </aside>
    <main className="workspace-main">
      <div className="breadcrumb">Workspaces <span aria-hidden="true">/</span> <strong>{name}</strong></div>
      <div className="workspace-body">
        <p className="eyebrow">{reports ? name : 'EXPERIENCE LIBRARY'}</p><h1 id="content" tabIndex={-1}>{reports ? 'Agent Reports' : name}</h1>
        <p className="intro">{reports ? 'Read Agent declarations and their retained application evidence.' : 'Browse all Experiences, including retained knowledge and its maintenance context.'}</p>
        {error && <div className="empty"><p role="alert" className="error">{error}</p><a href="/">Choose another workspace</a></div>}
        {!context && !error && <p>Opening workspace…</p>}
        {context && <>
          <div className="context-bar"><span className="ready">Workspace ready</span><code>{context.path}</code></div>
          {reports ? <ReportBrowser key={name} workspace={name} /> : <ExperienceBrowser key={name} workspace={name} />}
        </>}
      </div>
    </main>
  </div>;
}
