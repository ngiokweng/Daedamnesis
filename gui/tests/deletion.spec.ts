import { test, expect } from './fixtures';
import { join } from 'node:path';

for (const theme of ['Ink', 'Graphite']) {
  test(`permanent deletion confirms and preserves referenced evidence in ${theme}`, async ({ page, host }) => {
    const args = ['--workspace', join(host.root, 'alpha')];
    const admit = (title: string) => host.cliInput([...args, 'admit'], { request_id: title, title, content: 'Inspect imports.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).result.experience;
    const disposable = admit('Disposable method');
    const retained = admit('Retained method');
    const selection = host.cli(...args, 'report', 'selection', retained.id).result;
    host.cliInput([...args, 'report', 'start'], { request_id: 'apply', selection: { source: 'current', experience_id: retained.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, agent: 'agent', task: 'task', session: 'session', reason: 'Inspect imports' });
    await page.goto(`${host.url}workspace?workspace=alpha`);
    await page.getByRole('button', { name: new RegExp(theme) }).click();
    await page.getByRole('button', { name: disposable.title, exact: true }).click();
    await page.getByRole('button', { name: 'Permanently delete Experience', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: 'Permanently delete Experience?' });
    await expect(dialog.getByRole('button', { name: 'Keep Experience' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(dialog).not.toBeVisible();
    await page.getByRole('button', { name: 'Permanently delete Experience', exact: true }).click();
    await dialog.getByRole('button', { name: 'Delete permanently', exact: true }).click();
    await expect(page.getByText('Permanently deleted Disposable method.', { exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: disposable.title, exact: true })).toHaveCount(0);
    await expect(page.getByRole('heading', { name: 'Select an Experience', exact: true })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('button', { name: disposable.title, exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: retained.title, exact: true }).click();
    await page.getByRole('button', { name: 'Permanently delete Experience', exact: true }).click();
    await dialog.getByRole('button', { name: 'Delete permanently', exact: true }).click();
    await expect(dialog.getByRole('alert')).toContainText('Permanent deletion refused');
    await expect(dialog).toContainText('Agent Report');
    await expect(dialog).toContainText('Application Snapshot');
    await dialog.getByRole('button', { name: 'Keep Experience' }).click();
    const form = page.getByRole('form', { name: 'Maintain lifecycle' });
    await form.getByLabel('Reason (required)').fill('Retain application evidence');
    await form.getByRole('button', { name: 'Remove Experience', exact: true }).click();
    await expect(page.getByRole('definition').filter({ hasText: 'Retain application evidence' })).toBeVisible();
    expect(host.cli(...args, 'read', retained.id).result.experience.lifecycle).toBe('retired');
    expect(host.cliInput([...args, 'report', 'list'], {}).result.total).toBe(1);
  });
}
