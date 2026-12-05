import { createHash } from 'node:crypto';

import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows } from '../helpers/fixtures';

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
    await expect(page.getByRole('option', { name: 'Dark' })).toHaveCount(1);

    await page.getByLabel('Interface language').selectOption('es');
    await expect(page.getByRole('button', { name: 'Ajustes' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Inteligencia artificial' })).toBeVisible();
    await expect(page.getByLabel('Idioma de la interfaz')).toHaveValue('es');
  });
});

/**
 * #90: Gravatar es opt-in. Sin el ajuste no se pide ninguna imagen; al activarlo, la URL
 * lleva el MD5 del email normalizado y `d=404`, y un 404 cae a las iniciales.
 *
 * Toda la red está simulada: la ruta de Gravatar se intercepta y responde 404.
 */
test.describe('#90 E2E · Avatares de Gravatar', () => {
  test('el toggle es opt-in y la imagen usa el hash del email con fallback', async ({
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
    const toggle = page.getByLabel(
      'Usar avatares de Gravatar (envía el hash del email a gravatar.com)',
    );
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
