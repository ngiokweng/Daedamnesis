import { Activity, ArrowDownWideNarrow, Plus, Search } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { get } from './api';
import { BackToList, Pagination, showDetails } from './BrowserControls';
import { ExperienceDetails, ExperienceTags } from './ExperienceDetails';
import { ExperienceEditor } from './ExperienceEditor';
import { experiencesUrl, type CurrentExperience, type ManagementPage } from './experiences';

const initial = { search: '', lifecycle: 'active', sort: 'updated_at', offset: 0 };

/** Opens the first match for reading while keeping search and selection in the same workspace. */
export function ExperienceBrowser({ workspace }: { workspace: string }) {
  const [query, setQuery] = useState(initial);
  const [page, setPage] = useState<ManagementPage>();
  const [selected, setSelected] = useState<string>();
  const [current, setCurrent] = useState<CurrentExperience>();
  const [editor, setEditor] = useState<CurrentExperience | 'new'>();
  const [error, setError] = useState('');
  const [detailError, setDetailError] = useState('');
  const inspector = useRef<HTMLElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const url = experiencesUrl(workspace);
  const item = page?.items.find(row => row.id === selected) ?? page?.items[0];
  const id = item?.id;

  useEffect(() => {
    const abort = new AbortController();
    const params = new URLSearchParams({
      search: query.search, sort: query.sort, descending: String(query.sort === 'updated_at'), offset: String(query.offset),
    });
    if (query.lifecycle) params.set('lifecycle', query.lifecycle);
    const timer = setTimeout(() => {
      get<ManagementPage>(`${url}?${params}`, abort.signal).then(result => {
        if (result.offset && result.offset >= result.total) {
          setQuery({ ...query, offset: 0 });
          return;
        }
        setError('');
        setPage(result);
        if (list.current) list.current.scrollTop = 0;
      }).catch(error => { if (!abort.signal.aborted) setError(error.message); });
    }, query.search ? 180 : 0);
    return () => { clearTimeout(timer); abort.abort(); };
  }, [url, query]);

  useEffect(() => {
    if (!id) return;
    const abort = new AbortController();
    setDetailError('');
    get<CurrentExperience>(`${url}/${encodeURIComponent(id)}`, abort.signal)
      .then(setCurrent).catch(error => { if (!abort.signal.aborted) setDetailError(error.message); });
    return () => abort.abort();
  }, [url, id, page]);

  useEffect(() => { if (inspector.current) inspector.current.scrollTop = 0; }, [id]);

  function filter(fields: Partial<typeof query>) {
    setSelected(undefined);
    setQuery({ ...query, offset: 0, ...fields });
  }

  if (editor) return <ExperienceEditor workspace={workspace} current={editor === 'new' ? undefined : editor}
    onCancel={() => setEditor(undefined)} onSaved={value => {
      setEditor(undefined);
      setCurrent(value);
      setSelected(value.experience.id);
      setQuery(editor === 'new' ? { ...initial } : {
        ...query, offset: query.sort === 'updated_at' ? 0 : query.offset,
      });
    }} />;

  return <>
    <div className="toolbar">
      <div className="search-field"><Search /><input aria-label="Search Experiences" type="search"
        placeholder="Search experiences" value={query.search} onChange={event => filter({ search: event.target.value })} /></div>
      <select name="lifecycle" aria-label="Lifecycle" value={query.lifecycle} onChange={event => filter({ lifecycle: event.target.value })}>
        <option value="active">Active</option><option value="deprecated">Deprecated</option>
        <option value="retired">Retired</option><option value="">All states</option>
      </select>
      <div className="sort-field">
        <ArrowDownWideNarrow aria-hidden="true" />
        <select name="sort" aria-label="Sort by" value={query.sort} onChange={event => filter({ sort: event.target.value })}>
          <option value="updated_at">Recently updated</option><option value="title">Title A–Z</option>
        </select>
      </div>
      <button className="primary" aria-label="New Experience" onClick={() => setEditor('new')}><Plus />New</button>
    </div>
    {error && <p role="alert" className="error">{error}</p>}
    {!page && !error && <p>Loading experiences…</p>}
    {page && !page.items.length && <p className="empty" role="status">{query.search ? 'No matching experiences' : 'No experiences in this view'}</p>}
    {page && item && <div className="experience-split">
      <div className="experience-list">
        <div className="list-heading" role="status">{page.total} {page.total === 1 ? 'Experience' : 'Experiences'}</div>
        <div className="records" ref={list}>
          {page.items.map(row => <button key={row.id} className="item-title" aria-label={row.title}
            aria-pressed={id === row.id} onClick={() => { setSelected(row.id); showDetails(inspector.current); }}>
            <span className="row-title">{row.title}
              {row.lifecycle !== 'active' && <span className="badge" data-state={row.lifecycle}>{row.lifecycle}</span>}
            </span>
            <span className="row-meta">
              <ExperienceTags tags={row.tags} />
              <span className="row-usage"><Activity aria-hidden="true" />{row.report_metrics.lifetime.usage} AI {row.report_metrics.lifetime.usage === 1 ? 'use' : 'uses'}</span>
            </span>
          </button>)}
        </div>
        <Pagination offset={query.offset} label="Experience pages" page={page} navigate={offset => filter({ offset })} />
      </div>
      <aside ref={inspector} className="inspector" aria-label="Experience details" tabIndex={0}>
        <BackToList />
        {detailError ? <p role="alert" className="error">{detailError}</p> :
          current && current.experience.id === id ? <ExperienceDetails key={id} workspace={workspace} current={current}
            metrics={item.report_metrics} onEdit={() => setEditor(current)} onRemoved={() => filter({ offset: query.offset })} />
            : <p>Opening experience…</p>}
      </aside>
    </div>}
  </>;
}
