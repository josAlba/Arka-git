import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Locator, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';

// #281: principales Historial · Cambios · GitHub · Salud; el resto en «Herramientas».
const NAMES = [
  'Historial',
  /^Cambios/,
  'GitHub',
  'Salud',
  'Actividad',
  'Memoria',
  'Engram',
  'Reflog',
  'Dependencias',
  'Hooks',
  'Comparar',
  'Revisión',
  'Notas',
];

/** Caja visible de un elemento (falla si no está en el layout). */
async function box(locator: Locator) {
  const b = await locator.boundingBox();
  expect(b, 'el elemento debe tener caja').not.toBeNull();
  return b!;
}

/** La pestaña está entera dentro de la zona visible de la barra. */
async function fullyVisibleInBar(page: Page, tab: Locator): Promise<boolean> {
  if (!(await tab.isVisible())) return false;
  const list = await box(page.locator('.viewtabs'));
  const r = await box(tab);
  return r.x >= list.x - 1 && r.x + r.width <= list.x + list.width + 1;
}

const allTabs = (page: Page) => page.locator('.viewtabs [role="tab"]');
const visibleTabs = (page: Page) => page.locator('.viewtabs [role="tab"]:visible');
const moreButton = (page: Page) => page.locator('.viewtabs-more-btn');
const menu = (page: Page) => page.locator('.viewtabs-menu');

/** Ninguna pestaña visible está cortada y, con «Más», visibles + menú suman las 13. */
async function expectNoHalfCutTabs(page: Page) {
  for (const tab of await visibleTabs(page).all()) {
    expect(await fullyVisibleInBar(page, tab), await tab.innerText()).toBe(true);
  }
  const bar = await box(page.locator('.viewtabs-bar'));
  if (await moreButton(page).isVisible()) {
    const more = await box(moreButton(page));
    expect(more.x + more.width).toBeLessThanOrEqual(bar.x + bar.width + 1);
    const last = await box(visibleTabs(page).last());
    expect(last.x + last.width).toBeLessThanOrEqual(more.x + 1);
  }
}

async function openRepo(page: Page, width: number, assistant = false) {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await gotoProjects(page);
  await openMainRepo(page);
  // El ancho se fija ya en el repositorio: la barra se recalcula al redimensionar.
  await page.setViewportSize({ width, height: 800 });
  if (assistant) {
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
  }
  await expect(allTabs(page)).toHaveCount(13);
}

test.describe('#256 · pestañas que caben y menú «Más»', () => {
  test('a 1920 px solo se ven las 4 principales y el resto está en «Más»', async ({ page }) => {
    await openRepo(page, 1920);
    await expect(visibleTabs(page)).toHaveCount(4);
    for (const name of NAMES.slice(0, 4)) {
      await expect(page.locator('.viewtabs').getByRole('tab', { name })).toBeVisible();
    }
    await expect(moreButton(page)).toBeVisible();
    await expect(moreButton(page)).toHaveText('Herramientas');
    await expectNoHalfCutTabs(page);

    await moreButton(page).click();
    await expect(menu(page).getByRole('menuitemradio')).toHaveCount(9);
  });

  test('a 1920 px una secundaria activa se añade tras las principales', async ({ page }) => {
    await openRepo(page, 1920);
    await openRepoTab(page, 'Dependencias');
    await expect(visibleTabs(page)).toHaveCount(5);
    await expect(visibleTabs(page).last()).toHaveAccessibleName('Dependencias');
    await openRepoTab(page, 'Historial');
    await expect(visibleTabs(page)).toHaveCount(4);
  });

  for (const width of [1024, 1280]) {
    test(`a ${width} px las que no caben van a «Más»`, async ({ page }) => {
      await openRepo(page, width);
      const more = moreButton(page);
      await expect(more).toBeVisible();
      await expect(more).toHaveAttribute('aria-haspopup', 'menu');
      await expect(more).toHaveAttribute('aria-expanded', 'false');
      const visible = await visibleTabs(page).count();
      expect(visible).toBeGreaterThan(2);
      expect(visible).toBeLessThan(13);
      await expect(page.getByRole('tab', { name: 'Historial' })).toBeVisible();
      await expectNoHalfCutTabs(page);

      await more.click();
      await expect(more).toHaveAttribute('aria-expanded', 'true');
      await expect(menu(page)).toHaveAttribute('role', 'menu');
      const items = menu(page).getByRole('menuitemradio');
      await expect(items).toHaveCount(13 - visible);
      await expect(items.last()).toHaveAccessibleName('Notas');
      for (const item of await items.all()) {
        await expect(item).toHaveAttribute('aria-checked', 'false');
      }
    });
  }

  test('elegir una pestaña del menú la pone a la vista y activa', async ({ page }) => {
    await openRepo(page, 1280);
    const notes = page.getByRole('tab', { name: 'Notas' });
    await expect(notes).toBeHidden();
    const visibleBefore = await visibleTabs(page).count();

    await moreButton(page).click();
    await menu(page).getByRole('menuitemradio', { name: 'Notas' }).click();
    await expect(menu(page)).toBeHidden();
    await expect(notes).toHaveAttribute('aria-selected', 'true');
    await expect(notes).toBeFocused();
    await expect.poll(() => fullyVisibleInBar(page, notes)).toBe(true);
    // Se añade tras las principales (o ocupa el sitio de la última si no cabe).
    expect(await visibleTabs(page).count()).toBeLessThanOrEqual(visibleBefore + 1);
    await expectNoHalfCutTabs(page);

    // La desplazada está ahora en el menú; la activa está marcada y no se repite.
    await moreButton(page).click();
    await expect(menu(page).getByRole('menuitemradio', { name: 'Notas' })).toHaveCount(0);
    const total = (await visibleTabs(page).count()) + (await menu(page).getByRole('menuitemradio').count());
    expect(total).toBe(13);
  });

  test('el menú se maneja con el teclado y Escape devuelve el foco', async ({ page }) => {
    await openRepo(page, 1024);
    const more = moreButton(page);
    await more.focus();
    await page.keyboard.press('ArrowDown');
    await expect(more).toHaveAttribute('aria-expanded', 'true');
    const items = menu(page).getByRole('menuitemradio');
    await expect(items.first()).toBeFocused();

    await page.keyboard.press('ArrowDown');
    await expect(items.nth(1)).toBeFocused();
    await page.keyboard.press('End');
    await expect(items.last()).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(items.first()).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(items.last()).toBeFocused();
    await page.keyboard.press('Home');
    await expect(items.first()).toBeFocused();

    await page.keyboard.press('Escape');
    await expect(menu(page)).toBeHidden();
    await expect(more).toHaveAttribute('aria-expanded', 'false');
    await expect(more).toBeFocused();

    // Enter abre el menú y elige la pestaña enfocada.
    await page.keyboard.press('ArrowUp');
    await expect(items.last()).toBeFocused();
    await page.keyboard.press('Enter');
    const notes = page.getByRole('tab', { name: 'Notas' });
    await expect(notes).toHaveAttribute('aria-selected', 'true');
    await expect(notes).toBeFocused();
  });
});

