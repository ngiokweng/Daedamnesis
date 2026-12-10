import { test, expect } from './fixtures';
import { renameSync } from 'node:fs';
import { join } from 'node:path';

test('two windows independently open real workspaces and preserve the CLI saved selection', async ({ page, context, host }) => {
  const other = await context.newPage();
  await page.goto(host.url);
  await other.goto(host.url);
  await expect(page.getByRole('heading', { name: 'Choose a workspace' })).toBeVisible();
  await page.getByRole('link', { name: 'Open alpha' }).click();
  await other.getByRole('link', { name: 'Open beta' }).click();
  await expect(page.getByRole('heading', { name: 'alpha', exact: true })).toBeVisible();
  await expect(other.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'alpha', exact: true })).toBeVisible();
  await expect(other.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});

test('Ink and Graphite preserve chooser disclosures', async ({ page, host }) => {
  await page.goto(host.url);
  await page.getByText('Register a workspace with the CLI', { exact: true }).click();
  await page.getByRole('button', { name: 'B · Graphite' }).click();
  await expect(page.getByRole('button', { name: 'B · Graphite' })).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme)).toBe('dark');
  await expect(page.locator('details')).toHaveAttribute('open', '');
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});

test('an unavailable registration reports its core error and lets the user choose another workspace by keyboard', async ({ page, host }) => {
  await page.goto(host.url);
  await expect(page.getByRole('link', { name: 'Open alpha' })).toBeVisible();
  renameSync(join(host.root, 'alpha'), join(host.root, 'moved-alpha'));
  await page.getByRole('link', { name: 'Open alpha' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toContainText('initialize it with ddm --workspace PATH init');
  await expect(page.getByText('Workspace ready', { exact: true })).toHaveCount(0);
  await page.getByRole('link', { name: 'Choose another workspace' }).click();
  await page.getByRole('link', { name: 'Open beta' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  await expect(page.getByText('Workspace ready', { exact: true })).toBeVisible();
  expect(host.cli('workspace', 'list').result.current).toBe('alpha');
});


test('a rebound registration never retargets an already selected window or its unsaved admission', async ({ page, context, host }) => {
  await page.goto(host.url);
  await page.getByRole('link', { name: 'Open alpha', exact: true }).click();
  await expect(page.getByText('Workspace ready', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'New Experience', exact: true }).click();
  const form = page.getByRole('form', { name: 'New Experience', exact: true });
  await form.getByLabel('Title (required)').fill('Unsaved original method');
  await form.getByLabel('Markdown body (required)').fill('Belongs only in the original workspace.');
  await form.getByLabel('Originating analysis review (required)').selectOption('human');
  const originalUrl = page.url();
  const other = await context.newPage();
  await other.goto(host.url);
  await other.getByRole('button', { name: 'Remove registration alpha', exact: true }).click();
  await other.getByRole('button', { name: 'Confirm removal alpha', exact: true }).click();
  await other.getByRole('button', { name: 'Initialize new workspace', exact: true }).click();
  await other.getByLabel('Registry name (required)').fill('alpha');
  await other.getByLabel('Absolute directory path (required)').fill(join(host.root, 'replacement-\u77e5\u8b58'));
  await other.getByRole('button', { name: 'Initialize and open', exact: true }).click();
  await expect(other.getByText('Workspace ready', { exact: true })).toBeVisible();
  await form.getByRole('button', { name: 'Admit Experience', exact: true }).click();
  await expect(form.getByRole('alert')).toContainText('registration changed');
  await expect(form.getByLabel('Title (required)')).toHaveValue('Unsaved original method');
  expect(host.cli('--workspace', join(host.root, 'replacement-\u77e5\u8b58'), 'export').experiences).toEqual([]);
  expect(host.cli('--workspace', join(host.root, 'alpha'), 'export').experiences).toEqual([]);
  await page.getByRole('link', { name: 'Agent Reports', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('registration changed');
  await page.reload();
  await expect(page.getByRole('alert')).toContainText('registration changed');
  await page.goto(originalUrl);
  await expect(page.getByRole('alert')).toContainText('registration changed');
  await page.getByRole('link', { name: 'Choose another workspace', exact: true }).click();
  await page.getByRole('link', { name: 'Open alpha', exact: true }).click();
  await expect(page.getByText('Workspace ready', { exact: true })).toBeVisible();
  await expect(page.locator('.context-bar code')).toHaveText(await other.locator('.context-bar code').innerText());
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});
