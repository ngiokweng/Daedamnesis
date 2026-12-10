export type RegisteredWorkspace = { name: string; path: string; current: boolean };
export type RegistryListing = { current: string | null; workspaces: RegisteredWorkspace[] };
export type WorkspaceContext = { name: string; path: string };

/** Reads the shared core through the HTTP adapter and surfaces actionable errors. */
export async function get<T>(url: string, signal?: AbortSignal): Promise<T> {
  const response = await fetch(url, { signal, cache: 'no-store' });
  const envelope = await response.json();
  if (!response.ok || !envelope.ok) {
    throw new Error(envelope.error?.message ?? `Request failed (${response.status})`);
  }
  return envelope.result as T;
}

/** Sends an explicit registry operation and returns its core-validated workspace identity. */
export async function mutate<T>(url: string, method: 'POST' | 'DELETE', input?: unknown): Promise<T> {
  const response = await fetch(url, {
    method, headers: { 'Content-Type': 'application/json' },
    body: input === undefined ? undefined : JSON.stringify(input),
  });
  const envelope = await response.json();
  if (!response.ok || !envelope.ok) {
    throw new Error(envelope.error?.message ?? `Request failed (${response.status})`);
  }
  return envelope.result as T;
}

/** Keeps workspace identity explicit in every link and HTTP operation. */
export function workspaceUrl(name: string): string {
  return `/workspace?${new URLSearchParams({ workspace: name })}`;
}
