import { expect, type Page } from '@playwright/test';

import { REPO, fixtures } from './fixtures';
import { installTauriMock, type TauriMockOptions } from './tauri-mock';

export const CARD = '.project-card';

/** Abre la app con el bridge simulado y espera a que Proyectos esté estable. */
export async function gotoProjects(
  page: Page,
  options: TauriMockOptions = {},
): Promise<void> {
  await installTauriMock(page, options);
  await page.goto('/');
  await showRepositories(page);
  await expect(page.locator(CARD)).toHaveCount(fixtures.recents.length);
  // Los snapshots llegan de forma asíncrona: la tarjeta deja de mostrar el esqueleto.
  await expect(page.locator('.card-skeleton')).toHaveCount(0);
}

/** Inicio abre el dashboard; las tarjetas de Proyectos viven en «Repositorios». */
export async function showRepositories(page: Page): Promise<void> {
  await expect(page.locator('.home')).toBeVisible();
  await page.locator('.home-nav').getByRole('button', { name: /^Repositorios/ }).click();
  await expect(page.locator('.projects')).toBeVisible();
}

export function projectCard(page: Page, name: string) {
  return page.locator(CARD, { hasText: name });
}

/** Abre el repositorio principal con el botón accesible de la tarjeta. */
export async function openMainRepo(page: Page): Promise<void> {
  await projectCard(page, 'arka-git')
    .getByRole('button', { name: 'Abrir repositorio' })
    .click();
  await expect(
    page.locator('.titlebar-tabs .tab-main', { hasText: 'arka-git' }),
  ).toHaveAttribute('aria-current', 'page');
  await expect(page.locator('.graph-row')).not.toHaveCount(0);
}

export function repoPath(): string {
  return REPO;
}

/**
 * #256: activa una pestaña del repositorio. Si no cabe en la barra está en el menú «Herramientas» (#281);
 * al elegirla pasa a la barra y queda activa.
 */
export async function openRepoTab(page: Page, name: string | RegExp): Promise<void> {
  const tab = page.locator('.viewtabs').getByRole('tab', { name });
  if (await tab.isVisible()) {
    await tab.click();
  } else {
    await page.locator('.viewtabs-more-btn').click();
    await page.locator('.viewtabs-menu').getByRole('menuitemradio', { name }).click();
  }
  await expect(tab).toHaveAttribute('aria-selected', 'true');
}
