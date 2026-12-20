import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

/** Con `scope`, solo se analiza ese selector (p. ej. el wizard, sin el dashboard animado detrás). */
async function expectNoSeriousViolations(page: Page, scope?: string) {
  const builder = new AxeBuilder({ page }).withTags(WCAG_AA);
  if (scope) builder.include(scope);
  const results = await builder.analyze();
  const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
  expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
}

async function gotoIntegrations(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await page.getByRole('button', { name: 'Integraciones' }).click();
  await expect(page.locator('.integrations')).toBeVisible();
}

async function openCloneWizard(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.locator('.dash-new').click();
  await page.getByRole('menuitem', { name: 'Clonar' }).click();
  await expect(page.getByRole('dialog', { name: 'Clonar un repositorio' })).toBeVisible();
}

async function calls(page: Page, type: string) {
  return page.evaluate(
    (t) =>
      (window as unknown as { __ARKA_E2E__: { calls: Array<{ type: string; payload: unknown }> } }).__ARKA_E2E__.calls.filter(
        (c) => c.type === t,
      ),
    type,
  );
}

test.describe('F-23.1 E2E · Ajustes → Integraciones', () => {
  test('muestra gh, las forjas y las cuentas conectadas', async ({ page }) => {
    await gotoIntegrations(page);
    await expect(page.locator('.integration-gh')).toContainText('Sesión iniciada como ana-e2e');
    await expect(page.locator('.forge-card')).toHaveCount(3);
    await expect(page.locator('.forge-account')).toHaveCount(1);
    await expect(page.locator('.forge-account')).toContainText('Ana E2E');
    await expectNoSeriousViolations(page);
  });

  test('conecta GitHub con un token que nunca se muestra', async ({ page }) => {
    await gotoIntegrations(page);
    await page.getByRole('button', { name: 'Conectar cuenta de GitHub' }).click();
    const dialog = page.getByRole('dialog', { name: 'Conectar GitHub' });
    await expect(dialog).toBeVisible();
    const submit = dialog.locator('.forge-connect-submit');
    await expect(submit).toBeDisabled();
    await dialog.locator('.forge-token').fill('ghp_secreto123');
    await expect(dialog.locator('.forge-token')).toHaveAttribute('type', 'password');
    await expectNoSeriousViolations(page);
    await submit.click();
    await expect(dialog).toHaveCount(0);
    await expect(page.locator('.forge-account')).toHaveCount(2);
    await expect(page.locator('body')).not.toContainText('ghp_secreto123');
    const sent = await calls(page, 'forge.connect');
    expect(sent[0].payload).toMatchObject({ kind: 'github', token: 'ghp_secreto123' });
  });

  test('Bitbucket pide el email de Atlassian y no admite servidor propio', async ({ page }) => {
    await gotoIntegrations(page);
    await page.getByRole('button', { name: 'Conectar cuenta de Bitbucket' }).click();
    const dialog = page.getByRole('dialog', { name: 'Conectar Bitbucket' });
    await expect(dialog.getByLabel('Servidor')).toHaveCount(0);
    await dialog.locator('.forge-token').fill('ATATT-token');
    await expect(dialog.locator('.forge-connect-submit')).toBeDisabled();
    await dialog.getByLabel('Email de Atlassian').fill('ana@empresa.com');
    await expect(dialog.locator('.forge-connect-submit')).toBeEnabled();
  });

  test('muestra el error de verificación sin cerrar el diálogo', async ({ page }) => {
    await gotoIntegrations(page, {
      reject: { 'forge.connect': { code: 'forge.unauthorized', message: 'Token rechazado por gitlab.com' } },
    });
    await page.getByRole('button', { name: 'Conectar cuenta de GitLab' }).click();
    const dialog = page.getByRole('dialog', { name: 'Conectar GitLab' });
    await dialog.locator('.forge-token').fill('glpat-malo');
    await dialog.locator('.forge-connect-submit').click();
    await expect(dialog.locator('.callout.danger')).toContainText('Token rechazado');
  });

  test('desconectar pide confirmación', async ({ page }) => {
    await gotoIntegrations(page);
    await page.getByRole('button', { name: 'Desconectar ana-e2e' }).click();
    const dialog = page.getByRole('dialog', { name: 'Desconectar cuenta' });
    await expect(dialog).toContainText('llavero del sistema');
    await dialog.getByRole('button', { name: 'Desconectar' }).click();
    await expect(page.locator('.forge-account')).toHaveCount(0);
    await expect(page.locator('.integrations-empty')).toBeVisible();
  });
});

