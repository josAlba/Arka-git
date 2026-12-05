import { expect, test } from '@playwright/test';

import { gotoProjects, projectCard } from '../helpers/app';

test.describe('F-54 E2E · Proyectos', () => {
  test('carga las tarjetas con estado, grupo y favorito', async ({ page }) => {
    await gotoProjects(page);

    await expect(page.locator('h1')).toHaveText('Proyectos');
    await expect(page.locator('.result-count')).toContainText('4 proyectos');

    const arka = projectCard(page, 'arka-git');
    await expect(arka).toBeVisible();
    await expect(arka).toContainText('develop');
    await expect(arka).toContainText('2 cambios');
    await expect(arka).toContainText('Trabajo');
    await expect(arka).toContainText('feat(e2e): arnés de accesibilidad y Playwright');

    const panaderia = projectCard(page, 'panaderia');
    await expect(panaderia).toContainText('↓');
    await expect(panaderia).toContainText('3');

    // Las tarjetas se ordenan con las favoritas primero.
    const names = await page.locator('.project-card h3').allTextContents();
    expect(names[0]).toBe('arka-git');
  });

  test('la búsqueda filtra por nombre o ruta y se puede limpiar', async ({ page }) => {
    await gotoProjects(page);

    const search = page.getByLabel('Buscar proyecto por nombre o ruta');
    await search.fill('panaderia');

    await expect(page.locator('.project-card')).toHaveCount(1);
    await expect(projectCard(page, 'panaderia')).toBeVisible();
    await expect(page.locator('.result-count')).toContainText('1 proyecto');

    await page.getByRole('button', { name: 'Limpiar filtros' }).click();
    await expect(page.locator('.project-card')).toHaveCount(4);
  });

  test('el filtro «Con cambios» usa el snapshot de cada tarjeta', async ({ page }) => {
    await gotoProjects(page);

    await page.getByRole('button', { name: 'Con cambios' }).click();
    await expect(page.locator('.project-card')).toHaveCount(2);
    await expect(projectCard(page, 'documentacion')).toHaveCount(0);

    await page.getByRole('button', { name: 'Todos', exact: true }).click();
    await expect(page.locator('.project-card')).toHaveCount(4);
  });
});
