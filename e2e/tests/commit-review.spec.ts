import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { status } from '../helpers/fixtures';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
const OPEN = 'Revisar a pantalla completa';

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

async function expectNoSeriousViolations(page: Page, scope = '.commit-review-modal') {
  const results = await new AxeBuilder({ page }).withTags(WCAG_AA).include(scope).analyze();
  const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
  expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
}

async function expectFullSize(page: Page) {
  // El modal llena la ventana: ningún antepasado recorta su `position: fixed`.
  const box = await page.locator('.commit-review-modal').boundingBox();
  const view = page.viewportSize()!;
  expect(box!.width).toBeGreaterThan(view.width * 0.95);
  expect(box!.height).toBeGreaterThan(view.height * 0.9);
}

const withStaged = {
  ...status,
  staged: [{ path: 'src/listo.rs', index: 'modified', worktree: 'unmodified' }],
};

async function openStage(page: Page) {
  await gotoProjects(page, { fixtures: { status: withStaged } });
  await openMainRepo(page);
  const graph = page.locator('.graph-scroll');
  await graph.focus();
  await graph.press('ArrowDown');
  await page.locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' }).first().click();
  await expect(page.locator('.file-stage')).toBeVisible();
}

test.describe('F-03/F-04 E2E · Revisión a pantalla completa', () => {
  test('el botón está justo a la izquierda de la herramienta externa', async ({ page }) => {
    await openStage(page);
    const next = page.locator('.file-stage .commit-review-open + .external-tool-open');
    await expect(next).toBeVisible();
    // La ruta del archivo no se queda sin sitio por los botones.
    const name = page.locator('.file-stage .file-stage-path');
    expect((await name.boundingBox())!.width).toBeGreaterThan(120);
  });

  test('muestra el diff y todos los archivos, y marca vistos con V', async ({ page }) => {
    await openStage(page);
    await page.locator('.file-stage').getByRole('button', { name: OPEN }).click();
    const modal = page.getByRole('dialog', { name: 'Revisar commit' });
    await expect(modal).toBeVisible();
    await expectFullSize(page);
    await expect(modal.locator('.commit-review-diff .diff')).toContainText('Nueva línea E2E');
    const files = modal.locator('[role="treeitem"][aria-selected]');
    await expect(files).toHaveCount(2);
    await expect(modal.locator('.commit-review-progress')).toHaveText('0 / 2 vistos');
    await expectNoSeriousViolations(page);

    await page.keyboard.press('v');
    await expect(modal.locator('.commit-review-progress')).toHaveText('1 / 2 vistos');
    await expect(files.filter({ hasText: 'a11y.spec.ts' })).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('[');
    await expect(files.filter({ hasText: 'a11y.rs' })).toHaveAttribute('aria-selected', 'true');
    await expect(modal.locator('.commit-review-viewed')).toHaveAttribute('aria-pressed', 'true');

    // Esc cierra solo el modal: el visor sigue abierto y recupera el teclado.
    await page.keyboard.press('Escape');
    await expect(modal).toHaveCount(0);
    await expect(page.locator('.file-stage')).toBeFocused();
    await page.locator('.file-stage').getByRole('button', { name: OPEN }).click();
    await expect(modal.locator('.commit-review-progress')).toHaveText('1 / 2 vistos');
  });

  test('en «Cambios pendientes» se hace commit sin salir del modal', async ({ page }) => {
    await openStage(page);
    await page.locator('.file-stage').getByRole('button', { name: OPEN }).click();
    const modal = page.getByRole('dialog', { name: 'Revisar commit' });
    await modal.getByRole('radio', { name: /Cambios pendientes/ }).click();
    // Se abre solo el primer archivo pendiente.
    await expect(modal.locator('.file-row.selected')).toContainText('README.md');
    const list = await modal.locator('.changes .lists').boundingBox();
    const diff = await modal.locator('.changes .diff-pane').boundingBox();
    expect(list!.x).toBeGreaterThanOrEqual(diff!.x + diff!.width - 1);
    // El contenido es la vista Cambios; aquí se audita lo que añade el modal.
    await expectNoSeriousViolations(page, '.commit-review-head');

    const summary = modal.locator('.commit-card-summary');
    await summary.fill('feat: revisión');
    // Esc en el campo no cierra ni borra el mensaje.
    await summary.press('Escape');
    await expect(summary).toHaveValue('feat: revisión');

    // Con una confirmación encima, Esc cierra solo la confirmación.
    await modal.locator('.file-row', { hasText: 'README.md' }).getByRole('button', { name: 'Descartar' }).click();
    await expect(page.locator('.overlay .dialog')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('.overlay .dialog')).toHaveCount(0);
    await expect(modal).toBeVisible();

    await modal.locator('.commit-form-submit').click();
    await expect.poll(async () => (await calls(page, 'vc.commit.create')).length).toBe(1);
    expect((await calls(page, 'vc.commit.create'))[0].payload).toMatchObject({ summary: 'feat: revisión' });
    await expect(summary).toHaveValue('');
    await expect(modal).toBeVisible();
  });

  test('Cambios se amplía sin perder el mensaje a medio escribir', async ({ page }) => {
    await gotoProjects(page, { fixtures: { status: withStaged } });
    await openMainRepo(page);
    await page.getByRole('tab', { name: /^Cambios/ }).click();
    await page.locator('.commit-card-summary').fill('fix: a medias');
    await page.locator('.file-row', { hasText: 'README.md' }).click();
    await page.locator('.diff-pane').getByRole('button', { name: OPEN }).click();
    const modal = page.getByRole('dialog', { name: 'Revisar cambios' });
    await expect(modal).toBeVisible();
    await expectFullSize(page);
    await expect(modal.locator('.commit-card-summary')).toHaveValue('fix: a medias');
    await expect(modal.getByRole('button', { name: OPEN })).toHaveCount(0);
    await modal.getByRole('button', { name: 'Cerrar', exact: true }).click();
    await expect(modal).toHaveCount(0);
    await expect(page.locator('.commit-card-summary')).toHaveValue('fix: a medias');
  });
});
