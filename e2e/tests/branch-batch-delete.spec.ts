import { expect, test, type Page } from '@playwright/test';

import { fixtures } from '../helpers/fixtures';
import { gotoProjects, openMainRepo } from '../helpers/app';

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

function branch(
  shortName: string,
  opts: Partial<Record<string, unknown>> = {},
): Record<string, unknown> {
  return {
    name: `refs/heads/${shortName}`,
    shortName,
    kind: 'local',
    head: fixtures.history.rows[0].hash,
    isCurrent: false,
    upstream: null,
    ahead: 0,
    behind: 0,
    counterpart: false,
    ...opts,
  };
}

const branches = {
  ...fixtures.branches,
  local: [
    branch('develop', {
      isCurrent: true,
      upstream: 'origin/develop',
      ahead: 1,
      counterpart: true,
    }),
    branch('main', { upstream: 'origin/main', counterpart: true }),
    branch('feature/a'),
    branch('feature/b', { ahead: 2 }),
    branch('feature/backup'),
  ],
};

const branchDeletePreview = { 'feature/b': { merged: false } };

const branchRow = (page: Page, name: string) =>
  page.locator(`#repo-sidebar .branch-row[data-branch="${name}"]`);
const branchButton = (page: Page, name: string) =>
  branchRow(page, name).locator('.side-item.branch');
const folderRow = (page: Page, path: string) =>
  page.locator(`#repo-sidebar .branch-folder-row[data-folder="${path}"]`);
const dialog = (page: Page) => page.getByRole('dialog');

