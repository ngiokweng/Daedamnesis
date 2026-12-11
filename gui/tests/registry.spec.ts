import { test, expect } from './fixtures';
import { mkdirSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

test('initialize opens in one window and retains form state across both themes', async ({ page, context, host }) => {
  const other = await context.newPage();
  await other.goto(`${host.url}workspace?workspace=beta`);
  // Start with no CLI saved selection, including no registrations.
  host.cli('workspace', 'remove', 'alpha');
  host.cli('workspace', 'remove', 'beta');
  await page.goto(host.url);
  await page.getByRole('button', { name: 'Initialize new workspace', exact: true }).click();
  await page.getByLabel('Registry name (required)').fill('gamma');
  await page.getByLabel('Absolute directory path (required)').fill(join(host.root, 'gamma'));
  await page.getByRole('button', { name: 'B · Graphite' }).click();
  await expect(page.getByLabel('Registry name (required)')).toHaveValue('gamma');
  await expect(page.getByLabel('Absolute directory path (required)')).toHaveValue(join(host.root, 'gamma'));
  await page.getByRole('button', { name: 'A · Ink' }).click();
  await page.getByRole('button', { name: 'Initialize and open', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'gamma', exact: true })).toBeVisible();
  expect(host.cli('workspace', 'list').result.current).toBeNull();
  expect(host.cli('workspace', 'list').result.workspaces.map((entry: { name: string }) => entry.name)).toEqual(['gamma']);
  await expect(other).toHaveURL(/workspace=beta/);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'gamma', exact: true })).toBeVisible();
});

test('unregister retains knowledge and CLI path, and existing registration rejects invalid directories', async ({ page, context, host }) => {
  const admitted = host.cliInput(['--workspace', join(host.root, 'alpha'), 'admit'], {
    request_id: 'registry-preservation', title: 'Retained method', content: 'Retain the actual admitted method.',
    applicability: { facets: {}, conditions: [] }, tags: [], review: 'human',
  }).result.experience;
  const other = await context.newPage();
  await other.goto(`${host.url}workspace?workspace=beta`);
  await page.goto(host.url);
  await page.getByRole('button', { name: 'Remove registration alpha', exact: true }).click();
  await expect(page.getByText('Experiences, Bundles and evidence remain on disk.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Confirm removal alpha', exact: true }).click();
  await expect(page.getByRole('link', { name: 'Open alpha', exact: true })).toHaveCount(0);
  expect(host.cli('workspace', 'current').result.source).toBe('selected');
  expect(host.cli('read', admitted.id).result.experience.content).toBe(admitted.content);
  await page.getByRole('button', { name: 'Register existing workspace', exact: true }).click();
  await page.getByLabel('Registry name (required)').fill('restored');
  const empty = join(host.root, 'empty');
  mkdirSync(empty);
  await page.getByLabel('Absolute directory path (required)').fill(empty);
  await page.getByRole('button', { name: 'Register and open', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('not initialized');
  expect(readdirSync(empty)).toEqual([]);
  await page.getByRole('button', { name: 'B · Graphite' }).click();
  await expect(page.getByRole('alert')).toContainText('not initialized');
  await expect(page.getByLabel('Registry name (required)')).toHaveValue('restored');
  await page.getByLabel('Absolute directory path (required)').fill(join(host.root, 'alpha'));
  await page.getByRole('button', { name: 'Register and open', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'restored', exact: true })).toBeVisible();
  expect(host.cli('read', admitted.id).result.experience.content).toBe(admitted.content);
  await expect(other.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});
