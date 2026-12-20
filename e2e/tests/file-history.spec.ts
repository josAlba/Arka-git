import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { REPO, fileHistory } from '../helpers/fixtures';
import type { TauriMockOptions } from '../helpers/tauri-mock';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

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

async function expectNoSeriousViolations(page: Page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_AA).include('.file-history-view').analyze();
  const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
  expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
}

async function openHistoryFromFileStage(page: Page) {
  await gotoProjects(page);
  await openMainRepo(page);
  const graph = page.locator('.graph-scroll');
  await graph.focus();
  await graph.press('ArrowDown');
  await page.locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' }).first().click();
  await expect(page.locator('.file-stage')).toBeVisible();
  await page.locator('.file-stage-head').getByRole('button', { name: 'Historial del archivo' }).click();
  await expect(page.locator('.file-history-view')).toBeVisible();
}

test.describe('F-11 (#372) E2E · Historial del archivo', () => {
  test('recorre cada commit del grupo con los controles de la línea temporal', async ({ page }) => {
    await openHistoryFromFileStage(page);
    const prev = page.getByRole('button', { name: 'Commit anterior', exact: true });
    const next = page.getByRole('button', { name: 'Commit siguiente', exact: true });
    await expect(next).toBeDisabled();
    await prev.click();
    await expect(page.locator('#fh-row-1')).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.fh-point.selected .fh-point-count')).toHaveText('2');
    await prev.click();
    await expect(page.locator('#fh-point-2')).toHaveAttribute('aria-selected', 'true');
    await next.click();
    await expect(page.locator('.fh-index')).toHaveText('3 / 4');
  });

  test('el separador ajusta la lista sin cambiar de commit y recuerda el ancho', async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 640 });
    await openHistoryFromFileStage(page);
    const handle = page.locator('.fh-splitter');
    await handle.press('ArrowRight');
    await expect(handle).toHaveAttribute('aria-valuenow', '300');
    await expect(page.locator('#fh-row-0')).toHaveClass(/selected/);
    await expect(page.locator('.fh-list-pane')).toHaveCSS('width', '300px');
    await handle.press('Escape');
    await page.locator('.file-stage-head').getByRole('button', { name: 'Historial del archivo' }).click();
    await expect(handle).toHaveAttribute('aria-valuenow', '300');
  });

  test('se abre desde el visor: línea de vida, lista con renombrado y diff a la derecha', async ({
    page,
  }) => {
    await openHistoryFromFileStage(page);
    await expect(page.locator('.file-history-title')).toHaveText('Historial');
    await expect(page.locator('.file-history-path')).toHaveText('crates/arka-ui/src/a11y.rs');
    await expect(page.locator('.file-history-ref')).toContainText('develop');

    // 4 commits: los dos de 2023 se agrupan en un punto con contador.
    await expect(page.locator('.fh-point')).toHaveCount(3);
    await expect(page.locator('.fh-point-count')).toHaveText('2');
    await expect(page.locator('.fh-row')).toHaveCount(4);

    const first = page.locator('.fh-row').first();
    await expect(first).toHaveAttribute('aria-selected', 'true');
    await expect(first).toContainText('refactor: renombra Evaluator');
    await expect(first.locator('.fh-row-rename')).toContainText(
      'Renombrado desde include/swift/AST/OldEvaluator.h',
    );
    await expect(page.locator('.fh-row-path')).toHaveCount(3);
    await expect(page.locator('.fh-row-path').first()).toHaveText(
      'include/swift/AST/OldEvaluator.h',
    );
    await expect(page.locator('.fh-diff-body .diff')).toContainText('Nueva línea E2E');

    const historyCalls = await calls(page, 'vc.fileHistory');
    expect(historyCalls[0].payload).toMatchObject({
      repo: REPO,
      path: 'crates/arka-ui/src/a11y.rs',
      skip: 0,
      limit: 30,
    });
    await expect
      .poll(async () => (await calls(page, 'vc.commitFileDiff')).at(-1)?.payload)
      .toMatchObject({
        repo: REPO,
        hash: fileHistory[0].hash,
        path: 'crates/arka-ui/src/a11y.rs',
      });
  });

  test('la línea de vida selecciona el commit, sincroniza lista y diff y responde al teclado', async ({
    page,
  }) => {
    await openHistoryFromFileStage(page);
    const target = fileHistory[2];
    await page.locator(`.fh-point[data-hash="${target.hash}"]`).click();
    await expect(page.locator('.fh-row').nth(2)).toHaveAttribute('aria-selected', 'true');
    await expect
      .poll(async () => (await calls(page, 'vc.commitFileDiff')).at(-1)?.payload.hash)
      .toBe(target.hash);
    await expect
      .poll(async () => (await calls(page, 'vc.commitFileDiff')).at(-1)?.payload.path)
      .toBe(target.path);

    const track = page.getByRole('listbox', { name: 'Línea de vida de los commits' });
    await track.focus();
    await track.press('ArrowLeft');
    await expect(page.locator('.fh-row').nth(3)).toHaveAttribute('aria-selected', 'true');
    await expect
      .poll(async () => (await calls(page, 'vc.commitFileDiff')).at(-1)?.payload.hash)
      .toBe(fileHistory[3].hash);
    await expect(track).toHaveAttribute('aria-activedescendant', 'fh-point-3');

    await track.press('ArrowRight');
    await expect(page.locator('.fh-row').nth(2)).toHaveAttribute('aria-selected', 'true');
    await track.press('Home');
    await expect(page.locator('.fh-row').first()).toHaveAttribute('aria-selected', 'true');
    await track.press('End');
    await expect(page.locator('.fh-row').nth(3)).toHaveAttribute('aria-selected', 'true');
    await track.press('[');
    await expect(page.locator('.fh-row').nth(3)).toHaveAttribute('aria-selected', 'true');
    await track.press('Home');
    await track.press('[');
    await expect(page.locator('.fh-row').nth(1)).toHaveAttribute('aria-selected', 'true');
  });

  test('accesos desde el menú contextual del árbol, la paleta y el diff de Cambios', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    // Menú contextual del árbol de archivos del commit.
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');
    const treeItem = page.locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' }).first();
    await expect(treeItem).toBeVisible();
    await treeItem.click({ button: 'right' });
    const menu = page.getByRole('menu');
    await menu.getByRole('menuitem', { name: 'Historial del archivo' }).click();
    await expect(page.locator('.file-history-view')).toBeVisible();
    await expect(page.locator('.file-history-path')).toContainText('a11y.rs');
    await page.keyboard.press('Escape');
    await expect(page.locator('.file-history-view')).toHaveCount(0);

    // Paleta: «Historial de README.md».
    await page.keyboard.press('Control+K');
    const search = page.getByRole('combobox', { name: 'Buscar comandos' });
    await search.fill('historial de README.md');
    const option = page
      .getByRole('option')
      .filter({ hasText: 'Historial de README.md' })
      .first();
    await expect(option).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.locator('.file-history-view')).toBeVisible();
    await expect(page.locator('.file-history-path')).toHaveText('README.md');
    await page.keyboard.press('Escape');
    await expect(page.locator('.file-history-view')).toHaveCount(0);

    // Cabecera del diff de Cambios (panel F-11).
    await page.getByRole('tab', { name: /^Cambios/ }).click();
    await page.locator('.file-row', { hasText: 'README.md' }).click();
    await expect(page.locator('.changes-file-history')).toBeVisible();
    await page.locator('.changes-file-history').click();
    await expect(page.locator('.file-history-view')).toBeVisible();
    await expect(page.locator('.file-history-path')).toHaveText('README.md');
    await page.locator('.fh-close').click();
    await expect(page.locator('.file-history-view')).toHaveCount(0);
  });

  test('la lista pagina y carga más al llegar al final', async ({ page }) => {
    const many = Array.from({ length: 35 }, (_, i) => ({
      hash: `b${String(i).padStart(39, '0')}`,
      shortHash: `b${String(i).padStart(6, '0')}`,
      summary: `feat: cambio ${i}`,
      authorName: 'Ana Pruebas',
      authorEmail: 'ana.pruebas@e2e.test',
      date: new Date(Date.UTC(2020, 0, 1 + i * 10)).toISOString(),
      status: 'M',
      path: 'README.md',
    }));
    const options: TauriMockOptions = { fixtures: { fileHistory: many } };
    await gotoProjects(page, options);
    await openMainRepo(page);
    await page.getByRole('tab', { name: /^Cambios/ }).click();
    await page.locator('.file-row', { hasText: 'README.md' }).click();
    await page.locator('.changes-file-history').click();
    await expect(page.locator('.file-history-view')).toBeVisible();
    await expect(page.locator('.fh-row')).toHaveCount(30);
    await page.locator('.fh-row').nth(29).click();
    await expect(page.locator('.fh-row')).toHaveCount(35);
    await expect(page.locator('.fh-load-more')).toHaveCount(0);
    const historyCalls = await calls(page, 'vc.fileHistory');
    expect(historyCalls.map((c) => c.payload.skip)).toEqual([0, 30]);
  });

  test('sin infracciones graves de accesibilidad en tema oscuro y claro', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openHistoryFromFileStage(page);
    for (const theme of ['dark', 'light']) {
      await page.evaluate(
        (t) => document.documentElement.setAttribute('data-theme', t),
        theme,
      );
      await expectNoSeriousViolations(page);
    }
  });
});
