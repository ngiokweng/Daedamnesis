import { Select } from './Select';
import { useId, useState } from 'react';
import { pinKey, type BundleReference, type BundleVersion } from './bundles';

/** Inspects immutable exact metadata; browsing another version never changes a pin. */
export function BundleInspector({ versions, reference }: { versions: BundleVersion[]; reference: BundleReference }) {
  const id = useId();
  const [version, setVersion] = useState(reference.version);
  const choices = versions.filter(value => value.reference.id === reference.id);
  const bundle = choices.find(value => value.reference.version === version);
  return <section className="bundle-inspection" aria-label="Bundle inspection">
    <h4>{bundle?.name ?? 'Bundle unavailable'}</h4>
    <p><code>{reference.id}</code></p>
    <label htmlFor={id}>Inspect published version</label>
    <Select id={id} name="inspect_version" value={version} onChange={event => setVersion(event.target.value)}>
      {!choices.some(value => value.reference.version === version) && <option value={version}>{version} (unavailable)</option>}
      {choices.map(value => <option key={pinKey(value.reference)} value={value.reference.version}>{value.reference.version}</option>)}
    </Select>
    {bundle ? <>
      <h4>Usage Contract</h4><p className="bundle-instructions">{bundle.usage_contract.instructions}</p>
      <h4>Environment and dependencies</h4>
      {bundle.environment.length ? <dl>{bundle.environment.map((entry, index) => <div key={index}><dt>{entry.name}</dt><dd>{entry.requirement}</dd></div>)}</dl> : <p>No environment requirements declared.</p>}
      <h4>Compatibility</h4>
      {Object.values(bundle.compatibility).some(value => value !== null) ? <dl>{Object.entries(bundle.compatibility).filter(([, value]) => value !== null).map(([facet, value]) => <div key={facet}><dt>{facet}</dt><dd>{value?.replaceAll('_', ' ')}</dd></div>)}</dl> : <p>No structured compatibility restrictions.</p>}
    </> : <p role="alert">This exact Bundle version is unavailable. Refresh published versions to read current metadata.</p>}
  </section>;
}
