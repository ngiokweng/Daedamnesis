import { useEffect, useRef, useState } from 'react';
import { get, workspaceUrl } from './api';
import { BackToList, Pagination, showDetails } from './BrowserControls';
import { SystemTime } from './ExperienceDetails';
import { outcomes } from './ExperienceMetrics';
import { ReportEvidence } from './ReportEvidence';
import { experiencesUrl, type CurrentExperience } from './experiences';
import { reportsUrl, type ReportDetail, type ReportLivePage } from './reports';
import './reports.css';

const scope = new URLSearchParams(location.search);
const experience = scope.get('experience_id');
const group = scope.get('statistics_group');
const initial = { status: '', offset: 0, agent: '' };

/** Follows AI applications until the reader chooses a specific report or page. */
export function ReportBrowser({ workspace }: { workspace: string }) {
  const [query, setQuery] = useState(initial);
  const [live, setLive] = useState<ReportLivePage>();
  const [selected, setSelected] = useState<string>();
  const [cursor, setCursor] = useState<number>();
  const [detail, setDetail] = useState<ReportDetail>();
  const [error, setError] = useState('');
  const [detailError, setDetailError] = useState('');
  const [title, setTitle] = useState(experience);
  const inspector = useRef<HTMLElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const url = reportsUrl(workspace);
  const page = live?.page;
  const id = selected ?? page?.items[0]?.id;
  const revision = page?.items.find(row => row.id === id)?.activity_sequence;

  useEffect(() => {
    if (!experience) return;
    const abort = new AbortController();
    get<CurrentExperience>(`${experiencesUrl(workspace)}/${encodeURIComponent(experience)}`, abort.signal)
      .then(value => setTitle(value.experience.title))
      .catch(error => { if (!abort.signal.aborted) setTitle(error.message); });
    return () => abort.abort();
  }, [workspace]);

  useEffect(() => {
    const abort = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    const params = new URLSearchParams({ offset: String(query.offset) });
    if (experience) params.set('experience_id', experience);
    if (group) params.set('statistics_group', group);
    if (query.status) params.set('status', query.status);
    if (query.agent) params.set('agent', query.agent);
    if (cursor !== undefined) params.set('cursor', String(cursor));

    async function poll() {
      try {
        const result = await get<ReportLivePage>(`${url}/live?${params}`, abort.signal);
        setLive(result);
        setError('');
      } catch (error) {
        if (!abort.signal.aborted) setError((error as Error).message);
      } finally {
        if (!abort.signal.aborted) timer = setTimeout(poll, 1000);
      }
    }
    void poll();
    return () => { abort.abort(); clearTimeout(timer); };
  }, [url, query, cursor]);

  useEffect(() => {
    if (!id) return;
    const abort = new AbortController();
    setDetailError('');
    const at = cursor === undefined ? '' : `?cursor=${cursor}`;
    get<ReportDetail>(`${url}/${id}${at}`, abort.signal).then(setDetail)
      .catch(error => { if (!abort.signal.aborted) setDetailError(error.message); });
    return () => abort.abort();
  }, [url, id, revision, cursor]);

  useEffect(() => { if (inspector.current) inspector.current.scrollTop = 0; }, [id]);

  function pause() {
    setCursor(page?.activity_cursor);
  }

  function navigate(changes: Partial<typeof query>) {
    setQuery({ ...query, offset: 0, ...changes });
    setSelected(undefined);
    if (list.current) list.current.scrollTop = 0;
  }

  return <>
    {error && <p role="alert" className="error">{error}</p>}
    {experience && <p className="scope">
      {title} {group && '· Selected revision'}
      {group && <a href={`${workspaceUrl(workspace)}&view=reports&experience_id=${encodeURIComponent(experience)}`}>All revisions</a>}
      <a href={`${workspaceUrl(workspace)}&view=reports`}>All experiences</a>
    </p>}
    {live && <div className="report-controls">
      <div className="outcome-filters" role="group" aria-label="Reported outcomes">
        {(['usage', ...outcomes] as const).map(key => {
          const status = key === 'usage' ? '' : key;
          return <button key={key} aria-pressed={query.status === status}
            onClick={() => navigate({ status })}>{status || 'All'} <strong>{live.totals[key]}</strong></button>;
        })}
      </div>
      <button className="live-toggle" aria-label={cursor === undefined ? 'Pause live updates' : 'Follow latest activity'}
        onClick={() => {
          if (cursor === undefined) pause();
          else { setCursor(undefined); navigate({}); }
        }}>{cursor === undefined ? '● Live' : 'Resume live'}</button>
    </div>}
    {query.agent && <button className="agent-filter" onClick={() => navigate({ agent: '' })}>{query.agent} ×</button>}
    {!page && !error && <p>Loading AI usage…</p>}
    {live && page && <div className="experience-split">
      <div className="experience-list">
        <div className="list-heading" role="status">
          {page.total} {page.total === 1 ? 'report' : 'reports'}
          {cursor !== undefined && ` · Paused · ${live.new_activity} new ${live.new_activity === 1 ? 'activity' : 'activities'}`}
        </div>
        <div className="records" role="region" aria-label="Agent Reports" ref={list}
          onScroll={event => { if (event.currentTarget.scrollTop > 0) pause(); }}>
          {!page.total && <p className="empty">No reports in this view</p>}
          {page.items.map(row => <button key={row.id} className="item-title" aria-pressed={id === row.id}
            onClick={() => { pause(); setSelected(row.id); showDetails(inspector.current); }}>
            <span className="row-title">{live.titles[row.snapshot_id]}<span className="badge" data-state={row.status}>{row.status}</span></span>
            <span className="report-reason">{row.start.reason}</span>
            <span className="tags">{row.start.agent} · {row.start.task} · <SystemTime value={row.started_at} /></span>
          </button>)}
        </div>
        <Pagination offset={query.offset} label="Agent Report pages" page={page} navigate={offset => { pause(); navigate({ offset }); }} />
      </div>
      {id && <aside ref={inspector} className="inspector" aria-label="Agent Report details" tabIndex={0}
        onScroll={event => { if (event.currentTarget.scrollTop > 0) pause(); }}>
        <BackToList />
        {detailError ? <p role="alert" className="error">{detailError}</p> :
          detail?.report.id === id ? <ReportEvidence key={id} detail={detail} filterAgent={agent => navigate({ agent })} /> : <p>Loading report…</p>}
      </aside>}
    </div>}
  </>;
}
