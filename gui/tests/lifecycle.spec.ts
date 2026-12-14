import { test, expect } from './fixtures';
import { join } from 'node:path';

for (const theme of ['Ink', 'Graphite']) {
  test(`reasoned lifecycle maintenance and removal retain readable evidence in ${theme}`, async ({ page, host }) => {
    const args = ['--workspace', join(host.root, 'alpha')];
    const original = host.cliInput([...args, 'admit'], {
      title: 'Import maintenance', content: 'Follow import callers.',
      applicability: { facets: {}, conditions: [] }, tags: [], review: 'human',
    }).result.experience;
    await page.goto(`${host.url}workspace?workspace=alpha`);
    await page.getByRole('button', { name: new RegExp(theme) }).click();
    await page.getByRole('button', { name: 'Import maintenance', exact: true }).click();
    const dialog = page.getByRole('dialog');
    await page.getByRole('button', { name: 'Retire' }).click();
    await dialog.getByRole('button', { name: 'Retire' }).click();
    await expect(dialog.getByLabel('Reason')).toBeFocused();
    await dialog.getByLabel('Reason').fill('Superseded');
    await dialog.getByRole('button', { name: 'Retire' }).click();
    await expect(page.getByRole('status')).toContainText('No experiences');
    await page.getByLabel('Lifecycle').selectOption('retired');
    await expect(page.getByText(/Superseded/).filter({visible:true})).toBeVisible();
    await page.getByRole('button', { name: 'Restore' }).click();
    await dialog.getByLabel('Reason').fill('Applicable again');
    await dialog.getByRole('button', { name: 'Restore' }).click();
    await expect(page.getByRole('status')).toContainText('No experiences');
    await page.reload();
    await expect(page.getByText('Follow import callers.')).toBeVisible();
    await page.getByText('Details and history').click();
    await expect(page.getByText(/Applicable again/)).toBeVisible();
    const current = host.cli(...args, 'read', original.id).result;
    host.cliInput([...args, 'lifecycle'], { request_id: 'external', experience_id: original.id, expected_state: current.state_token, target: 'deprecated', revision: { reason: 'External review', summary: 'Review', triggering_feedback: null } });
    await page.getByRole('button', { name: 'Retire' }).click();
    await dialog.getByLabel('Reason').fill('Stale proposal');
    await dialog.getByRole('button', { name: 'Retire' }).click();
    await expect(dialog.getByRole('alert')).toContainText('state changed');
    expect(host.cli(...args, 'read', original.id).result.experience.lifecycle).toBe('deprecated');
  });
}
