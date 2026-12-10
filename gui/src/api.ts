export type RegisteredWorkspace = { name: string; path: string; current: boolean };
export type RegistryListing = { current: string | null; workspaces: RegisteredWorkspace[] };
export type WorkspaceContext = { name: string; path: string };

/** Reads the shared core through the HTTP adapter and surfaces actionable errors. */
export async function get<T>(url: string, signal?: AbortSignal): Promise<T> {
  const response = await fetch(url, { signal, cache: 'no-store', headers: selectedWorkspaceHeaders() });
  const envelope = await response.json();
  if (!response.ok || !envelope.ok) {
    throw new Error(envelope.error?.message ?? `Request failed (${response.status})`);
  }
  return envelope.result as T;
}

/** Sends a POST or DELETE to url with optional JSON input, returning the core envelope.result.
 * Knowledge requests carry this window's canonical path binding; registry operations ignore it.
 */
export async function mutate<T>(url: string, method: 'POST' | 'DELETE', input?: unknown): Promise<T> {
  const response = await fetch(url, {
    method, headers: { 'Content-Type': 'application/json', ...selectedWorkspaceHeaders() },
    body: input === undefined ? undefined : JSON.stringify(input),
  });
  const envelope = await response.json();
  if (!response.ok || !envelope.ok) {
    throw new Error(envelope.error?.message ?? `Request failed (${response.status})`);
  }
  return envelope.result as T;
}

/** Builds a workspace link from name and canonical path, preserving the window selection by default. */
export function workspaceUrl(name: string, path = new URLSearchParams(location.search).get('path') ?? undefined): string {
  const params = new URLSearchParams({ workspace: name });
  if (path) params.set('path', path);
  return `/workspace?${params}`;
}

/** Encodes the current URL's canonical path as an ASCII JSON header for the HTTP context guard. */
function selectedWorkspaceHeaders(): Record<string, string> {
  const path = new URLSearchParams(location.search).get('path');
  return path === null ? {} : { 'X-Daedamnesis-Workspace': JSON.stringify(path).replace(/[\u007f-\uffff]/g, character => `\\u${character.charCodeAt(0).toString(16).padStart(4, '0')}`) };
}

/** Returns a form-local request identity: retry unchanged JSON input; allocate anew for changed input. */
export function requestAttempt(previous: { serialized: string; requestId: string } | undefined, input: unknown) {
  const serialized = JSON.stringify(input);
  return previous?.serialized === serialized ? previous : { serialized, requestId: crypto.randomUUID() };
}
