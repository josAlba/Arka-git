import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { settings } from '../helpers/fixtures';
import { findLayoutIssues } from '../helpers/layout';

/**
 * #250: auditoría de maquetación sin píxeles. En las pantallas principales, a 1024 y
 * 1440 px y en los dos temas, ningún texto o chip se monta sobre otro, nada se sale
 * de su caja y la página no tiene scroll horizontal.
 */
const WIDTHS = [1024, 1440] as const;
const THEMES = ['dark', 'light'] as const;

/** Pestañas del repositorio que se auditan (índice en la barra de vistas). */
const REPO_TABS: Array<[string, RegExp]> = [
  ['Historial', /^Historial/],
  ['Cambios', /^Cambios/],
  ['Actividad', /^Actividad/],
  ['Salud', /^Salud/],
  ['Reflog', /^Reflog/],
  ['Dependencias', /^Dependencias/],
  ['Hooks', /^Hooks/],
  ['Comparar', /^Comparar/],
];

/**
 * Recortes intencionados: con poco ancho el historial recorta sus últimas columnas
 * (ver «.commit-graph» en styles.css) en vez de pintar sobre el panel de detalle.
 */
const ALLOW_CLIP = ['.commit-graph'];

async function expectCleanLayout(page: Page, screen: string, scope = 'body') {
  const issues = await findLayoutIssues(page, scope, { allowClip: ALLOW_CLIP });
  expect(issues, `${screen}: ${JSON.stringify(issues, null, 2)}`).toEqual([]);
}

for (const theme of THEMES) {
  for (const width of WIDTHS) {
    test.describe(`#250 maquetación · ${width}px · tema ${theme}`, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 900 });
        await page.emulateMedia({ reducedMotion: 'reduce' });
      });

      test('Inicio, Repositorios y Ajustes', async ({ page }) => {
        await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
        await expectCleanLayout(page, 'Repositorios');
        await page.locator('.home-nav-list .home-nav-item').first().click();
        await expect(page.locator('.dash-continue')).toBeVisible();
        await expectCleanLayout(page, 'Inicio');
        await page.getByRole('button', { name: 'Ajustes' }).click();
        const sections = page.locator('.settings nav .side-item');
        const count = await sections.count();
        for (let i = 0; i < count; i++) {
          await sections.nth(i).click();
          await expectCleanLayout(page, `Ajustes ${i}`);
        }
      });

      test('pestañas del repositorio', async ({ page }) => {
        await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
        await openMainRepo(page);
        for (const [name, label] of REPO_TABS) {
          await openRepoTab(page, label);
          await expectCleanLayout(page, name);
        }
      });

      test('Tags de la barra lateral: el nombre se ve y la fila es un botón (#270)', async ({ page }) => {
        await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
        await openMainRepo(page);
        await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Tags' }).click();
        const row = page.locator('.sidebar .side-item.tag', { hasText: 'v0.5.0' });
        await expect(row).toBeVisible();
        await expect(row).toHaveJSProperty('tagName', 'BUTTON');
        await expect(row).toHaveAccessibleName(/^v0\.5\.0 anotado 2026-12-01, /);
        const name = (await row.locator('.tag-name').boundingBox())!;
        expect(name.width).toBeGreaterThan(20);
        const badge = row.locator('.tag-badge');
        expect(await badge.evaluate((el) => getComputedStyle(el).fontSize)).toBe('11px');
        await expectCleanLayout(page, 'Tags', '.tag-row');

        // Es un control enfocable: se alcanza con el teclado.
        await row.focus();
        await expect(row).toBeFocused();
      });

      test('Ramas de la barra lateral: la fila es un botón (F-05)', async ({ page }) => {
        await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
        await openMainRepo(page);
        const row = page.locator('.sidebar .side-item.branch', { hasText: 'develop' }).first();
        await expect(row).toBeVisible();
        await expect(row).toHaveJSProperty('tagName', 'BUTTON');
        // El nombre accesible empieza por el texto visible y añade lo que solo se ve con iconos.
        await expect(row).toHaveAccessibleName('develop ↑1, Rama actual, También en el remoto');
        // Las acciones son hermanas del botón, no hijas (axe `nested-interactive`).
        await expect(row.locator('button')).toHaveCount(0);
        await expectCleanLayout(page, 'Ramas', '.branch-row');

        await row.focus();
        await expect(row).toBeFocused();
      });

      test('Salud: el estado del mantenimiento no pisa la frecuencia (#250)', async ({ page }) => {
        await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
        await openMainRepo(page);
        await openRepoTab(page, /^Salud/);
        const card = page.locator('.health-card-maint');
        await expect(card.locator('.health-chip.ok')).toHaveText('Programado en este sistema');
        await expectCleanLayout(page, 'Salud', '.health-card-maint');

        // Un estado mucho más largo (otro idioma o un texto futuro) tampoco se sale.
        await card.locator('.health-chip.ok').evaluate((el) => {
          el.textContent = 'Programado en este sistema con el planificador del usuario actual';
        });
        await expectCleanLayout(page, 'Salud (estado largo)', '.health-card-maint');
        const chip = (await card.locator('.health-chip.ok').boundingBox())!;
        const freq = (await card.locator('.health-maint-stats dd').nth(1).boundingBox())!;
        expect(chip.x + chip.width).toBeLessThanOrEqual(freq.x);
      });
    });
  }
}