test.describe('#230 / #256 · barra de pestañas con el asistente abierto', () => {
  test.beforeEach(async ({ page }) => {
    await openRepo(page, 1280, true);
  });

  test('ninguna pestaña se parte en dos líneas ni se corta', async ({ page }) => {
    // El contador de cambios va en una insignia; el nombre accesible no cambia.
    const changes = page.getByRole('tab', { name: /^Cambios/ });
    await expect(changes.locator('.viewtab-badge')).toHaveText('1');
    await expect(changes).toHaveAccessibleName('Cambios (1)');
    await expect(moreButton(page)).toBeVisible();

    const tabs = visibleTabs(page);
    const first = await box(tabs.first());
    for (const tab of await tabs.all()) {
      const r = await box(tab);
      // Misma altura y misma línea que la primera: nada se apila.
      expect(Math.abs(r.height - first.height)).toBeLessThanOrEqual(0.5);
      expect(Math.abs(r.y - first.y)).toBeLessThanOrEqual(0.5);
      // La etiqueta ocupa una sola línea.
      const lines = await tab
        .locator('.viewtab-label')
        .evaluate((el) => el.getClientRects().length);
      expect(lines).toBe(1);
    }
    await expectNoHalfCutTabs(page);
  });

  test('todas las pestañas se alcanzan con el ratón y quedan enteras', async ({ page }) => {
    for (const name of NAMES) {
      await openRepoTab(page, name);
      const tab = page.locator('.viewtabs').getByRole('tab', { name });
      await expect.poll(() => fullyVisibleInBar(page, tab)).toBe(true);
      await expectNoHalfCutTabs(page);
    }
  });

  test('las flechas recorren las pestañas y la activa siempre se ve', async ({ page }) => {
    const history = page.getByRole('tab', { name: 'Historial' });
    await expect(history).toHaveAttribute('tabindex', '0');
    await history.focus();

    await page.keyboard.press('End');
    const last = page.getByRole('tab', { name: 'Notas' });
    await expect(last).toHaveAttribute('aria-selected', 'true');
    await expect(last).toBeFocused();
    await expect(last).toHaveAttribute('tabindex', '0');
    await expect(history).toHaveAttribute('tabindex', '-1');
    await expect.poll(() => fullyVisibleInBar(page, last)).toBe(true);

    await page.keyboard.press('ArrowLeft');
    const review = page.getByRole('tab', { name: 'Revisión' });
    await expect(review).toBeFocused();
    await expect(review).toHaveAttribute('aria-selected', 'true');
    await expect.poll(() => fullyVisibleInBar(page, review)).toBe(true);

    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await expect(history).toBeFocused();
    await expect(history).toHaveAttribute('aria-selected', 'true');
    await expect.poll(() => fullyVisibleInBar(page, history)).toBe(true);
  });

  test('la barra y el menú no tienen violaciones WCAG 2.1 AA en ningún tema', async ({ page }) => {
    await moreButton(page).click();
    await expect(menu(page)).toBeVisible();
    for (const theme of ['dark', 'light']) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      const results = await new AxeBuilder({ page })
        .include('.viewtabs-bar')
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
        .analyze();
      const serious = results.violations
        .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
        .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
      expect(serious).toEqual([]);
    }
  });
});
