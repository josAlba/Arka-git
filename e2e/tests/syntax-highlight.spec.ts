import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { settings as defaultSettings } from '../helpers/fixtures';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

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

async function openPrReview(page: Page, settings?: typeof defaultSettings): Promise<void> {
  await gotoProjects(page, settings ? { fixtures: { settings } } : {});
  await openMainRepo(page);
  await openRepoTab(page, 'GitHub');
  await page
    .locator('.gh-pr', { hasText: '#42' })
    .getByRole('button', { name: 'Revisar', exact: true })
    .click();
  await expect(page.getByRole('tab', { name: 'Revisión' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.locator('.review-view')).toBeVisible();
  await expect(page.locator('.review-file-row')).toHaveCount(3);
}

test.describe('F-33.9 E2E · Resaltado de sintaxis y temas', () => {
  test('resalta el diff por lenguaje, convive con los fondos y nunca interpreta HTML', async ({
    page,
  }) => {
    await openPrReview(page);
    await page.locator('.review-file', { hasText: 'src/review.rs' }).click();
    const diff = page.locator('.review-diff .diff');
    await expect(diff).toContainText('Línea de la comparación');

    await expect(diff.locator('.tok.keyword', { hasText: /^fn$/ }).first()).toBeVisible();
    await expect(diff.locator('.tok.function', { hasText: /^save$/ }).first()).toBeVisible();
    await expect(diff.locator('.tok.type', { hasText: /^i32$/ }).first()).toBeVisible();
    await expect(diff.locator('.tok.comment', { hasText: 'guarda el resultado' }).first()).toBeVisible();
    await expect(diff.locator('.tok.string', { hasText: '<img' }).first()).toBeVisible();
    await expect(diff.locator('.tok.number', { hasText: /^1$/ }).first()).toBeVisible();

    // El código nunca se interpreta como HTML: el texto se ve literal y no hay <img>.
    await expect(diff.locator('img')).toHaveCount(0);
    await expect(diff).toContainText('<img src=x onerror=alert(1)>');

    // El fondo de línea añadida/borrada sigue presente y los tokens no lo tapan.
    const add = diff.locator('.ln.add').first();
    await expect(add).toBeVisible();
    const addBg = await add.evaluate((el) => getComputedStyle(el).backgroundColor);
    expect(addBg).not.toBe('rgba(0, 0, 0, 0)');
    expect(addBg).not.toBe('transparent');
    const tokenBg = await diff
      .locator('.tok.function')
      .first()
      .evaluate((el) => getComputedStyle(el).backgroundColor);
    expect(tokenBg).toBe('rgba(0, 0, 0, 0)');

    const results = await new AxeBuilder({ page }).withTags(WCAG_AA).include('.review-diff').analyze();
    const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
    expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
  });

  test('el selector rápido del visor cambia el tema al instante y lo guarda', async ({ page }) => {
    await openPrReview(page);
    await page.locator('.review-file', { hasText: 'src/review.rs' }).click();
    const diff = page.locator('.review-diff .diff');
    const functionToken = diff.locator('.tok.function', { hasText: /^save$/ }).first();
    await expect(functionToken).toBeVisible();
    const before = await functionToken.evaluate((el) => getComputedStyle(el).color);

    const quick = page.locator('.review-diff-head').getByLabel('Tema del resaltado de sintaxis');
    await expect(quick).toHaveValue('follow');
    await expect(page.locator('html')).toHaveAttribute('data-code-theme', 'github-dark');

    await quick.selectOption('monokai');
    await expect(page.locator('html')).toHaveAttribute('data-code-theme', 'monokai');
    await expect.poll(async () => (await calls(page, 'settings.update')).at(-1)?.payload.patch).toEqual({
      syntaxTheme: 'monokai',
    });
    const after = await functionToken.evaluate((el) => getComputedStyle(el).color);
    expect(after).not.toBe(before);
    expect(after).toBe('rgb(166, 226, 46)');
    await expect(quick).toHaveValue('monokai');
  });

  test('Ajustes ofrece el selector con vista previa y aplica GitHub claro/oscuro, Monokai y One Dark', async ({
    page,
  }) => {
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();

    const select = page.getByLabel('Tema del resaltado de sintaxis');
    await expect(select).toHaveValue('follow');
    await expect(page.locator('html')).toHaveAttribute('data-code-theme', 'github-dark');
    const preview = page.locator('.syntax-preview');
    await expect(preview).toBeVisible();
    await expect(preview).toHaveAttribute('data-code-theme', 'github-dark');
    await expect(preview.locator('.tok.keyword', { hasText: /^pub$/ }).first()).toBeVisible();
    await expect(preview.locator('.tok.function', { hasText: /^total$/ }).first()).toBeVisible();
    await expect(preview.locator('.tok.comment', { hasText: 'Suma los importes' }).first()).toBeVisible();

    for (const [value, attr, wire] of [
      ['github-light', 'github-light', 'githubLight'],
      ['monokai', 'monokai', 'monokai'],
      ['one-dark', 'one-dark', 'oneDark'],
      ['github-dark', 'github-dark', 'githubDark'],
      ['follow', 'github-dark', 'follow'],
    ] as const) {
      await select.selectOption(value);
      await expect(page.locator('html')).toHaveAttribute('data-code-theme', attr);
      await expect(preview).toHaveAttribute('data-code-theme', attr);
      await expect.poll(async () => (await calls(page, 'settings.update')).at(-1)?.payload.patch).toEqual({
        syntaxTheme: wire,
      });
    }
  });

  test('al arrancar respeta el tema de sintaxis guardado', async ({ page }) => {
    await openPrReview(page, { ...defaultSettings, syntaxTheme: 'monokai' });
    await page.locator('.review-file', { hasText: 'src/review.rs' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-code-theme', 'monokai');
    const quick = page.locator('.review-diff-head').getByLabel('Tema del resaltado de sintaxis');
    await expect(quick).toHaveValue('monokai');
    const color = await page
      .locator('.review-diff .diff .tok.function', { hasText: /^save$/ })
      .first()
      .evaluate((el) => getComputedStyle(el).color);
    expect(color).toBe('rgb(166, 226, 46)');
  });
});
