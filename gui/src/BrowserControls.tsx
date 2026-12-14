import { ChevronLeft, ChevronRight } from 'lucide-react';

type Page = { offset: number; page_size: number; total: number };

/** Offers navigation only when the result spans more than one page. */
export function Pagination({ label, page, navigate, offset: requested }: {
  label: string; offset: number; page: Page; navigate: (offset: number) => void;
}) {
  const { offset, page_size, total } = page;
  if (total <= page_size && !offset) return null;
  return <nav className="experience-pagination" aria-label={label}>
    <button aria-label="Previous page" disabled={!offset || offset !== requested} onClick={() => navigate(offset - page_size)}><ChevronLeft /></button>
    <span>{offset + 1}–{Math.min(offset + page_size, total)} of {total}</span>
    <button aria-label="Next page" disabled={offset !== requested || offset + page_size >= total} onClick={() => navigate(offset + page_size)}><ChevronRight /></button>
  </nav>;
}

/** Makes the selected item reachable below the list on narrow screens. */
export function showDetails(inspector: HTMLElement | null) {
  if (window.matchMedia('(width < 850px)').matches) {
    inspector?.focus({ preventScroll: true });
    requestAnimationFrame(() => inspector?.scrollIntoView({ block: 'start' }));
  }
}

/** Returns keyboard focus to the current row on narrow screens. */
export function BackToList() {
  return <button className="back-to-list" onClick={() => {
    document.querySelector<HTMLElement>('.item-title[aria-pressed=true]')?.focus();
  }}><ChevronLeft />Back to list</button>;
}
