import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

/**
 * F-02.3 (#428): el resumen de cambios del commit en el panel derecho se ve como el de
 * GitHub: cifras en verde/rojo y negrita, y barra decorativa de 5 cuadros.
 */
async function openCommitDetail(page: Page): Promise<void> {
  await openMainRepo(page);
  const graph = page.locator('.graph-scroll');
  await graph.focus();
  await graph.press('ArrowDown');
  await expect(page.locator('aside.detail .commit-files-summary')).toBeVisible();
}

test.describe('F-02.3 · resumen de cambios del commit (#428)', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
  });

  test('+3296 −361 en verde/rojo negrita con 4 cuadros verdes y 1 gris', async ({ page }) => {
    await gotoProjects(page);
    await openCommitDetail(page);

    const summary = page.locator('aside.detail .commit-files-summary');
    const added = summary.locator('.commit-stat-added');
    const removed = summary.locator('.commit-stat-removed');
    await expect(added).toHaveText('+3296');
    await expect(removed).toHaveText('−361');
    await expect(added).toHaveCSS('font-weight', '700');
    await expect(added).toHaveCSS('color', 'rgb(63, 185, 80)');
    await expect(removed).toHaveCSS('font-weight', '700');
    await expect(removed).toHaveCSS('color', 'rgb(247, 118, 142)');
    await expect(summary).toContainText('2 archivos');

    const bar = summary.locator('.commit-change-bar');
    await expect(bar).toHaveAttribute('aria-hidden', 'true');
    await expect(bar.locator('.change-cell')).toHaveCount(5);
    await expect(bar.locator('.change-cell-added')).toHaveCount(4);
    await expect(bar.locator('.change-cell-removed')).toHaveCount(0);
    await expect(bar.locator('.change-cell-neutral')).toHaveCount(1);
  });

  test('commit pequeño +2 −1 muestra 2 verdes, 1 rojo y 2 grises', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        commitFiles: [
          { path: 'src/main.rs', status: 'M', additions: 2, deletions: 1 },
        ],
      },
    });
    await openCommitDetail(page);

    const summary = page.locator('aside.detail .commit-files-summary');
    await expect(summary.locator('.commit-stat-added')).toHaveText('+2');
    await expect(summary.locator('.commit-stat-removed')).toHaveText('−1');
    await expect(summary).toContainText('1 archivo');
    const bar = summary.locator('.commit-change-bar');
    await expect(bar.locator('.change-cell-added')).toHaveCount(2);
    await expect(bar.locator('.change-cell-removed')).toHaveCount(1);
    await expect(bar.locator('.change-cell-neutral')).toHaveCount(2);
  });

  test('commit sin líneas cambiadas muestra 5 cuadros grises', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        commitFiles: [
          { path: 'docs/old.md', status: 'R', additions: 0, deletions: 0 },
          { path: 'assets/logo.png', status: 'M', additions: 0, deletions: 0 },
        ],
      },
    });
    await openCommitDetail(page);

    const summary = page.locator('aside.detail .commit-files-summary');
    await expect(summary.locator('.commit-stat-added')).toHaveText('+0');
    await expect(summary.locator('.commit-stat-removed')).toHaveText('−0');
    const bar = summary.locator('.commit-change-bar');
    await expect(bar.locator('.change-cell-added')).toHaveCount(0);
    await expect(bar.locator('.change-cell-removed')).toHaveCount(0);
    await expect(bar.locator('.change-cell-neutral')).toHaveCount(5);
  });
});
