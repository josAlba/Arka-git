import { expect, test, type Page } from '@playwright/test';

import { projectCard, showRepositories } from '../helpers/app';
import { fixtures } from '../helpers/fixtures';
import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

async function openMainRepo(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await showRepositories(page);
  await expect(page.locator('.project-card')).toHaveCount(fixtures.recents.length);
  await projectCard(page, 'arka-git')
    .getByRole('button', { name: 'Abrir repositorio' })
    .click();
  await expect(page.locator('.graph-row')).not.toHaveCount(0);
}

async function openAddRemote(page: Page) {
  await page.getByRole('button', { name: 'Añadir remoto' }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Añadir remoto' });
  await expect(dialog).toBeVisible();
  return dialog;
}

test.describe('F-08 / #159 E2E · Añadir remoto desde GitHub', () => {
  test('gh listo: el picker autocompleta nombre y URLs', async ({ page }) => {
    const branches = { ...fixtures.branches, remotes: [] };
    await openMainRepo(page, { fixtures: { branches } });
    const dialog = await openAddRemote(page);

    await expect(dialog.getByRole('button', { name: 'Manual' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    await dialog.getByRole('button', { name: 'Elegir de GitHub' }).click();

    const picker = dialog.locator('.remote-picker');
    await expect(picker).toBeVisible();
    const search = picker.getByRole('textbox', {
      name: 'Buscar repositorio para el remoto',
    });
    await expect(search).toBeFocused();
    await expect(picker.locator('.remote-repo')).toHaveCount(2);

    // El selector de propietario trae las organizaciones de gh.
    await picker.getByLabel('Propietario de los repositorios').selectOption('acme');
    await expect(picker.locator('.remote-repo')).toHaveCount(1);
    await expect(picker.locator('.remote-repo')).toContainText('acme/tools');
    await picker.getByLabel('Propietario de los repositorios').selectOption('');

    await picker
      .locator('.remote-repo', { hasText: 'ana-e2e/api' })
      .getByRole('button', { name: 'Elegir ana-e2e/api' })
      .click();

    await expect(dialog.locator('input[aria-label="Nombre del remoto"]')).toHaveValue(
      'origin',
    );
    await expect(dialog.locator('input[aria-label="URL para traer"]')).toHaveValue(
      'https://github.com/ana-e2e/api.git',
    );
    await expect(
      dialog.locator('input[aria-label="URL para publicar (opcional)"]'),
    ).toHaveValue('https://github.com/ana-e2e/api.git');
    await expect(dialog.locator('.remote-picked')).toContainText('ana-e2e/api');

    await dialog.getByRole('button', { name: 'Revisar' }).click();
    await expect(dialog.locator('.summary-list')).toContainText('Desde GitHub:');
    await expect(dialog.locator('.summary-list')).toContainText('ana-e2e/api');
  });

  test('sin sesión de gh: aviso compacto y modo manual disponible', async ({
    page,
  }) => {
    await openMainRepo(page, {
      fixtures: {
        ghStatus: {
          ...fixtures.ghStatus,
          authenticated: false,
          user: null,
          detail: 'Ejecuta gh auth login',
        },
      },
    });
    const dialog = await openAddRemote(page);

    await expect(
      dialog.getByRole('button', { name: 'Elegir de GitHub' }),
    ).toHaveCount(0);
    await expect(dialog.locator('.remote-gh-notice')).toContainText(
      'Conecta tu cuenta de GitHub para elegir el repo.',
    );
    await expect(dialog.locator('input[aria-label="Nombre del remoto"]')).toBeVisible();
  });

  test('gh no instalado: aviso con instalación y modo manual', async ({ page }) => {
    await openMainRepo(page, {
      fixtures: {
        ghStatus: {
          ...fixtures.ghStatus,
          installed: false,
          authenticated: false,
          user: null,
          detail: null,
        },
      },
    });
    const dialog = await openAddRemote(page);

    await expect(dialog.locator('.remote-gh-notice')).toContainText(
      'Instala `gh` para elegir el repositorio sin pegar la URL.',
    );
    await expect(dialog.locator('input[aria-label="URL para traer"]')).toBeVisible();
  });

  test('URL duplicada: avisa, bloquea el alta y ofrece editar el remoto', async ({
    page,
  }) => {
    const duplicate = {
      name: 'origin',
      fetchUrl: 'https://github.com/ana-e2e/api.git',
      pushUrl: 'https://github.com/ana-e2e/api.git',
    };
    await openMainRepo(page, {
      fixtures: { branches: { ...fixtures.branches, remotes: [duplicate] } },
    });
    const dialog = await openAddRemote(page);

    await dialog.getByRole('button', { name: 'Elegir de GitHub' }).click();
    await dialog
      .locator('.remote-picker .remote-repo', { hasText: 'ana-e2e/api' })
      .getByRole('button', { name: 'Elegir ana-e2e/api' })
      .click();

    await expect(dialog.locator('.callout-danger, .callout.danger')).toContainText(
      'Ya existe el remoto «origin» apuntando a este repositorio.',
    );
    await expect(
      dialog.getByRole('button', { name: 'Editar remoto existente' }),
    ).toBeVisible();
    await expect(dialog.getByRole('button', { name: 'Revisar' })).toBeDisabled();

    await dialog.locator('input[aria-label="Nombre del remoto"]').fill('origin');
    await expect(dialog.getByRole('alert')).toContainText(
      'Ya existe un remoto llamado «origin».',
    );
  });
});
