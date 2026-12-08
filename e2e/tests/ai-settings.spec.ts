import { expect, test, type Page } from '@playwright/test';

import { gotoProjects } from '../helpers/app';
import { fixtures } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> | undefined };

const provider = (kind: string, label: string, configured: boolean, model: string | null) => ({
  kind,
  label,
  recommended: kind === 'openrouter',
  defaultModel: 'default/model',
  keyUrl: `https://${kind}.example/keys`,
  keyPrefix: kind === 'openrouter' ? 'sk-or-' : kind === 'anthropic' ? 'sk-ant-' : 'sk-',
  description: `Descripción de ${label}`,
  configured,
  model,
});

/** OpenRouter activo con `openrouter/free` y OpenAI con clave pero inactivo. */
const aiSettings = () => ({
  activeProvider: 'openrouter',
  providers: [
    provider('openrouter', 'OpenRouter', true, 'openrouter/free'),
    provider('anthropic', 'Anthropic (Claude)', false, null),
    provider('openai', 'OpenAI', true, 'gpt-5'),
  ],
  language: 'es',
  conventionalCommits: true,
});

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls.filter(
        (c) => c.type === t,
      ),
    type,
  );
}

async function gotoAiSettings(page: Page) {
  await gotoProjects(page, { fixtures: { ...fixtures, aiSettings: aiSettings() } });
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await page.getByRole('button', { name: 'Inteligencia artificial' }).click();
}

/** F-12.1: un proveedor ya configurado se puede editar, activar y desconectar desde Ajustes → IA. */
test.describe('F-12.1 E2E · editar proveedores de IA configurados', () => {
  test('Editar cambia el modelo sin volver a pedir la clave', async ({ page }) => {
    await gotoAiSettings(page);
    await page.getByRole('button', { name: 'Editar OpenRouter' }).click();

    const wizard = page.getByRole('dialog', { name: 'Conectar un asistente de IA' });
    await expect(wizard).toBeVisible();
    // empieza en la clave del proveedor editado, con la clave guardada: «Siguiente» la conserva
    await expect(wizard.locator('input[type=password]')).toHaveValue('');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    const model = wizard.locator('input.input.mono').first();
    await expect(model).toHaveValue('openrouter/free');
    await model.fill('anthropic/claude-opus-5.5');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard).toContainText('42');
    await wizard.getByRole('button', { name: 'Terminar' }).click();
    await expect(wizard).toBeHidden();

    const configure = await calls(page, 'assistant.configure');
    expect(configure.length).toBeGreaterThan(0);
    // nunca se reenvía una clave: se mantiene la del llavero
    expect(configure.every((c) => c.payload?.apiKey == null)).toBe(true);
    expect(configure.at(-1)?.payload).toMatchObject({
      kind: 'openrouter',
      model: 'anthropic/claude-opus-5.5',
      activate: true,
    });
    await expect(page.locator('.provider-card').first()).toContainText(
      'Modelo: anthropic/claude-opus-5.5',
    );
  });

  test('Activar otro proveedor configurado y quitar una clave con confirmación', async ({ page }) => {
    await gotoAiSettings(page);
    const openai = page.locator('.provider-card', { hasText: 'OpenAI' });
    await openai.getByRole('button', { name: 'Activar' }).click();
    await expect(openai).toContainText('Activo');
    expect((await calls(page, 'assistant.configure')).at(-1)?.payload).toMatchObject({
      kind: 'openai',
      model: 'gpt-5',
      activate: true,
    });

    const openrouter = page.locator('.provider-card', { hasText: 'OpenRouter' });
    await openrouter.getByRole('button', { name: 'Quitar clave' }).click();
    const confirm = page.getByRole('dialog', { name: 'Quitar la clave API' });
    await expect(confirm).toContainText('OpenRouter');
    // cancelar no borra nada
    await confirm.getByRole('button', { name: 'Cancelar' }).click();
    await expect(confirm).toBeHidden();
    expect(await calls(page, 'assistant.removeKey')).toHaveLength(0);

    await openrouter.getByRole('button', { name: 'Quitar clave' }).click();
    await page
      .getByRole('dialog', { name: 'Quitar la clave API' })
      .getByRole('button', { name: 'Quitar clave' })
      .click();
    await expect(openrouter).toContainText('Sin configurar');
    expect((await calls(page, 'assistant.removeKey'))[0]?.payload).toEqual({ kind: 'openrouter' });
  });
});
