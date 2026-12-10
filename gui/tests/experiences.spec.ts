import { test, expect } from './fixtures';
import { execFileSync } from 'node:child_process';
import { join, resolve } from 'node:path';

test('complete Experience browsing keeps workspace, query, selection and reading position across themes', async ({ page, context, host }) => {
  const executable = resolve('../target/debug', process.platform === 'win32' ? 'ddm.exe' : 'ddm');
  const submit = (workspace: string, command: string, input: unknown) => JSON.parse(execFileSync(executable, ['--workspace', join(host.root, workspace), command], { input: JSON.stringify(input), encoding: 'utf8' })).result;
  let last: any;
  for (let index = 0; index < 103; index++) {
    last = submit('alpha', 'admit', { title: `Import ${String(index).padStart(3, '0')}`, content: `Detailed import method ${index}.\n\n${'Follow imports and inspect their callers.\n'.repeat(60)}`, applicability: { facets: { platform: 'linux' }, conditions: ['Symbols available'] }, tags: ['imports'], review: 'human' }).experience;
  }
  const current = host.cli('--workspace', join(host.root, 'alpha'), 'read', last.id).result;
  submit('alpha', 'lifecycle', { request_id: 'retire-last', experience_id: last.id, expected_state: current.state_token, target: 'retired', revision: { reason: 'Superseded by relocation analysis', summary: 'Retained for history', triggering_feedback: null } });
  submit('beta', 'admit', { title: 'Only beta method', content: 'Inspect beta symbols.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' });
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await expect(page.getByRole('status')).toContainText('103 Experiences');
  for (let pageNumber = 0; pageNumber < 4; pageNumber++) await page.getByRole('button', { name: 'Next page' }).click();
  await page.getByRole('button', { name: 'Import 102', exact: true }).click();
  const detail = page.getByRole('complementary', { name: 'Experience details' });
  await expect(detail.getByRole('definition').filter({ hasText: 'Superseded by relocation analysis' })).toBeVisible();
  await expect(detail.getByText('Detailed import method 102.', { exact: false })).toBeVisible();
  await page.getByLabel('Search Experiences').fill('Import 102');
  await page.getByLabel('Lifecycle').selectOption('retired');
  await page.getByLabel('Sort by').selectOption('updated_at:desc');
  await page.getByRole('button', { name: 'Apply filters' }).click();
  await expect(page.getByRole('status')).toContainText('1 Experience');
  await detail.evaluate(element => { element.scrollTop = 500; });
  const position = await detail.evaluate(element => element.scrollTop);
  expect(position).toBeGreaterThan(0);
  for (const name of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name }).click();
    await expect(page.getByLabel('Search Experiences')).toHaveValue('Import 102');
    await expect(page.getByLabel('Lifecycle')).toHaveValue('retired');
    await expect(page.getByRole('button', { name: 'Import 102', exact: true })).toHaveAttribute('aria-pressed', 'true');
    expect(await detail.evaluate(element => element.scrollTop)).toBe(position);
  }
  const other = await context.newPage();
  await other.goto(`${host.url}workspace?workspace=beta`);
  await expect(other.getByRole('button', { name: 'Only beta method', exact: true })).toBeVisible();
  await expect(other.getByRole('button', { name: 'Import 102', exact: true })).toHaveCount(0);
  await expect(page.getByRole('heading', { name: 'Import 102', exact: true })).toBeAttached();
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});
