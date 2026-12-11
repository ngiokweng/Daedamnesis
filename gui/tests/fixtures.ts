import { test as base, expect } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const executable = resolve(process.env.CARGO_TARGET_DIR ?? '../target', 'debug', process.platform === 'win32' ? 'ddm.exe' : 'ddm');

type Host = { url: string; root: string; cli: (...args: string[]) => any; cliInput: (args: string[], input: unknown) => any };

/** Starts a real packaged host with an isolated registry and real core workspaces. */
export const test = base.extend<{ host: Host }>({
  host: async ({}, use) => {
    const root = mkdtempSync(join(tmpdir(), 'ddm-gui-'));
    const env: NodeJS.ProcessEnv = { ...process.env, LOCALAPPDATA: root, XDG_DATA_HOME: root };
    delete env.DAEDAMNESIS_WORKSPACE;
    const cli = (...args: string[]) => JSON.parse(execFileSync(executable, args, { env, encoding: 'utf8' }));
    const cliInput = (args: string[], input: unknown) => JSON.parse(execFileSync(executable, args, { env, input: JSON.stringify(input), encoding: 'utf8' }));
    for (const name of ['alpha', 'beta']) {
      cli('--workspace', join(root, name), 'init');
      cli('workspace', 'add', name, join(root, name));
    }
    const child = spawn(executable, ['gui', '--no-open', '--port', '0'], { env, stdio: ['ignore', 'pipe', 'pipe'] });
    let errors = '';
    child.stderr.on('data', data => { errors += data; });
    const lines = createInterface({ input: child.stdout });
    const exited = new Promise<void>(resolve => child.once('exit', () => resolve()));
    try {
      const ready = await new Promise<any>((resolve, reject) => {
        const timeout = setTimeout(() => reject(new Error(`Host startup timed out: ${errors}`)), 10_000);
        lines.once('line', line => { clearTimeout(timeout); resolve(JSON.parse(line)); });
        child.once('error', error => { clearTimeout(timeout); reject(error); });
        child.once('exit', code => { clearTimeout(timeout); reject(new Error(`Host exited ${code}: ${errors}`)); });
      });
      expect(ready.ok).toBe(true);
      await use({ url: ready.result.url, root, cli, cliInput });
    } finally {
      lines.close();
      child.kill();
      await exited;
      rmSync(root, { recursive: true, force: true });
    }
  },
});
export { expect };
