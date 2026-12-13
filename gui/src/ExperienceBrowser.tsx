import { Select } from './Select';
import { BackToList, FilterBar, FilterActions, Pagination, showDetails } from './BrowserControls';
import { BookOpen, Plus, Search } from 'lucide-react';
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { get } from './api';
import { ExperienceDetails, SystemTime } from './ExperienceDetails';
import { ExperienceEditor } from './ExperienceEditor';
import { LifecycleControls } from './LifecycleControls';
import { PermanentDeleteControls } from './PermanentDeleteControls';
import { PinControls } from './PinControls';
import { ExperienceMetrics, ReportSummary } from './ExperienceMetrics';
import { experiencesUrl, type CurrentExperience, type ManagementPage } from './experiences';

type Filters = { search: string; lifecycle: string; sort: string; pageSize: string };
const initialFilters: Filters = { search: '', lifecycle: '', sort: 'title:asc', pageSize: '25' };

/** Browses complete authoritative pages and an independently selected current record. */
export function ExperienceBrowser({ workspace }: { workspace: string }) {
  const [filters, setFilters] = useState(initialFilters);
  const [query, setQuery] = useState({ filters: initialFilters, offset: 0 });
  const [page, setPage] = useState<ManagementPage>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [selected, setSelected] = useState<string>();
  const [current, setCurrent] = useState<CurrentExperience>();
  const [detailError, setDetailError] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [listRefresh, setListRefresh] = useState(0);
  const [editor, setEditor] = useState<{ key: string; current?: CurrentExperience }>();
  const [saved, setSaved] = useState('');
  const inspector = useRef<HTMLElement>(null);
  useEffect(() => {
    const abort = new AbortController();
    const [sort, direction] = query.filters.sort.split(':');
    const params = new URLSearchParams({ search: query.filters.search, sort, descending: String(direction === 'desc'), offset: String(query.offset), page_size: query.filters.pageSize });
    if (query.filters.lifecycle) params.set('lifecycle', query.filters.lifecycle);
    setLoading(true);
    setError('');
    get<ManagementPage>(`${experiencesUrl(workspace)}?${params}`, abort.signal).then(result => {
      setPage(result);
      setLoading(false);
    }).catch(error => { if (!abort.signal.aborted) { setError(error.message); setLoading(false); } });
    return () => abort.abort();
  }, [workspace, query, refresh, listRefresh]);
  useEffect(() => {
    if (!selected) return;
    const abort = new AbortController();
    setCurrent(undefined);
    setDetailError('');
    if (inspector.current) inspector.current.scrollTop = 0;
    get<CurrentExperience>(`${experiencesUrl(workspace)}/${encodeURIComponent(selected)}`, abort.signal).then(setCurrent).catch(error => {
      if (!abort.signal.aborted) setDetailError(error.message);
    });
    return () => abort.abort();
  }, [workspace, selected, refresh]);

  function apply(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setQuery({ filters: { ...filters }, offset: 0 });
  }
  return <>
    {saved && <p className="ready" aria-live="polite">{saved}</p>}
    {editor && <ExperienceEditor key={editor.key} workspace={workspace} current={editor.current} onCancel={() => setEditor(undefined)} onSaved={value => {
      setSelected(value.experience.id);
      setCurrent(value);
      setEditor(undefined);
      setSaved(`Saved ${value.experience.title}`);
      setListRefresh(value => value + 1);
    }} />}
    <FilterBar active={[query.filters.search, query.filters.lifecycle].filter(Boolean).length}>
      <form className="experience-filters" aria-label="Filter Experiences" action={experiencesUrl(workspace)} method="get" onSubmit={apply}>
        <div className="search-field"><label htmlFor="experience-search">Search Experiences</label><Search /><input placeholder="Title, content, tags or ID" id="experience-search" name="search" type="search" value={filters.search} onChange={event => setFilters({ ...filters, search: event.target.value })} /></div>
        <div><label htmlFor="experience-lifecycle">Lifecycle</label><Select status id="experience-lifecycle" name="lifecycle" value={filters.lifecycle} onChange={event => setFilters({ ...filters, lifecycle: event.target.value })}><option value="">All states</option><option value="active">Active</option><option value="deprecated">Deprecated</option><option value="retired">Retired</option></Select></div>
        <div><label htmlFor="experience-sort">Sort by</label><Select id="experience-sort" name="sort" value={filters.sort} onChange={event => setFilters({ ...filters, sort: event.target.value })}><option value="title:asc">Title A–Z</option><option value="title:desc">Title Z–A</option><option value="updated_at:desc">Recently updated</option><option value="updated_at:asc">Least recently updated</option><option value="created_at:desc">Newest created</option><option value="created_at:asc">Oldest created</option><option value="lifecycle:asc">Lifecycle</option></Select></div>
        <div><label htmlFor="experience-page-size">Per page</label><Select id="experience-page-size" name="page_size" value={filters.pageSize} onChange={event => setFilters({ ...filters, pageSize: event.target.value })}><option>25</option><option>50</option><option>100</option></Select></div>
        <FilterActions loading={loading} refresh={() => setRefresh(value => value + 1)} />
      </form>
    </FilterBar>
    <div className="results-bar">
      <p role="status" className="experience-count">{page ? `${page.total} ${page.total === 1 ? 'Experience' : 'Experiences'} · ${page.total ? page.offset + 1 : 0}–${Math.min(page.offset + page.page_size, page.total)} shown` : 'Opening Experience list…'}</p>
      <button className="primary" type="button" disabled={!!editor} onClick={() => { setSaved(''); setEditor({ key: crypto.randomUUID() }); }}><Plus />New Experience</button>
    </div>
    {error && <p role="alert" className="error">{error}</p>}
    <div className="workspace-panel">
      <div className="table-split experience-split">
        <div className="experience-list">
          <div className="table-wrap experience-table" role="region" aria-label="Experiences table" tabIndex={0} aria-busy={loading}>
            <table><caption className="visually-hidden">Experiences in {workspace}</caption><thead><tr><th scope="col">Title</th><th scope="col">Lifecycle</th><th scope="col">Updated</th><th scope="col">Lifetime reports</th><th scope="col">Current group reports</th></tr></thead><tbody>
              {page?.items.map(experience => <tr key={experience.id} className={selected === experience.id ? 'selected' : ''}>
                <th scope="row"><button type="button" className="item-title" aria-pressed={selected === experience.id} onClick={() => { setSelected(experience.id); showDetails(inspector.current); }}>{experience.title}</button><div className="experience-tags">{experience.tags.join(', ')}</div></th>
                <td><span className="badge" data-state={experience.lifecycle}>{experience.lifecycle}</span></td><td><SystemTime value={experience.updated_at} /></td>
                <td><ReportSummary workspace={workspace} experience={experience} /></td>
                <td><ReportSummary workspace={workspace} experience={experience} currentGroup /></td>
              </tr>)}
            </tbody></table>
            {page?.items.length === 0 && <p className="empty">{page.total ? 'No records on this page. Return to the first page or refresh your query.' : 'No Experiences match this query.'}</p>}
          </div>
          <Pagination label="Experience pages" loading={loading} page={page} navigate={offset => setQuery({ ...query, offset })} />
        </div>
        <aside ref={inspector} className="inspector experience-inspector" aria-label="Experience details" tabIndex={0}>
          {selected && <BackToList />}
          {!selected && <div className="empty"><BookOpen /><h2>Select an Experience</h2></div>}
          {selected && !current && !detailError && <p>Opening Experience…</p>}
          {detailError && <p role="alert" className="error">{detailError}</p>}
          {current && <ExperienceDetails current={current} onEdit={editor ? undefined : () => { setSaved(''); setEditor({ key: crypto.randomUUID(), current }); }} />}
          {current && <ExperienceMetrics key={`metrics-${current.experience.id}`} workspace={workspace} experienceId={current.experience.id} title={current.experience.title} stateToken={current.state_token} />}
          {current && <LifecycleControls key={`lifecycle-${current.experience.id}`} workspace={workspace} current={current} onChanged={value => { setCurrent(previous => previous?.experience.id === value.experience.id ? value : previous); setListRefresh(value => value + 1); }} />}
          {current && <PinControls key={`pins-${current.experience.id}`} workspace={workspace} current={current} onChanged={value => { setCurrent(previous => previous?.experience.id === value.experience.id ? value : previous); setListRefresh(value => value + 1); }} />}
          {current && <PermanentDeleteControls key={`deletion-${current.experience.id}`} workspace={workspace} current={current} onChanged={value => { setCurrent(previous => previous?.experience.id === value.experience.id ? value : previous); setListRefresh(value => value + 1); }} onDeleted={() => {
            setSaved(`Permanently deleted ${current.experience.title}.`);
            setSelected(previous => previous === current.experience.id ? undefined : previous);
            setCurrent(previous => previous?.experience.id === current.experience.id ? undefined : previous); setDetailError('');
            if (editor?.current?.experience.id === current.experience.id) setEditor(undefined);
            setQuery(previous => ({ ...previous, offset: 0 }));
            setListRefresh(value => value + 1);
            inspector.current?.focus();
          }} />}
        </aside>
      </div>
    </div>
  </>;
}
