export type BundleReference = { id: string; version: string };
export type BundleVersion = {
  reference: BundleReference;
  name: string;
  usage_contract: { instructions: string };
  environment: { name: string; requirement: string }[];
  compatibility: Record<string, string | null>;
};

/** Addresses published metadata in the explicitly selected workspace. */
export function bundlesUrl(workspace: string): string {
  return `/api/workspaces/${encodeURIComponent(workspace)}/bundles`;
}
