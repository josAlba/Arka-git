import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { REPO, ignorePreview, status } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
      ).__ARKA_E2E__.calls.filter((call) => call.type === t),
    type,
  );
}

const withUntracked = {
  ...status,
  unstaged: [
    ...status.unstaged,
    { path: 'logs/app.log', index: 'untracked', worktree: 'untracked' },
  ],
};

async function openChanges(page: Page, fixtures: Record<string, unknown> = {}) {
  await gotoProjects(page, { fixtures: { status: withUntracked, ...fixtures } });
  await openMainRepo(page);
  await page.getByRole('tab', { name: /^Cambios/ }).click();
}

test.describe('F-27 E2E · Ignorar desde Cambios', () => {
  test('el menú contextual ofrece las cuatro opciones', async ({ page }) => {
    await openChanges(page);
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    const menu = page.getByRole('menu', { name: 'Ignorar logs/app.log' });
    await expect(menu.getByRole('menuitem')).toHaveText([
      'Ignorar este archivo',
      'Ignorar todos los *.log',
      'Ignorar la carpeta',
      'Excluir solo en local',
    ]);
    // En la raíz no hay carpeta que ignorar.
    await page.locator('.ctx-backdrop').click();
    await page
      .locator('.file-row', { hasText: 'README.md' })
      .getByRole('button', { name: 'Ignorar…' })
      .click();
    await expect(
      page.getByRole('menu', { name: 'Ignorar README.md' }).getByRole('menuitem'),
    ).toHaveText(['Ignorar este archivo', 'Ignorar todos los *.md', 'Excluir solo en local']);
  });

  test('previsualiza la línea y el archivo y confirma', async ({ page }) => {
    await openChanges(page);
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar todos los *.log' }).click();

    const wizard = page.getByRole('dialog', { name: 'Ignorar por extensión' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.ignore-file')).toHaveText('.gitignore');
    await expect(wizard.locator('.cmd-preview')).toHaveText(ignorePreview.pattern);
    await wizard.getByRole('button', { name: 'Ignorar', exact: true }).click();
    await expect(wizard).toBeHidden();

    const added = await calls(page, 'vc.ignore.add');
    expect(added.map((c) => c.payload)).toEqual([
      { repo: REPO, path: 'logs/app.log', kind: 'extension', target: 'gitignore', untrack: false },
    ]);
  });

  test('«Excluir solo en local» escribe en .git/info/exclude', async ({ page }) => {
    await openChanges(page, {
      ignorePreview: { ...ignorePreview, pattern: '/logs/app.log', file: '.git/info/exclude' },
    });
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Excluir solo en local' }).click();
    const wizard = page.getByRole('dialog', { name: 'Excluir solo en este clon' });
    await expect(wizard.locator('.ignore-file')).toHaveText('.git/info/exclude');
    await wizard.getByRole('button', { name: 'Ignorar', exact: true }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.ignore.add')).map((c) => c.payload.target))
      .toEqual(['exclude']);
  });

  test('si ya tiene seguimiento ofrece git rm --cached con confirmación', async ({ page }) => {
    await openChanges(page, {
      ignorePreview: {
        ...ignorePreview,
        pattern: '/README.md',
        tracked: true,
        affected: 'README.md',
      },
    });
    await page.locator('.file-row', { hasText: 'README.md' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar este archivo' }).click();
    const wizard = page.getByRole('dialog', { name: 'Ignorar el archivo' });
    await expect(wizard.locator('.callout.warn')).toContainText('Git ya sigue esta ruta');
    await wizard.getByText('Dejar de seguirla (git rm --cached)').click();
    await expect(wizard.locator('.cmd-preview').last()).toHaveText(
      'git rm --cached -r -- README.md',
    );
    await wizard.getByRole('button', { name: 'Ignorar y dejar de seguir' }).click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.ignore.add')).map((c) => c.payload.untrack))
      .toEqual([true]);
  });

  test('una regla ya presente no se puede volver a añadir', async ({ page }) => {
    await openChanges(page, { ignorePreview: { ...ignorePreview, alreadyPresent: true } });
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar todos los *.log' }).click();
    const wizard = page.getByRole('dialog', { name: 'Ignorar por extensión' });
    await expect(wizard.locator('.callout.info')).toContainText('ya está en el archivo');
    await expect(wizard.getByRole('button', { name: 'Ignorar', exact: true })).toBeDisabled();
  });
});