/**
 * C2 (revisión final): a 1024×700 (la ventana admite hasta 640 px de alto) el panel WIP del
 * Historial muestra la fila «Sin preparar · Descartar · Preparar» entera: la lista de archivos
 * tiene scroll propio y el formulario de commit queda debajo, sin superponerse.
 */
for (const theme of THEMES) {
  test(`C2 panel WIP a 1024×700 · tema ${theme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 700 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
    await openMainRepo(page);
    await page.locator('.wip-row').click();
    const panel = page.locator('aside.wip-panel');
    await expect(panel).toBeVisible();

    const files = (await panel.locator('.wip-files').boundingBox())!;
    const form = (await panel.locator('.commit-form').boundingBox())!;
    const box = (await panel.boundingBox())!;
    expect(files.height).toBeGreaterThanOrEqual(120);
    expect(files.y + files.height).toBeLessThanOrEqual(form.y + 0.5);
    expect(form.y + form.height).toBeLessThanOrEqual(box.y + box.height + 0.5);

    const head = panel.locator('.wip-section-head').first();
    await expect(head).toBeVisible();
    const row = (await head.boundingBox())!;
    expect(row.y + row.height).toBeLessThanOrEqual(form.y + 0.5);
    await expectCleanLayout(page, 'Panel WIP 1024×700', 'aside.wip-panel');
  });
}

/**
 * Revisión final: a 1024 px las columnas de refs y del carril dejaban la fila «Cambios sin
 * commit» del grafo sin sitio y el resumen medía 0 px. Ahora la pista se oculta antes.
 */
for (const theme of THEMES) {
  test(`fila WIP del grafo a 1024 px · tema ${theme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 900 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
    await openMainRepo(page);
    const summary = page.locator('.graph-wip-row .wip-summary');
    await expect(summary).toBeVisible();
    const box = (await summary.boundingBox())!;
    expect(box.width).toBeGreaterThan(40);
  });
}

/**
 * #269: con el detalle y el asistente abiertos el historial sigue siendo usable. El detalle
 * pasa a un cajón superpuesto, el mensaje conserva 240 px, «Rama / Tag» va en chips por
 * debajo de 1366 px y la cabecera del grafo no muestra «GRA…» cortado.
 */
