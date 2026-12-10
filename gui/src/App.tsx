import { WorkspaceChooser } from './WorkspaceChooser';
import { WorkspaceScreen } from './WorkspaceScreen';
import { ThemeSwitcher } from './ThemeSwitcher';

/** Routes between the chooser and a window's explicitly selected workspace. */
export function App() {
  const workspace = new URLSearchParams(location.search).get('workspace');
  return <>
    <a className="skip-link" href="#content">Skip to content</a>
    <header className="app-header">
      <a className="brand" href="/" aria-label="Daedamnesis workspaces"><span className="brand-mark" aria-hidden="true">D</span>Daedamnesis</a>
      <span className="eyebrow">LOCAL KNOWLEDGE WORKSPACE</span>
    </header>
    {location.pathname === '/workspace' && workspace
      ? <WorkspaceScreen name={workspace} />
      : <WorkspaceChooser />}
    <ThemeSwitcher />
  </>;
}
