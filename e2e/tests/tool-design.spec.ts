import { expect, test } from '@playwright/test';
import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { historyRows } from '../helpers/fixtures';

test('Rediseño · selección de commits, notas y comparación', async ({ page }) => {
  await gotoProjects(page);
  await openMainRepo(page);
  await openRepoTab(page, 'Comparar');
  await expect(page.locator('.compare-base select')).toBeVisible();
  await openRepoTab(page, 'Notas');
  await page.locator('.notes-new').click();
  await expect(page.locator('.commit-choice').first()).toBeVisible();
  await openRepoTab(page, 'Revisión');
  await page.locator('.commit-choice').first().click();
  await expect(page.locator('.review-target')).toContainText(historyRows[0].shortHash);
  await expect(page.locator('.review-file-row')).toHaveCount(3);
  for (const box of await page.locator('.review-check input').all()) await box.check();
  await page.locator('.review-back').click();
  await page.locator('.review-completed').click();
  await expect(page.locator('.commit-choice').first()).toContainText(historyRows[0].shortHash);
});

test('Rediseño · cristal y efectos persisten', async ({ page }) => {
  await gotoProjects(page);
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await page.getByRole('switch', { name: 'Modo cristal' }).click();
  await page.getByRole('button', { name: 'Píxel' }).click();
  await page.getByRole('button', { name: 'Alta', exact: true }).click();
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-glass', 'true');
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await expect(page.getByRole('button', { name: 'Píxel' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('button', { name: 'Alta', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});

test('Rediseño · un solo desplazamiento para los árboles de cambios', async ({ page }) => {
  await gotoProjects(page);
  await openMainRepo(page);
  await page.setViewportSize({ width: 1024, height: 640 });
  await page.locator('.wip-row').first().click();
  const panel = page.locator('.wip-panel');
  await expect(panel.locator('.wip-files .file-tree').first()).toHaveCSS('max-height', 'none');
  await expect(panel.locator('.commit-card-submit')).toBeInViewport();
  await expect.poll(() => panel.evaluate(el => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(1);
  await page.locator('.graph-row').first().click();
  await expect(page.locator('.detail .commit-files-section .file-tree')).toHaveCSS('max-height', 'none');
});
