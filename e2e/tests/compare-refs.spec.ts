import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { compareRefs, historyRows } from '../helpers/fixtures';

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

async function openCompare(page: Page): Promise<void> {
  await openRepoTab(page, 'Comparar');
  await expect(page.locator('.compare-view')).toBeVisible();
  await expect(page.locator('.compare-summary')).toBeVisible();
}

const fileRows = (page: Page) => page.locator('.compare-files .file-tree-row:not(.dir)');
const ahead = (page: Page) => page.locator('.compare-side.ahead .compare-commit');
const behind = (page: Page) => page.locator('.compare-side.behind .compare-commit');

test.describe('F-30 E2E · Comparar ramas, tags o commits', () => {
  test('compara la rama actual con main: estado, merge base, commits y diff agregado', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openCompare(page);

    await expect
      .poll(async () => (await calls(page, 'vc.compareRefs')).map((c) => c.payload))
      .toContainEqual(expect.objectContaining({ base: 'main', compared: 'develop' }));
    await expect(page.locator('.compare-state')).toHaveText('Divergidas');
    await expect(page.locator('.compare-state')).toHaveClass(/diverged/);
    await expect(page.locator('.compare-counts')).toContainText('↑2');
    await expect(page.locator('.compare-counts')).toContainText('↓1');
    await expect(page.locator('.compare-merge-base')).toContainText(
      compareRefs.mergeBase.slice(0, 7),
    );
    await expect(ahead(page)).toHaveCount(2);
    await expect(behind(page)).toHaveCount(1);
    await expect(behind(page).first()).toContainText('fix: hotfix en main');
    await expect(behind(page).first()).toContainText('Elena Docs');
    await expect(fileRows(page)).toHaveCount(3);
    await expect(page.locator('.compare-files .st').first()).toBeVisible();

    // El diff reutiliza el visor del detalle de commit.
    await fileRows(page).filter({ hasText: 'README.md' }).click();
    await expect(page.locator('.compare-diff .diff')).toContainText('Línea de la comparación');
    await expect
      .poll(async () => (await calls(page, 'vc.compareFileDiff')).map((c) => c.payload.path))
      .toEqual(['README.md']);

    // Un clic en un commit abre su detalle en el Historial.
    await ahead(page).first().click();
    await expect(page.getByRole('tab', { name: 'Historial' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(page.locator('.graph-row.selected')).toContainText(historyRows[0].summary);
  });

  test('los filtros de ruta, autor y ambos lados acotan commits y archivos', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openCompare(page);
    await expect(fileRows(page)).toHaveCount(3);

    await page.locator('.compare-files .files-filter').fill('README');
    await expect(fileRows(page)).toHaveCount(1);
    await expect(ahead(page)).toHaveCount(1);
    await expect(behind(page)).toHaveCount(1);
    await page.locator('.compare-files .files-filter').fill('');

    await page.locator('.compare-author').selectOption('Luis Masa');
    await expect(ahead(page)).toHaveCount(1);
    await expect(behind(page)).toHaveCount(0);
    await expect(fileRows(page)).toHaveCount(1);
    await expect(fileRows(page).first()).toContainText('a11y.spec.ts');
    await page.locator('.compare-author').selectOption('');

    await page.getByLabel('Solo archivos cambiados en ambos lados').check();
    await expect(fileRows(page)).toHaveCount(1);
    await expect(fileRows(page).first()).toContainText('README.md');
  });

  test('si es fast-forward lo indica y precarga el merge --ff-only', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        compareRefs: { ...compareRefs, state: 'fast-forward', behind: 0, behindCommits: [] },
      },
    });
    await openMainRepo(page);
    await openCompare(page);

    await expect(page.locator('.compare-state')).toHaveText('Avance rápido posible');
    await page.locator('.compare-merge').click();
    const wizard = page.getByRole('dialog', { name: 'Fusionar ramas' });
    await expect(wizard).toBeVisible();
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard.getByRole('radio', { checked: true })).toContainText('ff-only');
    await expect(wizard.locator('.cmd-preview')).toContainText(
      'git switch main && git merge --ff-only develop',
    );
  });

  test('«Comparar con…» de la barra lateral, recientes y paleta', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    // Menú contextual de la rama remota origin/develop.
    await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Remoto' }).click();
    const remoteGroup = page.locator('.sidebar .remote-group', {
      has: page.locator('.remote-name', { hasText: /^origin$/ }),
    });
    await remoteGroup
      .locator('.side-item', { hasText: 'develop' })
      .first()
      .click({ button: 'right' });
    const menu = page.getByRole('menu', { name: 'Comparar origin/develop con otra rama' });
    await menu.getByRole('menuitem', { name: 'Comparar con…' }).click();
    await expect(page.locator('.compare-view')).toBeVisible();
    await expect
      .poll(async () => (await calls(page, 'vc.compareRefs')).at(-1)?.payload)
      .toEqual(expect.objectContaining({ base: 'main', compared: 'origin/develop' }));
    await expect(page.locator('.compare-recent-item').first()).toHaveText(
      'main ↔ origin/develop',
    );

    // Cambiar de vista y volver con la paleta conserva la comparación.
    await page.getByRole('tab', { name: 'Historial' }).click();
    await page.keyboard.press('Control+K');
    await page.getByRole('combobox', { name: 'Buscar comandos' }).fill('comparar');
    await expect(
      page.getByRole('option').filter({ hasText: 'Comparar ramas, tags o commits' }),
    ).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Enter');
    await expect(page.locator('.compare-view')).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Comparar' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
  });

  test('acciones: asistente con el contexto, PR y rebase precargados', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openCompare(page);

    await page.locator('.compare-assistant').click();
    await expect(page.locator('.assistant-chips .chip')).toContainText('Rama main...develop');

    await page.locator('.compare-pr').click();
    const pr = page.getByRole('dialog', { name: 'Nueva pull request' });
    await expect(pr).toBeVisible();
    await expect(pr.locator('.gh-branch-flow')).toHaveText(/develop\s*→\s*main/);
    await pr.getByRole('button', { name: 'Cancelar' }).first().click();
    await expect(pr).toBeHidden();

    await page.locator('.compare-rebase').click();
    const rebase = page.getByRole('dialog', { name: 'Rebase interactivo' });
    await expect(rebase).toBeVisible();
    await expect(rebase.locator('.cmd-preview').first()).toContainText('git rebase -i main');
  });
});
