import { Activity, BookOpen, ChevronDown } from 'lucide-react';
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
    document.title = `${reports ? 'AI usage · ' : ''}${name} · Daedamnesis`;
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
    <div className="workspace-nav">
      <h1 aria-label={name} id="content" tabIndex={-1}>
        <a href="/" title={context?.path} aria-label={`Switch workspace, ${name}`}>{name}<ChevronDown /></a>
      </h1>
      <nav className="workspace-tabs" aria-label="Workspace">
        <a href={workspaceUrl(name)} aria-current={!reports ? 'page' : undefined}><BookOpen />Experiences</a>
        <a href={`${workspaceUrl(name)}&view=reports`} aria-current={reports ? 'page' : undefined}><Activity />AI usage</a>
      </nav>
    </div>
    {error && <div className="empty"><p role="alert" className="error">{error}</p><a href="/">Choose another workspace</a></div>}
    {!context && !error && <p>Opening workspace…</p>}
    {context && (reports ? <ReportBrowser key={name} workspace={name} /> : <ExperienceBrowser key={name} workspace={name} />)}
  </main>;
}