test.describe('F-23.3 E2E · Clonar por pasos', () => {
  test('cuenta → búsqueda → destino → progreso por fases', async ({ page }) => {
    await openCloneWizard(page, { fixtures: { cloneStepMs: 150 } });
    const dialog = page.getByRole('dialog', { name: 'Clonar un repositorio' });

    // Paso 1: gh preseleccionado; se elige la cuenta de GitLab.
    const sources = dialog.getByRole('radio');
    await expect(sources).toHaveCount(3);
    await expect(sources.first()).toHaveAttribute('aria-checked', 'true');
    await dialog.getByRole('radio', { name: /GitLab/ }).click();
    await expect(dialog.getByRole('radio', { name: /GitLab/ })).toHaveAttribute('aria-checked', 'true');
    await expectNoSeriousViolations(page, '[role="dialog"]');
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();

    // Paso 2: búsqueda con espera entre pulsaciones.
    await dialog.getByLabel('Buscar repositorio').fill('infra');
    const search = dialog.getByLabel('Buscar repositorio');
    await expect(search).toHaveCSS('outline-style', 'none');
    await expect(search).toHaveCSS('box-shadow', 'none');
    await expect(dialog.locator('.clone-repo')).toHaveCount(1);
    await expectNoSeriousViolations(page, '[role="dialog"]');
    await dialog.locator('.clone-repo', { hasText: 'ana-e2e/infra' }).click();

    // Paso 3: destino con el nombre sugerido.
    await expect(dialog.getByLabel('Nombre de la carpeta')).toHaveValue('infra');
    await dialog.getByRole('button', { name: 'Elegir…' }).click();
    await expect(dialog.locator('.cmd-preview')).toContainText(
      'https://gitlab.com/ana-e2e/infra.git',
    );
    await dialog.getByRole('button', { name: 'Clonar', exact: true }).click();

    // Paso 4: barra con fases y porcentaje global creciente.
    const bar = dialog.getByRole('progressbar');
    await expect(bar).toBeVisible();
    await expect(dialog.locator('.clone-progress')).toContainText('Recibiendo objetos', { timeout: 5000 });
    await expect
      .poll(async () => Number(await bar.getAttribute('aria-valuenow')))
      .toBeGreaterThan(50);
    const sent = await calls(page, 'workspace.clone');
    expect(sent[0].payload).toMatchObject({
      url: 'https://gitlab.com/ana-e2e/infra.git',
      parentDir: '/home/ana/proyectos',
      directoryName: 'infra',
    });
    await expectNoSeriousViolations(page, '[role="dialog"]');
  });

  test('con gh lista tus repos y clona por SSH o HTTPS', async ({ page }) => {
    await openCloneWizard(page);
    const dialog = page.getByRole('dialog', { name: 'Clonar un repositorio' });
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(dialog.locator('.clone-repo')).not.toHaveCount(0);
    await dialog.locator('.clone-repo', { hasText: 'ana-e2e/web' }).click();
    await expect(dialog.getByLabel('Nombre de la carpeta')).toHaveValue('web');
  });

  test('la URL manual sigue disponible', async ({ page }) => {
    await openCloneWizard(page);
    const dialog = page.getByRole('dialog', { name: 'Clonar un repositorio' });
    await dialog.getByRole('radio', { name: /URL manual/ }).click();
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    const input = dialog.getByLabel('URL del repositorio');
    await input.fill('https://github.com/ana/demo.git');
    await expect(dialog.getByText('URL válida')).toBeVisible();
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(dialog.getByLabel('Nombre de la carpeta')).toHaveValue('demo');
  });
});

