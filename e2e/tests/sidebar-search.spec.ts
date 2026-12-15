import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

/**
 * #384: el buscador de la barra lateral filtra ramas locales y remotas, tags, stashes y
 * worktrees mientras se escribe, resalta la coincidencia y oculta las secciones vacías.
 */
test.describe('#384 buscador de la barra lateral', () => {
  test.beforeEach(async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page);
    await openMainRepo(page);
  });

  test('filtra, resalta y restaura al limpiar', async ({ page }) => {
    const search = page.getByRole('searchbox', { name: 'Buscar en la barra lateral' });
    await expect(search).toBeVisible();
    const branch = (name: string) => page.locator('.sidebar .side-item.branch[data-branch], .sidebar .branch-row', { hasText: name });

    await search.fill('MAIN');
    await expect(page.locator('.sidebar .branch-row[data-branch="main"]')).toBeVisible();
    await expect(page.locator('.sidebar .branch-row[data-branch="develop"]')).toHaveCount(0);
    await expect(page.locator('.sidebar .branch-row[data-branch="origin/main"]')).toBeVisible();
    await expect(page.locator('.sidebar .branch-row[data-branch="origin/develop"]')).toHaveCount(0);
    await expect(page.locator('.sidebar mark.search-hit').first()).toHaveText(/main/i);
    await expect(page.locator('#sidebar-search-status')).toContainText('resultado');

    await search.fill('zzz-no-existe');
    await expect(page.getByText('Ningún resultado para «zzz-no-existe»')).toBeVisible();

    // Esc limpia y deja el foco en el buscador; vuelve todo.
    await search.press('Escape');
    await expect(search).toHaveValue('');
    await expect(search).toBeFocused();
    await expect(branch('develop').first()).toBeVisible();
  });

  test('↓ recorre los resultados desde el buscador', async ({ page }) => {
    const search = page.getByRole('searchbox', { name: 'Buscar en la barra lateral' });
    await search.fill('develop');
    await search.press('ArrowDown');
    await expect(page.locator('.sidebar [data-search-result]').first()).toBeFocused();
  });
});

test('Remoto y Tags se pliegan al inicio y se restauran tras buscar', async ({ page }) => {
  await gotoProjects(page);
  await openMainRepo(page);
  const search = page.getByRole('searchbox', { name: 'Buscar en la barra lateral' });
  for (const [section, text] of [['Remoto', 'main'], ['Tags', 'v0.5.0']]) {
    const toggle = page.locator('.sidebar .side-section-toggle').filter({ hasText: section });
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await search.fill(text);
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await search.clear();
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  }
});

test('Git ausente produce un único aviso con acceso a Ajustes', async ({ page }) => {
  const error = { code: 'git.not-installed', message: 'No se encuentra git.' };
  await gotoProjects(page, { reject: { 'vc.stashes': error, 'vc.tags': error, 'vc.remotes': error } });
  await openMainRepo(page);
  const sidebar = page.locator('.repo .sidebar');
  for (const section of ['Remoto', 'Tags']) {
    await sidebar.locator('.side-section-toggle').filter({ hasText: section }).click();
  }
  await expect(sidebar.getByRole('alert')).toHaveCount(1);
  await expect(sidebar.getByText(/No hay remotos configurados/)).toHaveCount(0);
  await sidebar.getByRole('button', { name: 'Ajustes' }).click();
  await expect(page.locator('.topbar-actions .tab.active')).toBeVisible();
});
