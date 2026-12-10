import { useEffect, useRef, useState, type FormEvent } from 'react';
import { get } from './api';
import { SystemTime } from './ExperienceDetails';
import { reportsUrl, type ReportPage, type ReportDetail } from './reports';
import './reports.css';

type Filters = { agent: string; task: string; session: string; experience_id: string; status: string; page_size: string };
const initialFilters: Filters = { agent: '', task: '', session: '', experience_id: new URLSearchParams(window.location.search).get('experience_id') ?? '', status: '', page_size: '25' };

/** Reads bounded report pages and immutable selected evidence from the shared Workspace core. */
export function ReportBrowser({ workspace }: { workspace: string }) {
  const [filters, setFilters] = useState(initialFilters);
  const [query, setQuery] = useState({ filters: initialFilters, offset: 0 });
  const [page, setPage] = useState<ReportPage>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [selected, setSelected] = useState<string>();
  const [detail, setDetail] = useState<ReportDetail>();
  const [detailError, setDetailError] = useState('');
  const [refresh, setRefresh] = useState(0);
  const inspector = useRef<HTMLElement>(null);

  useEffect(() => {
    const abort = new AbortController();
    const params = new URLSearchParams({ offset: String(query.offset), page_size: query.filters.page_size });
    for (const key of ['agent', 'task', 'session', 'experience_id', 'status'] as const) if (query.filters[key]) params.set(key, query.filters[key]);
    setLoading(true); setError('');
    get<ReportPage>(`${reportsUrl(workspace)}?${params}`, abort.signal).then(result => { setPage(result); setLoading(false); }).catch(error => {
      if (!abort.signal.aborted) { setError(error.message); setLoading(false); }
    });
    return () => abort.abort();
  }, [workspace, query, refresh]);
  useEffect(() => {
    if (!selected) return;
    const abort = new AbortController();
    setDetail(undefined); setDetailError('');
    if (inspector.current) inspector.current.scrollTop = 0;
    get<ReportDetail>(`${reportsUrl(workspace)}/${encodeURIComponent(selected)}`, abort.signal).then(setDetail).catch(error => {
      if (!abort.signal.aborted) setDetailError(error.message);
    });
    return () => abort.abort();
  }, [workspace, selected, refresh]);

  function apply(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setQuery({ filters: { ...filters }, offset: 0 });
  }
  const lastOffset = page ? Math.floor(Math.max(0, page.total - 1) / page.page_size) * page.page_size : 0;
  return <>
    <search>
      <form className="experience-filters report-filters" aria-label="Filter Agent Reports" action={reportsUrl(workspace)} method="get" onSubmit={apply}>
        {(['agent', 'task', 'session'] as const).map(key => <div key={key}><label htmlFor={`report-${key}`}>{key[0].toUpperCase() + key.slice(1)} identity</label><input id={`report-${key}`} name={key} value={filters[key]} autoCapitalize="none" autoCorrect="off" spellCheck={false} onChange={event => setFilters({ ...filters, [key]: event.target.value })} /></div>)}
        <div><label htmlFor="report-experience">Experience identity</label><input id="report-experience" name="experience_id" value={filters.experience_id} autoCapitalize="none" spellCheck={false} onChange={event => setFilters({ ...filters, experience_id: event.target.value })} /></div>
        <div><label htmlFor="report-status">Report status</label><select id="report-status" name="status" value={filters.status} onChange={event => setFilters({ ...filters, status: event.target.value })}><option value="">All states</option><option value="pending">Pending</option><option value="success">Success</option><option value="cancelled">Cancelled</option><option value="inconclusive">Inconclusive</option></select></div>
        <div><label htmlFor="report-page-size">Reports per page</label><select id="report-page-size" name="page_size" value={filters.page_size} onChange={event => setFilters({ ...filters, page_size: event.target.value })}><option>10</option><option>25</option><option>50</option><option>100</option></select></div>
        <button type="submit">Apply filters</button><button type="button" onClick={() => setRefresh(v => v + 1)} disabled={loading}>Refresh</button>
      </form>
    </search>
    <p role="status" className="experience-count">{page ? `${page.total} ${page.total === 1 ? 'report' : 'reports'} · ${page.total ? page.offset + 1 : 0}–${Math.min(page.offset + page.page_size, page.total)} shown` : ''}</p>
    {error && <p role="alert" className="error">{error}</p>}
    <div className="workspace-panel"><div className="table-split experience-split">
      <div className="experience-list">
        <div className="table-wrap experience-table report-table" role="region" aria-label="Agent Reports table" tabIndex={0} aria-busy={loading}>
          <table><caption className="visually-hidden">Agent Reports in {workspace}, newest starts first</caption><thead><tr><th scope="col">Reason</th><th scope="col">Agent</th><th scope="col">Status</th><th scope="col">Started</th><th scope="col">Ended</th></tr></thead><tbody>
            {page?.items.map(report => <tr key={report.id} className={selected === report.id ? 'selected' : ''}>
              <th scope="row"><button type="button" className="item-title" aria-pressed={selected === report.id} onClick={() => setSelected(report.id)}>{report.start.reason}<span className="report-number"> · #{report.sequence}</span></button><div className="experience-tags">{report.start.task} / {report.start.session}</div></th>
              <td>{report.start.agent}</td><td><span className="badge">{report.status[0].toUpperCase() + report.status.slice(1)}</span></td><td><SystemTime value={report.started_at} /></td><td>{report.completion ? <SystemTime value={report.completion.completed_at} /> : 'Awaiting completion'}</td>
            </tr>)}
          </tbody></table>
          {!page && loading && <p className="empty">Opening Agent Reports…</p>}
          {page?.items.length === 0 && <p className="empty">{page.total ? 'No records on this page. Return to the first page or refresh.' : 'No Agent Reports match this query.'}</p>}
        </div>
        <nav className="experience-pagination" aria-label="Agent Report pages">
          <button type="button" disabled={loading || !page || page.offset === 0} onClick={() => setQuery({ ...query, offset: 0 })}>First page</button>
          <button type="button" disabled={loading || !page || page.offset === 0} onClick={() => setQuery({ ...query, offset: Math.max(0, query.offset - Number(query.filters.page_size)) })}>Previous page</button>
          <button type="button" disabled={loading || !page || page.offset + page.page_size >= page.total} onClick={() => setQuery({ ...query, offset: query.offset + Number(query.filters.page_size) })}>Next page</button>
          <button type="button" disabled={loading || !page || page.offset >= lastOffset} onClick={() => setQuery({ ...query, offset: lastOffset })}>Last page</button>
        </nav>
      </div>
      <aside ref={inspector} className="inspector experience-inspector report-inspector" aria-label="Agent Report details" tabIndex={0}>
        {!selected && <><p className="eyebrow">APPLICATION EVIDENCE</p><h2>Select an Agent Report</h2><p>Read the Agent’s declaration and the exact content selected before application.</p></>}
        {selected && !detail && !detailError && <p>Opening Agent Report…</p>}
        {detailError && <p role="alert" className="error">{detailError}</p>}
        {detail && <ReportEvidence detail={detail} />}
      </aside>
    </div></div>
  </>;
}

