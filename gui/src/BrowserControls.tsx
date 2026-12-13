import { useId, useState, type ReactNode } from 'react';
import { ChevronFirst, ChevronLast, ChevronLeft, ChevronRight, ListFilter, RefreshCw, SlidersHorizontal } from 'lucide-react';

export function FilterBar({ children, active }: { children: ReactNode; active: number }) {
  const [expanded, setExpanded] = useState(false);
  const id = useId();
  return <search>
    <button className="filter-toggle" aria-controls={id} aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
      <SlidersHorizontal />Filters{active > 0 && ` (${active})`}
    </button>
    <div id={id}>{children}</div>
  </search>;
}

export function FilterActions({ loading, refresh }: { loading: boolean; refresh: () => void }) {
  return <div className="filter-actions">
    <button type="submit"><ListFilter />Apply filters</button>
    <button type="button" className="icon-button" title="Refresh" aria-label="Refresh" disabled={loading} onClick={refresh}><RefreshCw /></button>
  </div>;
}

type Page = { offset: number; page_size: number; total: number };

export function Pagination({ label, page, loading, navigate }: {
  label: string; page?: Page; loading: boolean; navigate: (offset: number) => void;
}) {
  const { offset = 0, page_size = 1, total = 0 } = page ?? {};
  const last = Math.floor(Math.max(0, total - 1) / page_size) * page_size;
  const start = loading || offset === 0;
  const end = loading || offset >= last;
  return <nav className="experience-pagination" aria-label={label}>
    <button title="First page" aria-label="First page" disabled={start} onClick={() => navigate(0)}><ChevronFirst /></button>
    <button title="Previous page" aria-label="Previous page" disabled={start} onClick={() => navigate(Math.max(0, offset - page_size))}><ChevronLeft /></button>
    <span>Page {Math.floor(offset / page_size) + 1} of {last / page_size + 1}</span>
    <button title="Next page" aria-label="Next page" disabled={end} onClick={() => navigate(offset + page_size)}><ChevronRight /></button>
    <button title="Last page" aria-label="Last page" disabled={end} onClick={() => navigate(last)}><ChevronLast /></button>
  </nav>;
}

export function showDetails(inspector: HTMLElement | null) {
  if (window.matchMedia('(width < 960px)').matches) {
    inspector?.focus({ preventScroll: true });
    requestAnimationFrame(() => inspector?.scrollIntoView({ block: 'start' }));
  }
}

export function BackToList() {
  return <button className="back-to-list" onClick={() => {
    const target = document.querySelector<HTMLElement>('.item-title[aria-pressed=true]') ?? document.querySelector<HTMLElement>('.experience-table');
    target?.focus();
  }}><ChevronLeft />Back to list</button>;
}
