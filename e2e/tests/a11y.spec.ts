import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { installTauriMock } from '../helpers/tauri-mock';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

/**
 * F-54: se exige cero violaciones de impacto `critical` o `serious` en WCAG 2.1 AA.
 *
 * No hay exclusiones (`disableRules`): si aparece una regla nueva hay que corregir la UI.
 * Las violaciones `moderate`/`minor` se adjuntan al informe para revisarlas sin romper CI.
 */
async function expectNoSeriousViolations(page: Page, name: string) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_AA).analyze();
  const serious = results.violations.filter((violation) =>
    ['critical', 'serious'].includes(violation.impact ?? ''),
  );
  const rest = results.violations.filter(
    (violation) => !['critical', 'serious'].includes(violation.impact ?? ''),
  );

  await test.info().attach(`axe-${name}.json`, {
    body: JSON.stringify({ serious, rest }, null, 2),
    contentType: 'application/json',
  });

  expect(
    serious.map((violation) => ({
      id: violation.id,
      impact: violation.impact,
      help: violation.help,
      nodes: violation.nodes.map((node) => node.target.join(' ')),
    })),
  ).toEqual([]);
}

test.describe('F-54 E2E · Accesibilidad WCAG 2.1 AA', () => {
  test('Inicio (dashboard) no tiene violaciones críticas ni serias', async ({ page }) => {
    // Sin animaciones de entrada: axe debe medir el contraste final, no un fundido a medias.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await installTauriMock(page);
    await page.goto('/');
    await expect(page.locator('.home-repo-row')).toHaveCount(4);
    await expect(page.locator('.dash-pr').first()).toBeVisible();
    await expectNoSeriousViolations(page, 'inicio');
  });

  test('Proyectos no tiene violaciones críticas ni serias', async ({ page }) => {
    await gotoProjects(page);
    await expect(page.locator('.project-card')).toHaveCount(4);
    await expectNoSeriousViolations(page, 'proyectos');
  });

  test('el repositorio (grafo) no tiene violaciones críticas ni serias', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await expect(page.locator('.graph-row')).toHaveCount(8);
    await expectNoSeriousViolations(page, 'repositorio-grafo');
  });

  test('el diálogo del wizard no tiene violaciones críticas ni serias', async ({
    page,
  }) => {
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Crear', exact: true }).click();
    await expect(
      page.getByRole('dialog', { name: 'Crear un repositorio nuevo' }),
    ).toBeVisible();
    await expectNoSeriousViolations(page, 'wizard-crear');
  });

  test('la paleta de comandos no tiene violaciones críticas ni serias', async ({
    page,
  }) => {
    await gotoProjects(page);
    await page.keyboard.press('Control+K');
    await expect(
      page.getByRole('dialog', { name: 'Paleta de comandos' }),
    ).toBeVisible();
    await expectNoSeriousViolations(page, 'paleta-comandos');
  });
});