test.describe('#269 historial con el detalle y el asistente abiertos', () => {
  for (const width of [1280, 1440]) {
    test(`${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await gotoProjects(page);
      await openMainRepo(page);
      await page.locator('.graph-row').nth(1).click();
      await expect(page.locator('#repo-detail-panel')).toBeVisible();
      await page.keyboard.press('Control+I');
      await expect(page.locator('.assistant-panel')).toBeVisible();

      await expect(page.locator('.graph-layout')).toHaveClass(/detail-drawer/);
      const message = (await page.locator('.graph-columns-header > .graph-col.grow').boundingBox())!;
      expect(message.width).toBeGreaterThanOrEqual(240);
      await expect(page.locator('.graph-col-label', { hasText: /^Grafo$/i })).toHaveCount(0);
      await expect(page.locator('.graph-col-icon')).toHaveAttribute('aria-label', 'Grafo');
      if (width < 1366) {
        await expect(page.locator('.graph-col-label', { hasText: /^Rama/i })).toHaveCount(0);
        await expect(page.locator('.graph-refs-cell.inline').first()).toBeVisible();
      }
      await expectCleanLayout(page, `Historial ${width}px con asistente`, '.graph-wrap');

      // El cajón se cierra con Escape.
      await page.locator('#repo-detail-panel button').first().press('Escape');
      await expect(page.locator('#repo-detail-panel')).toBeHidden();
    });
  }
});

/**
 * #250: en tema claro los colores semánticos (ok, aviso, peligro, acento y carriles del
 * grafo) se usaban con los tonos del tema oscuro y no llegaban a 4,5:1 como texto.
 */
test.describe('#250 contraste en tema claro', () => {
  async function expectContrast(page: Page, screen: string, include: string) {
    const results = await new AxeBuilder({ page })
      .include(include)
      .withRules(['color-contrast'])
      .analyze();
    const nodes = results.violations.flatMap((v) => v.nodes.map((n) => n.target.join(' ')));
    expect(nodes, screen).toEqual([]);
  }

  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
  });

  test('Ajustes: Integraciones y Claves SSH', async ({ page }) => {
    await gotoProjects(page, { fixtures: { settings: { ...settings, theme: 'light' } } });
    await page.getByRole('button', { name: 'Ajustes' }).click();
    await page.locator('.settings nav').getByRole('button', { name: 'Integraciones' }).click();
    await expect(page.locator('.integration-state').first()).toBeVisible();
    await expectContrast(page, 'Integraciones', '.settings .pane');
    await page.locator('.settings nav').getByRole('button', { name: 'Claves SSH' }).click();
    await expect(page.locator('.badge.up').first()).toBeVisible();
    await expect(page.locator('.integration-state.ok')).toBeVisible();
    await expectContrast(page, 'Claves SSH', '.settings .pane');
  });

  test('Historial, detalle de commit y Repositorios', async ({ page }) => {
    await gotoProjects(page, { fixtures: { settings: { ...settings, theme: 'light' } } });
    await expectContrast(page, 'Repositorios', '.projects');
    await openMainRepo(page);
    await page.locator('.graph-row').nth(1).click();
    await expect(page.locator('.commit-files-section')).toBeVisible();
    await expectContrast(page, 'Historial', '.content');
  });
});

/**
 * #373: en Ajustes el contenedor con scroll llega al borde derecho de la ventana (su barra de
 * scroll ya no flota en mitad de la pantalla) y los formularios mantienen un ancho legible.
 */
for (const theme of THEMES) {
  test(`#373 Ajustes ocupa todo el ancho a 1600 px · tema ${theme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 900 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { settings: { ...settings, theme } } });
    await page.getByRole('button', { name: 'Ajustes' }).click();
    const sections = page.locator('.settings nav .side-item');
    const count = await sections.count();
    for (let i = 0; i < count; i++) {
      await sections.nth(i).click();
      const pane = (await page.locator('.settings .pane').boundingBox())!;
      expect(pane.x + pane.width, `sección ${i}`).toBeGreaterThanOrEqual(1600 - 1);
      const content = (await page.locator('.settings-content').boundingBox())!;
      expect(content.width, `sección ${i}`).toBeLessThanOrEqual(820 + 0.5);
    }
  });
}
