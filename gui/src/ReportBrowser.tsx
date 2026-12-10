import { useEffect, useRef, useState, type FormEvent } from 'react';
import { get } from './api';
import { SystemTime } from './ExperienceDetails';
import { ReportReview } from './ReportReview';
import { reportsUrl, type ReportPage, type ReportDetail, type ReportLivePage } from './reports';
import './reports.css';

type Filters = { agent: string; task: string; session: string; status: string; experience_id: string; statistics_group: string; page_size: string };
const initialFilters: Filters = { agent: '', task: '', session: '', status: '', experience_id: new URLSearchParams(location.search).get('experience_id') ?? '', statistics_group: new URLSearchParams(location.search).get('statistics_group') ?? '', page_size: '25' };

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
  const [following, setFollowing] = useState(true);
  const [followSelection, setFollowSelection] = useState(false);
  const [cursor, setCursor] = useState<number>();
  const [newActivity, setNewActivity] = useState(0);
  const [detailRevision, setDetailRevision] = useState(0);
  const inspector = useRef<HTMLElement>(null);
  const table = useRef<HTMLDivElement>(null);
  const readingCursor = useRef<number | undefined>(undefined);

  useEffect(() => {
    const abort = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    const params = new URLSearchParams({ offset: String(query.offset), page_size: query.filters.page_size });
    for (const key of ['agent', 'task', 'session', 'status', 'experience_id', 'statistics_group'] as const) if (query.filters[key]) params.set(key, query.filters[key]);
    if (!following && cursor !== undefined) params.set('cursor', String(cursor));
    setLoading(true);
    async function poll() {
      try {
        const result = await get<ReportLivePage>(`${reportsUrl(workspace)}/live?${params}`, abort.signal);
        if (abort.signal.aborted) return;
        readingCursor.current = result.page.activity_cursor;
        setPage(result.page); setNewActivity(result.new_activity); setError('');
        if (following && followSelection) {
          setSelected(result.latest_report_id ?? undefined);
          setDetailRevision(result.activity_cursor);
        }
      } catch (error) {
        if (!abort.signal.aborted) setError((error as Error).message);
      } finally {
        if (!abort.signal.aborted) {
          setLoading(false);
          timer = setTimeout(poll, 1000);
        }
      }
    }
    void poll();
    return () => { abort.abort(); clearTimeout(timer); };
  }, [workspace, query, refresh, following, followSelection, cursor]);
  const detailCursor = following ? undefined : cursor;
  useEffect(() => {
    if (!selected) { setDetail(undefined); return; }
    const abort = new AbortController();
    setDetail(previous => previous?.report.id === selected ? previous : undefined); setDetailError('');
    if (inspector.current && detail?.report.id !== selected) inspector.current.scrollTop = 0;
    get<ReportDetail>(`${reportsUrl(workspace)}/${encodeURIComponent(selected)}${detailCursor === undefined ? '' : `?cursor=${detailCursor}`}`, abort.signal).then(setDetail).catch(error => {
      if (!abort.signal.aborted) setDetailError(error.message);
    });
    return () => abort.abort();
  }, [workspace, selected, detailRevision, detailCursor]);

  function pause() {
    if (following && readingCursor.current !== undefined) { setCursor(readingCursor.current); setFollowing(false); setFollowSelection(false); }
  }
  function navigate(offset: number) { pause(); setQuery({ ...query, offset }); }
  function follow() {
    setFollowing(true); setFollowSelection(true); setCursor(undefined); setQuery({ ...query, offset: 0 });
    if (inspector.current) inspector.current.scrollTop = 0;
    if (table.current) table.current.scrollTop = 0;
  }
  function apply(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setQuery({ filters: { ...filters }, offset: 0 });
  }
  const lastOffset = page ? Math.floor(Math.max(0, page.total - 1) / page.page_size) * page.page_size : 0;
  return <>
    <search>
      <form className="experience-filters report-filters" aria-label="Filter Agent Reports" action={reportsUrl(workspace)} method="get" onSubmit={apply}>
        {(['agent', 'task', 'session', 'experience_id', 'statistics_group'] as const).map(key => <div key={key}><label htmlFor={`report-${key}`}>{key === 'experience_id' ? 'Experience' : key === 'statistics_group' ? 'Statistics group' : key[0].toUpperCase() + key.slice(1)} identity</label><input id={`report-${key}`} name={key} value={filters[key]} autoCapitalize="none" autoCorrect="off" spellCheck={false} onChange={event => setFilters({ ...filters, [key]: event.target.value })} /></div>)}
        <div><label htmlFor="report-status">Report status</label><select id="report-status" name="status" value={filters.status} onChange={event => setFilters({ ...filters, status: event.target.value })}><option value="">All states</option><option value="pending">Pending</option><option value="success">Success</option><option value="failure">Failure</option><option value="cancelled">Cancelled</option><option value="inconclusive">Inconclusive</option></select></div>
        <div><label htmlFor="report-page-size">Reports per page</label><select id="report-page-size" name="page_size" value={filters.page_size} onChange={event => setFilters({ ...filters, page_size: event.target.value })}><option>10</option><option>25</option><option>50</option><option>100</option></select></div>
        <button type="submit">Apply filters</button><button type="button" onClick={() => setRefresh(v => v + 1)} disabled={loading}>Refresh</button>
      </form>
    </search>
    <div className="report-live-controls"><button type="button" disabled={following && !page} onClick={following ? pause : follow}>{following ? 'Pause live updates' : 'Follow latest activity'}</button><span>{following ? 'Live updates' : 'Reading history; position preserved'}</span></div>
    <p role="status" className="experience-count">{page ? `${page.total} ${page.total === 1 ? 'report' : 'reports'} · ${page.total ? page.offset + 1 : 0}–${Math.min(page.offset + page.page_size, page.total)} shown${!following ? ` · ${newActivity} new ${newActivity === 1 ? 'activity' : 'activities'}` : ''}` : ''}</p>
    {error && <p role="alert" className="error">{error}</p>}
    <div className="workspace-panel"><div className="table-split experience-split">
      <div className="experience-list">
        <div ref={table} onScroll={event => { if (event.currentTarget.scrollTop > 0) pause(); }} className="table-wrap experience-table report-table" role="region" aria-label="Agent Reports table" tabIndex={0} aria-busy={loading}>
          <table><caption className="visually-hidden">Agent Reports in {workspace}, newest activity first</caption><thead><tr><th scope="col">Reason</th><th scope="col">Agent</th><th scope="col">Status</th><th scope="col">Started</th><th scope="col">Ended</th></tr></thead><tbody>
            {page?.items.map(report => <tr key={report.id} className={selected === report.id ? 'selected' : ''}>
              <th scope="row"><button type="button" className="item-title" aria-pressed={selected === report.id} onClick={() => { pause(); setSelected(report.id); }}>{report.start.reason}<span className="report-number"> · #{report.sequence}</span></button><div className="experience-tags">{report.start.task} / {report.start.session}</div></th>
              <td>{report.start.agent}</td><td><span className="badge">{report.status[0].toUpperCase() + report.status.slice(1)}</span></td><td><SystemTime value={report.started_at} /></td><td>{report.completion ? <SystemTime value={report.completion.completed_at} /> : 'Awaiting completion'}</td>
            </tr>)}
          </tbody></table>
          {!page && loading && <p className="empty">Opening Agent Reports…</p>}
          {page?.items.length === 0 && <p className="empty">{page.total ? 'No records on this page. Return to the first page or refresh.' : 'No Agent Reports match this query.'}</p>}
        </div>
        <nav className="experience-pagination" aria-label="Agent Report pages">
          <button type="button" disabled={loading || !page || page.offset === 0} onClick={() => navigate(0)}>First page</button>
          <button type="button" disabled={loading || !page || page.offset === 0} onClick={() => navigate(Math.max(0, query.offset - Number(query.filters.page_size)))}>Previous page</button>
          <button type="button" disabled={loading || !page || page.offset + page.page_size >= page.total} onClick={() => navigate(query.offset + Number(query.filters.page_size))}>Next page</button>
          <button type="button" disabled={loading || !page || page.offset >= lastOffset} onClick={() => navigate(lastOffset)}>Last page</button>
        </nav>
      </div>
      <aside ref={inspector} onScroll={event => { if (event.currentTarget.scrollTop > 0) pause(); }} className="inspector experience-inspector report-inspector" aria-label="Agent Report details" tabIndex={0}>
        {!selected && <><p className="eyebrow">APPLICATION EVIDENCE</p><h2>Select an Agent Report</h2><p>Read the Agent’s declaration and the exact content selected before application.</p></>}
        {selected && !detail && !detailError && <p>Opening Agent Report…</p>}
        {detailError && <p role="alert" className="error">{detailError}</p>}
        {detail && <><ReportEvidence detail={detail} /><ReportReview key={`${workspace}/${detail.report.id}`} workspace={workspace} detail={detail} /></>}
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
    <dl className="experience-metadata"><dt>Report identity</dt><dd><code>{report.id}</code></dd><dt>Agent</dt><dd>{report.start.agent}</dd><dt>Task</dt><dd>{report.start.task}</dd><dt>Session</dt><dd>{report.start.session}</dd><dt>Started</dt><dd><SystemTime value={report.started_at} /></dd><dt>Original workspace</dt><dd><code>{report.workspace}</code></dd></dl>
    <p className="availability">The Agent registered this application before use. Pending records await a completion declaration; elapsed time does not imply failure.</p>
    <section aria-label="Original completion"><dl className="experience-metadata"><dt>Original completion</dt><dd>{report.completion?.outcome ?? 'Awaiting declaration'}</dd><dt>Ended</dt><dd>{report.completion ? <SystemTime value={report.completion.completed_at} /> : 'Awaiting completion'}</dd></dl>{report.completion?.feedback_id && <p><a href={`#feedback-${report.completion.feedback_id}`}>Feedback for original completion</a></p>}</section>
    <section aria-label="Report Corrections"><h3>Report Corrections</h3><p>Agent amendments change the current outcome while preserving the original declaration and one application.</p>
      {report.corrections.length ? <ol className="report-corrections">{report.corrections.map((correction, index) => <li key={correction.activity_sequence}>
        <p><strong>Correction {index + 1}: {correction.outcome}</strong> / <SystemTime value={correction.recorded_at} /></p>
        <p>Reporting Agent: {correction.agent}</p><p className="review-observation">{correction.reason}</p>
        {correction.feedback_id && <p><a href={`#feedback-${correction.feedback_id}`}>Feedback for correction {index + 1}</a></p>}
      </li>)}</ol> : <p>No Report Corrections recorded.</p>}
    </section>
    <h3>Selected content</h3><pre className="experience-content">{content.content}</pre>
    <h3>Selected Applicability</h3><dl>{Object.entries(content.applicability.facets).filter(([, value]) => value !== null).map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{value?.replaceAll('_', ' ')}</dd></div>)}</dl>
    {content.applicability.conditions.length ? <ul>{content.applicability.conditions.map((condition, i) => <li key={i}>{condition}</li>)}</ul> : <p>No additional conditions.</p>}
    <h3>Selected tags</h3><p>{content.tags.length ? content.tags.join(', ') : 'None'}</p>
    <h3>Selected Bundle versions</h3>
    {selection.bundles.length ? selection.bundles.map(bundle => <div key={`${bundle.reference.id}/${bundle.reference.version}`}><h4>{bundle.name} · {bundle.reference.version}</h4><p><code>{bundle.reference.id}</code></p><pre className="experience-content">{bundle.usage_contract.instructions}</pre><ul>{bundle.environment.map((requirement, i) => <li key={i}>{requirement.name}: {requirement.requirement}</li>)}</ul><dl>{Object.entries(bundle.compatibility).filter(([, value]) => value !== null).map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{value?.replaceAll('_', ' ')}</dd></div>)}</dl></div>) : <p>No pinned Bundle versions.</p>}
    <details><summary>Evidence identities</summary><dl><dt>Experience</dt><dd><code>{report.experience_id}</code></dd><dt>Snapshot</dt><dd><code>{snapshot.id}</code></dd><dt>Exact content</dt><dd><code>{selection.content_id}</code></dd><dt>Statistics group</dt><dd><code>{report.statistics_group}</code></dd><dt>Selection source</dt><dd>{report.start.selection.source}</dd>{report.start.selection.trace_id && <><dt>Retrieval Trace</dt><dd><code>{report.start.selection.trace_id}</code></dd></>}</dl></details>
  </>;
}
