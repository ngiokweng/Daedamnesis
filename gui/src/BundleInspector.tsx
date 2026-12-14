import { useState } from 'react';
import { get } from './api';
import { bundlesUrl, type BundleReference, type BundleVersion } from './bundles';

/** Reads the usage contract for each exact pinned version on demand. */
export function BundleInspector({ workspace, pins }: { workspace: string; pins: BundleReference[] }) {
  const [versions, setVersions] = useState<BundleVersion[]>();
  const [error, setError] = useState('');
  return <details onToggle={event => {
    if (event.currentTarget.open && !versions) {
      setError('');
      get<BundleVersion[]>(bundlesUrl(workspace)).then(setVersions).catch(error => setError(error.message));
    }
  }}>
    <summary>Bundles ({pins.length})</summary>
    {error && <p role="alert">{error}</p>}
    {versions && pins.map(pin => {
      const bundle = versions.find(({ reference }) => reference.id === pin.id && reference.version === pin.version);
      return bundle ? <BundleDetails key={pin.id + pin.version} bundle={bundle} /> :
        <p key={pin.id + pin.version}>{pin.id} · {pin.version} unavailable</p>;
    })}
  </details>;
}

/** Shows the pinned instructions and dependencies for current or historical content. */
export function BundleDetails({ bundle }: { bundle: BundleVersion }) {
  return <section>
    <h3>{bundle.name} · {bundle.reference.version}</h3>
    <pre>{bundle.usage_contract.instructions}</pre>
    {bundle.environment.map((entry, index) => <p key={index}>{entry.name} {entry.requirement}</p>)}
    {Object.entries(bundle.compatibility).map(([key, value]) => value && <span className="badge" key={key}>{key} · {value}</span>)}
  </section>;
}
