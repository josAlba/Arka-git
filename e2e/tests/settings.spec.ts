import { createHash } from 'node:crypto';

import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, settings as defaultSettings } from '../helpers/fixtures';
import { installTauriMock } from '../helpers/tauri-mock';

const GRAVATAR_LABEL =
  'Usar avatares de Gravatar (envía el hash del email a gravatar.com)';

/** Abre Ajustes con un documento de settings concreto, sin salir a la red. */
async function gotoSettings(page: Page, settings: typeof defaultSettings) {
  await page.route('https://www.gravatar.com/**', (route) =>
    route.fulfill({ status: 404, body: '' }),
  );
  await installTauriMock(page, { fixtures: { settings } });
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.getByRole('button', { name: 'Ajustes' }).click();
}

/**
 * F-14: el idioma de la interfaz se cambia desde Ajustes, se aplica al instante y
 * sobrevive al siguiente arranque (el mock persiste el patch en `settings`).
 */
test.describe('F-14 E2E · idioma de la interfaz', () => {
  test('cambia a inglés sin recargar y vuelve a español', async ({ page }) => {
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();

    const language = page.getByLabel('Idioma de la interfaz');
    await expect(language).toHaveValue('es');
    await language.selectOption('en');

    // La UI cambia al instante: navegación, campo y opciones del tema.
    await expect(page.getByRole('button', { name: 'Settings' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Artificial intelligence' })).toBeVisible();
    await expect(page.getByLabel('Interface language')).toHaveValue('en');
    await expect(page.getByRole('radio', { name: 'Dark' })).toHaveCount(1);

    await page.getByLabel('Interface language').selectOption('es');
    await expect(page.getByRole('button', { name: 'Ajustes' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Inteligencia artificial' })).toBeVisible();
    await expect(page.getByLabel('Idioma de la interfaz')).toHaveValue('es');
  });
});

/**
 * #90: con el ajuste desmarcado no se pide ninguna imagen; al activarlo, la URL lleva el MD5
 * del email normalizado y `d=404`, y un 404 cae a las iniciales. El fixture parte de `false`
 * explícito (el valor por defecto es `true` desde #169) para no salir a la red en otros tests.
 *
 * Toda la red está simulada: la ruta de Gravatar se intercepta y responde 404.
 */
test.describe('#90 E2E · Avatares de Gravatar', () => {
  test('desactivado no pide imagen y al activarlo usa el hash del email con fallback', async ({
    page,
  }) => {
    const gravatarRequests: string[] = [];
    page.on('request', (request) => {
      if (request.url().includes('gravatar.com')) gravatarRequests.push(request.url());
    });
    await page.route('https://www.gravatar.com/**', (route) =>
      route.fulfill({ status: 404, body: '' }),
    );

    await gotoProjects(page);
    await openMainRepo(page);

    // Desactivado: ni una sola petición, iniciales como siempre.
    await expect(page.locator('.avatar-img')).toHaveCount(0);
    expect(gravatarRequests).toEqual([]);

    await page.getByRole('button', { name: 'Ajustes' }).click();
    const toggle = page.getByLabel(GRAVATAR_LABEL);
    await expect(toggle).not.toBeChecked();
    await toggle.check();
    await expect(toggle).toBeChecked();

    const lastPatch = await page.evaluate(() => {
      const e2e = (window as unknown as {
        __ARKA_E2E__: {
          calls: Array<{ type: string; payload: { patch?: Record<string, unknown> } }>;
        };
      }).__ARKA_E2E__;
      const updates = e2e.calls.filter((call) => call.type === 'settings.update');
      return updates.at(-1)?.payload.patch;
    });
    expect(lastPatch?.gravatarEnabled).toBe(true);

    // Volvemos al grafo: ahora sí se pide la foto, con el hash del autor correcto.
    await page
      .locator('.titlebar-tabs .tab-main', { hasText: 'arka-git' })
      .click();
    await expect(page.locator('.graph-row')).not.toHaveCount(0);
    await expect
      .poll(() => gravatarRequests.length, { message: 'esperando la petición a Gravatar' })
      .toBeGreaterThan(0);

    const email = historyRows[0].authorEmail.trim().toLowerCase();
    const hash = createHash('md5').update(email).digest('hex');
    expect(
      gravatarRequests.some((url) =>
        new RegExp(`/avatar/${hash}\\?s=\\d+&d=404$`).test(url),
      ),
      `ninguna URL usa el hash de ${email}: ${gravatarRequests.join(', ')}`,
    ).toBe(true);

    // El 404 retira la imagen y las iniciales siguen visibles.
    await expect(page.locator('.avatar-img')).toHaveCount(0);
    await expect(page.locator('.graph-row .avatar').first()).toContainText('AP');
  });
});

/**
 * #169: Gravatar viene activado por defecto. Una instalación nueva (o un documento antiguo sin el
 * campo) muestra el check marcado; un `false` explícito se conserva y sigue desmarcado.
 *
 * El fixture global mantiene `gravatarEnabled: false` para que el resto de tests no salgan a red.
 */
test.describe('#169 E2E · Gravatar activado por defecto', () => {
  test('una instalación nueva muestra el check marcado', async ({ page }) => {
    await gotoSettings(page, { ...defaultSettings, gravatarEnabled: true });
    await expect(page.getByLabel(GRAVATAR_LABEL)).toBeChecked();
  });

  test('un documento antiguo sin gravatarEnabled carga con el check marcado', async ({ page }) => {
    const legacy = { ...defaultSettings } as Record<string, unknown>;
    delete legacy.gravatarEnabled;
    await gotoSettings(page, legacy as unknown as typeof defaultSettings);
    await expect(page.getByLabel(GRAVATAR_LABEL)).toBeChecked();
  });

  test('un gravatarEnabled:false explícito sigue desmarcado', async ({ page }) => {
    await gotoSettings(page, { ...defaultSettings, gravatarEnabled: false });
    await expect(page.getByLabel(GRAVATAR_LABEL)).not.toBeChecked();
  });
});

/**
 * #286: Ajustes → General se agrupa en subsecciones, usa interruptores (`role="switch"`) y el tema
 * es un control segmentado accesible (radiogroup con flechas) que conserva el foco al guardar.
 */
test.describe('#286 E2E · Ajustes agrupados y controles', () => {
  test('subsecciones, interruptores, selects acotados y tema con flechas', async ({ page }) => {
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();

    for (const name of ['Apariencia', 'Herramientas', 'Comportamiento', 'Privacidad']) {
      await expect(page.getByRole('heading', { level: 3, name, exact: true })).toBeVisible();
    }
    await expect(page.getByRole('switch', { name: GRAVATAR_LABEL })).toBeVisible();
    const language = await page.getByLabel('Idioma de la interfaz').boundingBox();
    expect(language!.width).toBeLessThanOrEqual(420);

    const theme = page.getByRole('radiogroup', { name: 'Tema' });
    const dark = theme.getByRole('radio', { name: 'Oscuro' });
    const light = theme.getByRole('radio', { name: 'Claro' });
    await expect(dark).toHaveAttribute('aria-checked', 'true');
    await expect(light).toHaveAttribute('tabindex', '-1');

    await dark.focus();
    await page.keyboard.press('ArrowRight');
    await expect(light).toHaveAttribute('aria-checked', 'true');
    await expect(light).toBeFocused();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');

    await page.keyboard.press('Home');
    await expect(dark).toHaveAttribute('aria-checked', 'true');
    await expect(dark).toBeFocused();
  });
});