/** Capturas de Integraciones y del wizard de clonado. Ejecutar con SCREENSHOTS=1. */
test.describe('Inicio · Añadir repositorio', () => {
  test('abre un modal para elegir entre abrir, clonar, crear o escanear', async ({ page }) => {
    await installTauriMock(page);
    await page.goto('/');
    await expect(page.locator('.home')).toBeVisible();
    await page.locator('.home-add').click();
    const dialog = page.getByRole('dialog', { name: 'Añadir repositorio' });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('.add-repo-option')).toHaveCount(5); // + «Repositorio remoto (SSH)» (F-24)
    await expectNoSeriousViolations(page, '.dialog');
    await dialog.locator('.add-repo-option.t-clone').click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole('dialog', { name: 'Clonar un repositorio' })).toBeVisible();
  });
});

test.describe('Capturas de Integraciones', () => {
  test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');

  test('ajustes y wizard', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const shot = async (name: string, target: Page = page) => {
      await target.waitForTimeout(700);
      await target.screenshot({ path: path.resolve(process.cwd(), '../docs/images', `${name}.png`) });
    };
    await gotoIntegrations(page);
    await shot('integraciones');
    await page.getByRole('button', { name: 'Conectar cuenta de GitLab' }).click();
    await page.getByLabel('Servidor').fill('git.empresa.com');
    await shot('integraciones-conectar');
    await page.keyboard.press('Escape');

    // Página nueva: el mock del bridge se instala con addInitScript y no admite dos instalaciones.
    // La vista activa (Ajustes) se recuerda en el contexto, así que se vuelve a Inicio.
    const clone = await page.context().newPage();
    await clone.setViewportSize({ width: 1440, height: 900 });
    await installTauriMock(clone, { fixtures: { cloneStepMs: 400 } });
    await clone.goto('/');
    await clone.getByRole('navigation', { name: 'Pestañas' }).getByRole('button', { name: 'Inicio' }).click();
    await expect(clone.locator('.home')).toBeVisible();
    await clone.locator('.dash-new').click();
    await clone.getByRole('menuitem', { name: 'Clonar' }).click();
    const dialog = clone.getByRole('dialog', { name: 'Clonar un repositorio' });
    await dialog.getByRole('radio', { name: /GitLab/ }).click();
    await shot('clonar-cuenta', clone);
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(dialog.locator('.clone-repo')).toHaveCount(2);
    await shot('clonar-buscar', clone);
    await dialog.locator('.clone-repo', { hasText: 'ana-e2e/infra' }).click();
    await dialog.getByRole('button', { name: 'Elegir…' }).click();
    await shot('clonar-destino', clone);
    await dialog.getByRole('button', { name: 'Clonar', exact: true }).click();
    await expect(dialog.locator('.clone-progress')).toContainText('Recibiendo objetos', { timeout: 5000 });
    await clone.waitForTimeout(800);
    await shot('clonar-progreso', clone);
  });
});

test('Rediseño · recuerda el destino elegido aunque se cierre el asistente', async ({ page }) => {
  await openCloneWizard(page);
  const destination = async () => {
    await page.getByRole('button', { name: 'Siguiente →' }).click();
    await page.locator('.clone-repo', { hasText: 'ana-e2e/web' }).click();
  };
  await destination();
  await page.getByRole('button', { name: 'Elegir…' }).click();
  const folder = page.getByLabel('Carpeta donde guardarlo');
  await expect(folder).not.toHaveValue('');
  const chosen = await folder.inputValue();
  await page.reload();
  await page.locator('.dash-new').click();
  await page.getByRole('menuitem', { name: 'Clonar' }).click();
  await destination();
  await expect(folder).toHaveValue(chosen);
});
