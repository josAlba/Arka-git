import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, settings } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
      ).__ARKA_E2E__.calls.filter((call) => call.type === t),
    type,
  );
}

const row = (page: Page, index: number) => page.locator(`#graph-row-${historyRows[index].hash}`);

test.describe('F-31 E2E · Verificación de firmas', () => {
  test('el grafo pinta badges distintos para firma válida e inválida y nada sin firma', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await expect(row(page, 0).locator('.sig-badge.sig-verified')).toBeVisible();
    await expect(row(page, 0).locator('.sig-badge')).toHaveAttribute('aria-label', /Firma verificada/);
    await expect(row(page, 1).locator('.sig-badge.sig-invalid')).toBeVisible();
    await expect(row(page, 1).locator('.sig-badge')).toHaveAttribute('title', /Firma inválida/);
    await expect(row(page, 2).locator('.sig-badge')).toHaveCount(0);

    // Se piden en lote solo los commits visibles, sin repetir hashes.
    const requested = (await calls(page, 'vc.signatures')).flatMap(
      (c) => c.payload.hashes as string[],
    );
    expect(requested).toContain(historyRows[0].hash);
    expect(new Set(requested).size).toBe(requested.length);
  });

  test('el detalle del commit muestra firmante, huella, fecha y explicación', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await row(page, 0).click();
    const section = page.locator('.commit-signature');
    await expect(section).toContainText('Firma verificada');
    await expect(section).toContainText('Ana Pruebas <ana.pruebas@e2e.test>');
    await expect(section).toContainText('EFA1 2710 B1E0 6712 7B8E');
    await expect(section).toContainText('Fecha de la firma');
    await expect(section.locator('.sig-explanation')).toContainText('de confianza');

    await row(page, 1).click();
    await expect(section).toContainText('Firma inválida');
    await expect(section.locator('.sig-explanation')).toContainText('manipulado');

    // Un commit sin firma no muestra la sección.
    await row(page, 2).click();
    await expect(page.locator('.detail')).toContainText(historyRows[2].summary);
    await expect(section).toHaveCount(0);
  });

  test('la vista de tags indica el estado de la firma de los tags anotados', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    // #270: la firma es hermana del botón de la fila, no hija (no se anidan controles).
    await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Tags' }).click();
    const tag = page.locator('.tag-row', { hasText: 'v0.5.0' });
    await expect(tag.locator('.sig-badge.sig-verified')).toBeVisible();
    await tag.locator('.sig-badge').click();
    const dialog = page.getByRole('dialog', { name: 'Firma del tag v0.5.0' });
    await expect(dialog).toContainText('Firma verificada');
    await expect(dialog).toContainText('EFA1 2710');
    await dialog.getByRole('button', { name: 'Cerrar' }).last().click();
    await expect(dialog).toHaveCount(0);
  });

  test('Ajustes lista las claves de confianza y desactiva los badges', async ({ page }) => {
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();
    await page.locator('.settings nav').getByRole('button', { name: 'Firmas' }).click();

    const keys = page.locator('.trusted-key');
    await expect(keys).toHaveCount(2);
    await expect(keys.first()).toContainText('Ana Pruebas <ana.pruebas@e2e.test>');
    await expect(page.locator('.trusted-keys-section')).toContainText('/home/ana/.ssh/allowed_signers');

    const toggle = page.getByLabel('Mostrar insignias de firma en el historial');
    await expect(toggle).toBeChecked();
    await toggle.uncheck();
    await expect
      .poll(async () =>
        (await calls(page, 'settings.update')).map(
          (c) => (c.payload.patch as Record<string, unknown>)?.signatureBadges,
        ),
      )
      .toContain(false);
  });

  test('con los badges desactivados no se piden firmas para el grafo', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { settings: { ...settings, signatureBadges: false } as typeof settings },
    });
    await openMainRepo(page);
    await expect(row(page, 0)).toBeVisible();
    await expect(page.locator('.graph-row .sig-badge')).toHaveCount(0);
    expect(await calls(page, 'vc.signatures')).toEqual([]);
  });
});
