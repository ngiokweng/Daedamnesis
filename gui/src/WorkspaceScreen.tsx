import { ArrowLeftRight, BookOpen, FileChartColumn, Folder } from 'lucide-react';
import { useEffect, useState } from 'react';
import { get, workspaceUrl, type WorkspaceContext } from './api';
import { ExperienceBrowser } from './ExperienceBrowser';
import { ReportBrowser } from './ReportBrowser';
import './experiences.css';

/** Keeps both views bound to the workspace selected in this window. */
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

  return <main className="workbench">
    <div className="heading-row">
      <h1 id="content" tabIndex={-1}>{name}</h1>
      <a className="switch-workspace" href="/"><ArrowLeftRight />Switch workspace</a>
    </div>
    {context && <div className="context-bar">
      <span className="ready">Workspace ready</span><Folder /><code>{context.path}</code>
    </div>}
    <nav className="workspace-tabs" aria-label="Workspace">
      <a href={workspaceUrl(name)} aria-current={!reports ? 'page' : undefined}><BookOpen />Experiences</a>
      <a href={`${workspaceUrl(name)}&view=reports`} aria-current={reports ? 'page' : undefined}><FileChartColumn /><span role="heading" aria-level={2}>Agent Reports</span></a>
    </nav>
    {error && <div className="empty"><p role="alert" className="error">{error}</p><a href="/">Choose another workspace</a></div>}
    {!context && !error && <p>Opening workspace…</p>}
    {context && (reports ? <ReportBrowser key={name} workspace={name} /> : <ExperienceBrowser key={name} workspace={name} />)}
  </main>;
}