test.describe('#407 F-05 · selección múltiple y borrado en lote de ramas', () => {
  test.beforeEach(async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { branches, branchDeletePreview } });
    await openMainRepo(page);
    await expect(branchRow(page, 'feature/a')).toBeVisible();
  });

  test('seleccionar la carpeta selecciona todas sus ramas, resume y borra por rama sin abortar', async ({
    page,
  }) => {
    const folder = folderRow(page, 'feature');
    await folder.locator('.branch-check').check();

    await expect(branchRow(page, 'feature/a').locator('.branch-check')).toBeChecked();
    await expect(branchRow(page, 'feature/b').locator('.branch-check')).toBeChecked();
    await expect(branchRow(page, 'feature/backup').locator('.branch-check')).toBeChecked();
    const bar = page.locator('.branch-selection-bar');
    await expect(bar).toContainText('3 seleccionadas');
    await expect(bar.locator('.branch-delete-selected')).toHaveText(
      /Eliminar seleccionadas \(3\)/,
    );

    await bar.locator('.branch-delete-selected').click();
    const d = dialog(page);
    await expect(d).toContainText('Eliminar 3 ramas');
    const entry = (name: string) => d.locator(`[data-branch-delete-entry="${name}"]`);
    await expect(entry('feature/a')).toContainText('Fusionada');
    await expect(entry('feature/a').locator('[data-branch-tip]')).toHaveText(
      fixtures.history.rows[0].hash,
    );
    await expect(entry('feature/b')).toContainText('Sin fusionar');
    await expect(entry('feature/b')).toContainText('2 commits sin subir');
    await expect(entry('feature/backup')).toContainText('En worktree');
    await expect(entry('feature/backup')).toContainText('Se omitirá');
    await expect(d).toContainText('no se pueden borrar');

    // Sin forzar: feature/b falla, feature/a se borra y feature/backup se omite.
    await d.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(d).toContainText('git branch -d feature/a feature/b');
    await d.getByRole('button', { name: 'Eliminar ramas' }).click();

    await expect(
      d.locator('[data-branch-result="feature/a"]'),
    ).toHaveAttribute('data-result-status', 'deleted');
    await expect(
      d.locator('[data-branch-result="feature/b"]'),
    ).toHaveAttribute('data-result-status', 'failed');
    await expect(
      d.locator('[data-branch-result="feature/b"]'),
    ).toContainText('no está fusionada');
    await expect(
      d.locator('[data-branch-result="feature/backup"]'),
    ).toHaveAttribute('data-result-status', 'skipped');
    await expect(
      d.locator('[data-branch-result="feature/backup"]'),
    ).toContainText('worktree');

    const [deleteCall] = await calls(page, 'vc.deleteBranches');
    expect(deleteCall.payload).toMatchObject({
      names: ['feature/a', 'feature/b', 'feature/backup'],
      force: false,
    });
    await d.getByRole('button', { name: 'Cerrar' }).click();
  });

  test('la opción de forzar es explícita y borra las no fusionadas', async ({ page }) => {
    await folderRow(page, 'feature').locator('.branch-check').check();
    await page.locator('.branch-selection-bar .branch-delete-selected').click();
    const d = dialog(page);
    const force = d.getByRole('switch');
    await expect(force).not.toBeChecked();
    await force.check();
    await expect(d).toContainText('El borrado forzado puede hacer que pierdas commits');

    await d.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(d).toContainText('git branch -D feature/a feature/b');
    await d.getByRole('button', { name: 'Eliminar ramas' }).click();

    await expect(
      d.locator('[data-branch-result="feature/b"]'),
    ).toHaveAttribute('data-result-status', 'deleted');
    await expect(
      d.locator('[data-branch-result="feature/backup"]'),
    ).toHaveAttribute('data-result-status', 'skipped');
    const [deleteCall] = await calls(page, 'vc.deleteBranches');
    expect(deleteCall.payload).toMatchObject({ force: true });
  });

  test('Ctrl+clic y Mayús+clic seleccionan varias ramas y quitar selección las limpia', async ({
    page,
  }) => {
    await branchButton(page, 'feature/a').click({ modifiers: ['ControlOrMeta'] });
    await expect(branchRow(page, 'feature/a').locator('.branch-check')).toBeChecked();
    const selection = page.locator('.branch-selection-bar');
    await expect(selection).toContainText('1 seleccionada');
    expect(await selection.evaluate(el => el.clientHeight)).toBeLessThanOrEqual(40);
    await expect(selection.locator('.branch-delete-selected')).toHaveAccessibleName('Eliminar seleccionadas (1)');

    await branchButton(page, 'feature/b').click({ modifiers: ['Shift'] });
    await expect(branchRow(page, 'feature/a').locator('.branch-check')).toBeChecked();
    await expect(branchRow(page, 'feature/b').locator('.branch-check')).toBeChecked();
    await expect(page.locator('.branch-selection-bar')).toContainText('2 seleccionadas');

    await page.locator('.branch-clear-selection').click();
    await expect(page.locator('.branch-selection-bar')).toHaveCount(0);
    await expect(branchRow(page, 'feature/a').locator('.branch-check')).not.toBeChecked();
  });

  test('el menú de la carpeta abre el wizard y la rama actual se omite con aviso', async ({
    page,
  }) => {
    await branchRow(page, 'develop').locator('.branch-check').check();
    await folderRow(page, 'feature').locator('.side-item.branch-folder').click({ button: 'right' });
    const menu = page.locator('.side-folder-menu');
    await expect(menu).toBeVisible();
    await menu.locator('.side-folder-select').click();
    // La carpeta se añade a la selección de la rama actual.
    await expect(page.locator('.branch-selection-bar')).toContainText('4 seleccionadas');

    await folderRow(page, 'feature').locator('.side-item.branch-folder').click({ button: 'right' });
    await page.locator('.side-folder-menu .side-folder-delete').click();
    const d = dialog(page);
    await expect(d).toContainText('Eliminar 3 ramas');
    await expect(d.locator('[data-branch-delete-entry="develop"]')).toHaveCount(0);
    await expect(d.locator('[data-branch-delete-entry="feature/backup"]')).toContainText('Se omitirá');
    await d.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(d).toContainText('git branch -d feature/a feature/b');
    await d.getByRole('button', { name: 'Cancelar' }).click();

    // Solo la rama actual: se omite con aviso y no hay nada que borrar.
    await page.locator('.branch-clear-selection').click();
    await branchRow(page, 'develop').locator('.branch-check').check();
    await page.locator('.branch-delete-selected').click();
    const only = dialog(page);
    await expect(only.locator('[data-branch-delete-entry="develop"]')).toContainText('Rama actual');
    await expect(only.locator('[data-branch-delete-entry="develop"]')).toContainText('Se omitirá');
    await expect(only).toContainText('No hay ramas que se puedan borrar en esta selección.');
    await expect(only.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();
  });
});
