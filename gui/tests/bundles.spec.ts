import { test, expect } from './fixtures';
import { join } from 'node:path';

test('read the pinned Usage Contract and preserve pins across edits', async ({ page, host }) => {
  const input = (command: string[], value: unknown) => host.cliInput(['--workspace', join(host.root, 'alpha'), ...command], value).result;
  const metadata = { name: 'Import helper', version: '1.0', usage_contract: { instructions: 'Run inspect.py INPUT externally; interpret JSON output.' }, environment: [{ name: 'Python', requirement: '>=3.12' }], compatibility: { platform: 'linux' } };
  const first = input(['bundle', 'create'], metadata).bundle;
  input(['bundle', 'publish'], { ...metadata, id: first.reference.id, version: '2.0', usage_contract: { instructions: 'Run inspect-v2.py INPUT externally.' } });
  const admitted = input(['admit'], { title: 'Import analysis', content: 'Inspect import names.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).experience;
  const initial = host.cli('--workspace', join(host.root, 'alpha'), 'read', admitted.id).result;
  input(['set-bundle-pins'], { request_id: 'initial-pin', experience_id: admitted.id, expected_state: initial.state_token, references: [first.reference], context: { reason: 'Use original helper', summary: 'Pin helper 1.0', triggering_feedback: null } });
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await page.getByRole('button', { name: 'Import analysis', exact: true }).click();
  await page.getByText('Bundles (1)').click();
  await expect(page.getByText(metadata.usage_contract.instructions, { exact: true })).toBeVisible();
  await expect(page.getByText(/>=3.12/)).toBeVisible();
  await expect(page.getByText(/inspect-v2/)).toHaveCount(0);
  await expect(page.getByRole('form')).toHaveCount(0);
  await page.getByRole('button', { name: 'Edit Experience' }).click();
  await page.getByLabel('Title', {exact: true}).fill('Updated title');
  await page.getByRole('button', {name:'Save changes'}).click();
  await expect(page.getByRole('heading', {name:'Updated title'})).toBeVisible();
  expect(host.cli('--workspace', join(host.root, 'alpha'), 'read', admitted.id).result.experience.bundle_references).toEqual([first.reference]);
});
