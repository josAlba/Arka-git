import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { sparseMonorepo } from '../helpers/fixtures';
import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
const SHOTS = process.env.SPARSE_SHOTS;

type E2ECall = { type: string; payload: Record<string, unknown> };

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls.filter(
        (c) => c.type === t,
      ),
    type,
  );
}

async function expectNoSeriousViolations(page: Page, scope: string) {
  for (const theme of ['dark', 'light']) {
    await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
    const results = await new AxeBuilder({ page }).include(scope).withTags(WCAG_AA).analyze();
    const serious = results.violations
      .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
      .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
    expect(serious).toEqual([]);
  }
}

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
}

const monorepo: TauriMockOptions = {
  fixtures: { sparseCheckout: sparseMonorepo, sparseDirty: ['libs/core/lib.rs'] },
};

async function openPaths(page: Page, options: TauriMockOptions = monorepo) {
  await gotoProjects(page, options);
  await openMainRepo(page);
  await page.getByRole('tab', { name: /Salud/ }).click();
  await expect(page.locator('.sparse-card')).toBeVisible();
}

test.describe('F-40 E2E · Rutas del worktree', () => {
  test('muestra el modo, las rutas y el modo en la barra de estado', async ({ page }) => {
    await page.setViewportSize({ width: 1400, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openPaths(page);
    const card = page.getByRole('region', { name: 'Rutas del worktree' });
    await expect(card.locator('.sparse-mode')).toContainText('Parcial + sparse');
    await expect(card.locator('.sparse-mode code')).toHaveText('blob:none');
    await expect(card.locator('.sparse-path code')).toHaveText(['apps/web', 'libs']);
    await expect(card.locator('.sparse-folder.absent')).toHaveText(['docs']);
    await expect(page.locator('.statusbar .statusbar-sparse')).toHaveText('Parcial + sparse');
    await card.scrollIntoViewIfNeeded();
    await shot(page, 'rutas-worktree-oscuro');
  });

  test('añade una ruta sin wizard', async ({ page }) => {
    await openPaths(page);
    const card = page.locator('.sparse-card');
    await card.getByLabel('Carpetas a añadir').fill('docs/');
    await card.getByRole('button', { name: 'Añadir' }).click();
    await expect(card.locator('.sparse-path code')).toHaveText(['apps/web', 'docs', 'libs']);
    expect((await calls(page, 'vc.sparse.add'))[0].payload).toMatchObject({ paths: ['docs'] });
    await expect(card.locator('.sparse-folder.absent')).toHaveCount(0);
  });

  test('quitar una ruta con cambios muestra la vista previa y exige confirmación', async ({ page }) => {
    await page.setViewportSize({ width: 1400, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openPaths(page);
    await page.getByRole('button', { name: 'Quitar libs' }).click();
    const dialog = page.getByRole('dialog', { name: /Quitar «libs»/ });
    await expect(dialog.locator('.sparse-chip.disappear')).toHaveText(['libs']);
    await expect(dialog.locator('.sparse-risk')).toContainText('libs/core/lib.rs');
    await expect(dialog.locator('.cmd-preview')).toContainText(
      'git sparse-checkout set --cone -- apps/web',
    );
    const apply = dialog.getByRole('button', { name: 'Quitar', exact: true });
    await expect(apply).toBeDisabled();
    await shot(page, 'rutas-worktree-quitar-oscuro');
    await expectNoSeriousViolations(page, '[role="dialog"]');
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await shot(page, 'rutas-worktree-quitar-claro');
    await dialog.getByLabel(/Entiendo que git dejará/).check();
    await apply.click();
    await expect(dialog).toBeHidden();
    expect((await calls(page, 'vc.sparse.set'))[0].payload).toMatchObject({
      paths: ['apps/web'],
      confirmed: true,
    });
    await expect(page.locator('.sparse-path code')).toHaveText(['apps/web']);
  });

  test('desactivar y volver a activar con wizard', async ({ page }) => {
    await openPaths(page, { fixtures: { sparseCheckout: sparseMonorepo } });
    const card = page.locator('.sparse-card');
    await card.getByRole('button', { name: 'Desactivar sparse checkout' }).click();
    let dialog = page.getByRole('dialog', { name: 'Desactivar sparse checkout' });
    await expect(dialog.locator('.sparse-chip.appear')).toHaveText(['docs']);
    await expect(dialog.locator('.cmd-preview')).toContainText('git sparse-checkout disable');
    await dialog.getByRole('button', { name: 'Desactivar sparse checkout' }).click();
    await expect(dialog).toBeHidden();
    await expect(card.locator('.sparse-mode')).toContainText('Parcial');
    await expect(page.locator('.statusbar .statusbar-sparse')).toHaveText('Parcial');

    await card.getByRole('button', { name: 'Activar sparse checkout' }).click();
    dialog = page.getByRole('dialog', { name: 'Activar sparse checkout' });
    await expect(dialog.locator('.sparse-chip.disappear')).toHaveText(['apps', 'docs', 'libs']);
    await dialog.getByRole('button', { name: 'Activar sparse checkout' }).click();
    await expect(dialog).toBeHidden();
    await expect(card.locator('.sparse-path.empty')).toHaveText('Solo los archivos de la raíz');
  });

  test('la tarjeta no tiene violaciones WCAG 2.1 AA serias en ningún tema', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openPaths(page);
    await expectNoSeriousViolations(page, '.sparse-card');
    await expectNoSeriousViolations(page, '.statusbar');
    await page.locator('.sparse-card').scrollIntoViewIfNeeded();
    await shot(page, 'rutas-worktree-claro');
  });
});

test.describe('F-40.1 E2E · Clonado parcial y sparse', () => {
  test('elige filtro y carpetas, lo resume y lo envía', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await installTauriMock(page);
    await page.goto('/');
    await expect(page.locator('.home')).toBeVisible();
    await page.locator('.dash-new').click();
    await page.getByRole('menuitem', { name: 'Clonar' }).click();
    const dialog = page.getByRole('dialog', { name: 'Clonar un repositorio' });
    await dialog.getByRole('radio', { name: /URL manual/ }).click();
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await dialog.getByLabel('URL del repositorio').fill('https://github.com/ana/mono.git');
    await expect(dialog.getByText('URL válida')).toBeVisible();
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await dialog.getByRole('button', { name: 'Elegir…' }).click();

    await dialog.locator('details > summary').click();
    await dialog.getByRole('radio', { name: /blob:none/ }).check();
    await dialog.getByLabel('Sparse checkout: solo algunas carpetas').check();
    await dialog.getByLabel('Carpetas', { exact: true }).fill('apps/web\nlibs/');
    const summary = dialog.locator('.clone-mode-summary');
    await expect(summary).toContainText('Sin contenidos (--filter=blob:none)');
    await expect(summary).toContainText('apps/web, libs');
    await expect(dialog.locator('.cmd-preview')).toContainText('--filter=blob:none --sparse');
    await expect(dialog.locator('.cmd-preview')).toContainText(
      'git sparse-checkout set --cone -- apps/web libs',
    );
    await expectNoSeriousViolations(page, '[role="dialog"]');
    await dialog.getByRole('button', { name: 'Clonar', exact: true }).click();
    await expect
      .poll(async () => (await calls(page, 'workspace.clone')).length)
      .toBeGreaterThan(0);
    expect((await calls(page, 'workspace.clone'))[0].payload).toMatchObject({
      filter: 'blob-none',
      sparse: ['apps/web', 'libs'],
    });
  });
});
