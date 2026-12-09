import { expect, test } from '@playwright/test';

import { gotoProjects, projectCard, showRepositories } from '../helpers/app';
import { installTauriMock } from '../helpers/tauri-mock';

test.describe('F-54 E2E · Repositorios', () => {
  test('carga las tarjetas con estado, grupo y favorito', async ({ page }) => {
    await gotoProjects(page);

    await expect(page.locator('h1')).toHaveText('Repositorios');
    await expect(page.locator('.result-count')).toContainText('4 repositorios');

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
    const names = await page.locator('.project-card h2').allTextContents();
    expect(names[0]).toBe('arka-git');
  });

  test('la búsqueda filtra por nombre o ruta y se puede limpiar', async ({ page }) => {
    await gotoProjects(page);

    const search = page.getByLabel('Buscar repositorio por nombre o ruta');
    await search.fill('panaderia');

    await expect(page.locator('.project-card')).toHaveCount(1);
    await expect(projectCard(page, 'panaderia')).toBeVisible();
    await expect(page.locator('.result-count')).toContainText('1 repositorio');

    await page.getByRole('button', { name: 'Limpiar filtros' }).click();
    await expect(page.locator('.project-card')).toHaveCount(4);
  });

  test('el filtro «Con cambios» usa el snapshot de cada tarjeta', async ({ page }) => {
    await gotoProjects(page);

    await page.getByRole('button', { name: 'Con cambios' }).click();
    await expect(page.locator('.project-card')).toHaveCount(2);
    await expect(projectCard(page, 'documentacion')).toHaveCount(0);

    await page.getByRole('button', { name: /^Todos \d+$/ }).click();
    await expect(page.locator('.project-card')).toHaveCount(4);
  });

  test('#282 la tarjeta enseña Abrir y Terminal y el resto va al menú «⋯»', async ({ page }) => {
    await gotoProjects(page);

    const arka = projectCard(page, 'arka-git');
    await expect(arka.getByRole('button', { name: 'Abrir repositorio' })).toBeVisible();
    await expect(arka.getByRole('button', { name: 'Abrir terminal en el repositorio' })).toBeVisible();
    await expect(arka.getByRole('button', { name: 'Fetch' })).toHaveCount(0);

    const more = arka.getByRole('button', { name: 'Más acciones' });
    await expect(more).toHaveAttribute('aria-haspopup', 'menu');
    await more.click();
    await expect(more).toHaveAttribute('aria-expanded', 'true');
    const menu = page.getByRole('menu', { name: 'Más acciones de arka-git' });
    await expect(menu.getByRole('menuitem')).toHaveCount(6);
    await expect(menu.getByRole('menuitem').first()).toBeFocused();

    await page.keyboard.press('ArrowUp');
    await expect(menu.getByRole('menuitem', { name: 'Quitar de la lista' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);
    await expect(more).toBeFocused();

    // Un clic fuera también lo cierra.
    await more.press('ArrowDown');
    await expect(menu).toBeVisible();
    await page.mouse.click(5, 5);
    await expect(menu).toHaveCount(0);
  });

  test('#282 sin repositorios el estado vacío ofrece abrir, clonar o escanear', async ({ page }) => {
    await installTauriMock(page, { fixtures: { recents: [] } });
    await page.goto('/');
    await showRepositories(page);

    const empty = page.locator('.projects .empty');
    await expect(empty).toContainText('Aún no hay repositorios');
    await expect(empty.getByRole('button', { name: 'Abrir' })).toHaveClass(/primary/);
    await expect(empty.getByRole('button', { name: 'Clonar' })).toBeVisible();
    await expect(empty.getByRole('button', { name: 'Escanear carpeta…' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Fetch de todos' })).toHaveCount(0);
  });
});
