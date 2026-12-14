import { test, expect } from './fixtures';
import { join } from 'node:path';

test('complete Experience browsing keeps workspace, query, selection and reading position across themes', async ({ page, context, host }) => {
  const submit = (workspace: string, command: string, input: unknown) => host.cliInput(['--workspace', join(host.root, workspace), command], input).result;
  let last: any;
  for (let index = 0; index < 103; index++) {
    last = submit('alpha', 'admit', { title: `Import ${String(index).padStart(3, '0')}`, content: `Detailed import method ${index}.\n\n${'Follow imports and inspect their callers.\n'.repeat(60)}`, applicability: { facets: { platform: 'linux' }, conditions: ['Symbols available'] }, tags: ['imports'], review: 'human' }).experience;
  }
  const current = host.cli('--workspace', join(host.root, 'alpha'), 'read', last.id).result;
  submit('alpha', 'lifecycle', { request_id: 'retire-last', experience_id: last.id, expected_state: current.state_token, target: 'retired', revision: { reason: 'Superseded by relocation analysis', summary: 'Retained for history', triggering_feedback: null } });
  submit('beta', 'admit', { title: 'Only beta method', content: 'Inspect beta symbols.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' });
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await expect(page.getByRole('status')).toContainText('102 Experiences');
  await page.getByLabel('Lifecycle').selectOption('');
  await page.getByLabel('Sort by').selectOption('title');
  await expect(page.getByRole('status')).toContainText('103 Experiences');
  for (let pageNumber = 0; pageNumber < 4; pageNumber++) await page.getByRole('button', { name: 'Next page' }).click();
  await page.getByRole('button', { name: 'Import 102', exact: true }).click();
  const detail = page.getByRole('complementary', { name: 'Experience details' });
  await expect(detail.getByText(/Superseded by relocation analysis/).filter({visible:true})).toBeVisible();
  await expect(detail.getByText('Detailed import method 102.', { exact: true })).toBeVisible();
  await page.getByLabel('Search Experiences').fill('Import 102');
  await page.getByLabel('Lifecycle', { exact: true }).selectOption('retired');
  await page.getByLabel('Sort by').selectOption('updated_at');
  await expect(page.getByRole('status')).toContainText('1 Experience');
  await detail.evaluate(element => { element.scrollTop = 500; });
  const position = await detail.evaluate(element => element.scrollTop);
  expect(position).toBeGreaterThan(0);
  for (const name of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name }).click();
    await expect(page.getByLabel('Search Experiences')).toHaveValue('Import 102');
    await expect(page.getByLabel('Lifecycle', { exact: true })).toHaveValue('retired');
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
