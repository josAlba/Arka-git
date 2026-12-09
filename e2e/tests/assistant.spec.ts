import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { fixtures } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> | undefined };

/** OpenRouter activo: el asistente está listo para responder. */
const aiReady = {
  activeProvider: 'openrouter',
  providers: [
    {
      kind: 'openrouter',
      label: 'OpenRouter',
      recommended: true,
      defaultModel: 'openrouter/free',
      keyUrl: 'https://openrouter.example/keys',
      keyPrefix: 'sk-or-',
      description: 'OpenRouter',
      configured: true,
      model: 'openrouter/free',
    },
  ],
  language: 'es',
  conventionalCommits: true,
};

async function calls(page: Page): Promise<E2ECall[]> {
  return page.evaluate(
    () => (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls,
  );
}

async function openAssistant(page: Page, extra: Partial<typeof fixtures> = {}) {
  await gotoProjects(page, { fixtures: { ...fixtures, aiSettings: aiReady, ...extra } });
  await openMainRepo(page);
  await page.keyboard.press('Control+I');
  await expect(page.locator('.assistant-panel')).toBeVisible();
}

test.describe('#224 · indicador vivo mientras el asistente investiga', () => {
  test('muestra el paso actual y el tiempo transcurrido en directo', async ({ page }) => {
    await page.clock.install();
    await openAssistant(page, { agentHold: true });
    await page.locator('.assistant-input').fill('¿Dónde se define el favicon?');
    await page.getByRole('button', { name: 'Investigar' }).click();

    const live = page.locator('.assistant-live');
    await expect(live).toBeVisible();
    await expect(live.locator('.assistant-live-label')).toContainText('Buscando');
    await expect(live.locator('.assistant-live-target')).toHaveText('favicon');
    await expect(live.locator('.assistant-live-steps')).toHaveText('1 paso hecho');
    await expect(live.locator('.assistant-live-clock')).toHaveText(/^\d+ s$/);

    // El reloj avanza: «1 min 13 s».
    await page.clock.fastForward(73_000);
    await expect(live.locator('.assistant-live-clock')).toHaveText(/^1 min 1[3-5] s$/);

    // Detener cancela el stream en curso.
    await live.getByRole('button', { name: 'Detener' }).click();
    expect((await calls(page)).some((c) => c.command === 'cancel_stream')).toBe(true);
  });

  test('desaparece al llegar la respuesta del agente', async ({ page }) => {
    await openAssistant(page);
    await page.locator('.assistant-input').fill('¿Dónde se define el favicon?');
    await page.getByRole('button', { name: 'Investigar' }).click();
    await expect(page.locator('.assistant-msg').last()).toContainText('crates/arka-ui/index.html');
    await expect(page.locator('.assistant-live')).toHaveCount(0);
    const agent = (await calls(page)).find((c) => c.type === 'assistant.agent');
    expect(agent?.command).toBe('dispatch_stream');
  });
});
