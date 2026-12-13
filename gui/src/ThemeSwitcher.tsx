import { Moon, Sun } from 'lucide-react';
import { useEffect, useState } from 'react';

type Theme = 'A' | 'B';

function apply(theme: Theme) {
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name="color-scheme"]')!.setAttribute('content', theme === 'B' ? 'dark' : 'light');
}

/** Switches only presentation so workspace content and reading state remain mounted. */
export function ThemeSwitcher() {
  const [theme, setTheme] = useState<Theme>(document.documentElement.dataset.theme === 'B' ? 'B' : 'A');
  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === 'ddm-theme' || event.key === null) {
        const next = event.newValue === 'B' ? 'B' : 'A';
        apply(next);
        setTheme(next);
      }
    };
    window.addEventListener('storage', sync);
    return () => window.removeEventListener('storage', sync);
  }, []);

  const choose = (next: Theme) => {
    apply(next);
    setTheme(next);
    try { localStorage.setItem('ddm-theme', next); } catch { /* The palette remains usable when storage is blocked. */ }
  };
  return <div className="theme-switcher segmented" role="group" aria-label="Theme">
    <button aria-label="A · Ink" title="Ink" aria-pressed={theme === 'A'} onClick={() => choose('A')}><Sun /><span>Ink</span></button>
    <button aria-label="B · Graphite" title="Graphite" aria-pressed={theme === 'B'} onClick={() => choose('B')}><Moon /><span>Graphite</span></button>
  </div>;
}