/** Presents original Agent declarations separately from their immutable selected content. */
function ReportEvidence({ detail }: { detail: ReportDetail }) {
  const { report, snapshot } = detail;
  const selection = snapshot.selection;
  const content = selection.experience;
  return <>
    <p className="eyebrow">AGENT REPORT</p><h2>{content.title}</h2><p><span className="badge">{report.status[0].toUpperCase() + report.status.slice(1)}</span></p>
    <p>{report.start.reason}</p>
    <dl className="experience-metadata"><dt>Original completion</dt><dd>{report.completion?.outcome ?? 'Awaiting declaration'}</dd><dt>Ended</dt><dd>{report.completion ? <SystemTime value={report.completion.completed_at} /> : 'Awaiting completion'}</dd></dl>
    <dl className="experience-metadata"><dt>Report identity</dt><dd><code>{report.id}</code></dd><dt>Agent</dt><dd>{report.start.agent}</dd><dt>Task</dt><dd>{report.start.task}</dd><dt>Session</dt><dd>{report.start.session}</dd><dt>Started</dt><dd><SystemTime value={report.started_at} /></dd><dt>Original workspace</dt><dd><code>{report.workspace}</code></dd></dl>
    <p className="availability">The Agent registered this application before use. Pending records await a completion declaration; elapsed time does not imply failure.</p>
    <h3>Selected content</h3><pre className="experience-content">{content.content}</pre>
    <h3>Selected Applicability</h3><dl>{Object.entries(content.applicability.facets).filter(([, value]) => value !== null).map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{value?.replaceAll('_', ' ')}</dd></div>)}</dl>
    {content.applicability.conditions.length ? <ul>{content.applicability.conditions.map((condition, i) => <li key={i}>{condition}</li>)}</ul> : <p>No additional conditions.</p>}
    <h3>Selected tags</h3><p>{content.tags.length ? content.tags.join(', ') : 'None'}</p>
    <h3>Selected Bundle versions</h3>
    {selection.bundles.length ? selection.bundles.map(bundle => <div key={`${bundle.reference.id}/${bundle.reference.version}`}><h4>{bundle.name} · {bundle.reference.version}</h4><p><code>{bundle.reference.id}</code></p><pre className="experience-content">{bundle.usage_contract.instructions}</pre><ul>{bundle.environment.map((requirement, i) => <li key={i}>{requirement.name}: {requirement.requirement}</li>)}</ul><dl>{Object.entries(bundle.compatibility).filter(([, value]) => value !== null).map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{value?.replaceAll('_', ' ')}</dd></div>)}</dl></div>) : <p>No pinned Bundle versions.</p>}
    <details><summary>Evidence identities</summary><dl><dt>Experience</dt><dd><code>{report.experience_id}</code></dd><dt>Snapshot</dt><dd><code>{snapshot.id}</code></dd><dt>Exact content</dt><dd><code>{selection.content_id}</code></dd><dt>Statistics group</dt><dd><code>{report.statistics_group}</code></dd><dt>Selection source</dt><dd>{report.start.selection.source}</dd>{report.start.selection.trace_id && <><dt>Retrieval Trace</dt><dd><code>{report.start.selection.trace_id}</code></dd></>}</dl></details>
  </>;
}
