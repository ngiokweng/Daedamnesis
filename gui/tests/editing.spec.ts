import { test, expect } from './fixtures';
import { join } from 'node:path';

test('reviewed admission, safe Markdown preview and edits preserve form and review position across themes', async ({ page, host }) => {
  const reference = host.cliInput(['--workspace', join(host.root, 'alpha'), 'bundle', 'create'], {
    name: 'Import helper', version: '1', usage_contract: { instructions: 'Run externally' }, environment: [], compatibility: {},
  }).result.bundle.reference;
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await page.getByRole('button', { name: 'New Experience', exact: true }).click();
  const editor = page.getByRole('form', { name: 'New Experience' });
  await editor.getByLabel('Title (required)').fill('Import method');
  await editor.getByLabel('Markdown body (required)').fill('# Import method\n\nInspect **DLL imports**.\n\n<script>window.previewExecuted = true</script>\n\n[unsafe](javascript:alert(1))');
  await editor.getByLabel('Additional conditions').fill('Symbols available');
  await editor.getByLabel('Tags').fill('imports, dll');
  await editor.getByLabel('Platform').selectOption('windows');
  await editor.getByLabel('Originating analysis review (required)').selectOption('trusted_automation');
  await editor.getByLabel('Reviewing pipeline (required)').fill('reviewed-analysis');
  await editor.getByRole('button', { name: 'Add Bundle reference', exact: true }).click();
  await editor.getByLabel('Bundle identity 1', { exact: true }).fill(reference.id);
  await editor.getByLabel('Version 1', { exact: true }).fill(reference.version);
  await editor.getByRole('button', { name: 'Preview Markdown', exact: true }).click();
  const preview = editor.getByRole('region', { name: 'Markdown preview' });
  await expect(preview.getByRole('heading', { name: 'Import method' })).toBeVisible();
  await expect(preview.locator('strong')).toHaveText('DLL imports');
  expect(await page.evaluate(() => (window as unknown as { previewExecuted?: boolean }).previewExecuted)).toBeUndefined();
  await expect(preview.locator('a[href^="javascript:"]')).toHaveCount(0);
  for (const name of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name }).click();
    await expect(editor.getByLabel('Title (required)')).toHaveValue('Import method');
    await expect(preview.locator('strong')).toHaveText('DLL imports');
    await expect(editor.getByLabel('Reviewing pipeline (required)')).toHaveValue('reviewed-analysis');
  }
  await editor.getByRole('button', { name: 'Admit Experience', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Import method', exact: true })).toBeVisible();
  const detail = page.getByRole('complementary', { name: 'Experience details' });
  await expect(detail.getByText('Trusted automation: reviewed-analysis')).toBeVisible();
  await page.getByLabel('Search Experiences').fill('Import');
  await page.getByRole('button', { name: 'Apply filters' }).click();
  await detail.getByRole('button', { name: 'Edit Experience', exact: true }).click();
  const edit = page.getByRole('form', { name: 'Edit Experience' });
  await edit.getByLabel('Title (required)').fill('Import callers');
  await edit.getByLabel('Markdown body (required)').fill('# Import callers\n\nInspect **import callers**.\n\n' + 'Follow each caller.\n\n'.repeat(80));
  await edit.getByLabel('Meaningful revision', { exact: true }).check();
  await edit.getByLabel('Revision reason (required)').fill('Method now follows callers');
  await edit.getByLabel('Revision summary (required)').fill('Inspect callers');
  const editorPosition = await page.evaluate(() => window.scrollY);
  for (const name of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name }).click();
    await expect(edit.getByLabel('Title (required)')).toHaveValue('Import callers');
    await expect(edit.getByLabel('Revision reason (required)')).toHaveValue('Method now follows callers');
    expect(await page.evaluate(() => window.scrollY)).toBe(editorPosition);
  }
  await edit.getByRole('button', { name: 'Save changes', exact: true }).click();
  await expect(detail.getByRole('heading', { name: 'Import callers', level: 2, exact: true })).toBeAttached();
  await expect(page.getByLabel('Search Experiences')).toHaveValue('Import');
  await detail.evaluate(element => { element.scrollTop = 450; });
  const position = await detail.evaluate(element => element.scrollTop);
  expect(position).toBeGreaterThan(0);
  await page.getByRole('button', { name: /Graphite/ }).click();
  expect(await detail.evaluate(element => element.scrollTop)).toBe(position);
  await page.reload();
  await page.getByRole('button', { name: 'Import callers', exact: true }).click();
  await expect(detail.getByRole('heading', { name: 'Import callers', level: 2, exact: true })).toBeVisible();
  const listing = await page.request.get(`${host.url}api/workspaces/alpha/experiences`);
  const id = (await listing.json()).result.items[0].id;
  const persisted = host.cli('--workspace', join(host.root, 'alpha'), 'read', id).result.experience;
  expect(persisted.tags).toEqual(['imports', 'dll']);
  expect(persisted.bundle_references).toEqual([reference]);
  expect(persisted.revisions[0].context.reason).toBe('Method now follows callers');
});

test('title-only edits preserve exact conditions and stale rejection retains the unsaved form', async ({ page, host }) => {
  const args = ['--workspace', join(host.root, 'alpha')];
  const admitted = host.cliInput([...args, 'admit'], {
    title: 'Reviewed method', content: 'Inspect imports.', applicability: { facets: {}, conditions: ['  Symbols available  '] }, tags: [], review: 'human',
  }).result.experience;
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await page.getByRole('button', { name: 'Reviewed method', exact: true }).click();
  const detail = page.getByRole('complementary', { name: 'Experience details' });
  await detail.getByRole('button', { name: 'Edit Experience', exact: true }).click();
  const form = page.getByRole('form', { name: 'Edit Experience' });
  await form.getByLabel('Title (required)').fill('Title correction');
  await form.getByRole('button', { name: 'Save changes', exact: true }).click();
  await expect(detail.getByRole('heading', { name: 'Title correction', level: 2 })).toBeAttached();
  const current = host.cli(...args, 'read', admitted.id).result;
  expect(current.experience.applicability.conditions).toEqual(['  Symbols available  ']);
  expect(current.experience.revisions).toEqual([]);
  await detail.getByRole('button', { name: 'Edit Experience', exact: true }).click();
  await form.getByLabel('Title (required)').fill('Unsaved stale title');
  host.cliInput([...args, 'update-content'], { request_id: 'external-correction', experience_id: admitted.id, expected_state: current.state_token, content: 'Inspect the imports.', change: 'textual_correction' });
  await form.getByRole('button', { name: 'Save changes', exact: true }).click();
  await expect(form.getByRole('alert')).toContainText('state changed');
  await page.getByRole('button', { name: /Graphite/ }).click();
  await expect(form.getByLabel('Title (required)')).toHaveValue('Unsaved stale title');
  expect(host.cli(...args, 'read', admitted.id).result.experience.content).toBe('Inspect the imports.');
  expect(host.cli(...args, 'read', admitted.id).result.experience.title).toBe('Title correction');
});
