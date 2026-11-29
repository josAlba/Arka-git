# 06 · Integración de IA

## Proveedores

| Proveedor | Prioridad | Transporte | Modelo por defecto | Notas |
|-----------|-----------|-----------|--------------------|-------|
| **OpenRouter** | **Imprescindible (P0)** | SDK `openai` con `baseURL=https://openrouter.ai/api/v1` | `anthropic/claude-opus-5.5` (editable) | Lista dinámica de modelos vía `GET /api/v1/models`. Cabeceras `HTTP-Referer` y `X-Title: Arka Git` |
| **Anthropic (Claude)** | P1 | SDK oficial `@anthropic-ai/sdk` | `claude-opus-5-5` | Streaming con `messages.stream()`; `thinking: {type:"adaptive"}`; esfuerzo `low` para commits |
| **OpenAI (GPT)** | P1 | SDK `openai` | configurable | Chat Completions en streaming |

Todos implementan el mismo puerto:

```ts
interface AiCompletionPort {
  readonly kind: AiProviderKind;
  complete(request: CompletionRequest, sink?: StreamSink, signal?: AbortSignal): Promise<Result<CompletionResult>>;
  listModels(): Promise<Result<AiModelInfo[]>>;
  testConnection(): Promise<Result<void>>;
}
```
Los adaptadores se verifican con un **contract test** compartido (`aiCompletionContract(factory)`) usando un
cliente HTTP falso; así cualquier proveedor nuevo (Ollama, Gemini, …) cumple LSP.

## Casos de uso
| Query | Entrada | Salida |
|-------|---------|--------|
| `assistant.generateCommitMessage` | repo, idioma, conventional | `CommitSuggestion` (resumen + cuerpo) |
| `assistant.explainCommit` | repo, hash | Markdown |
| `assistant.generatePullRequest` | repo, base, head | título + cuerpo |
| `assistant.suggestConflictResolution` | ours/theirs/base | bloque propuesto + explicación |

## Prompts
- Viven en `src/core/assistant/domain/prompt-builder.ts`, versionados y con tests de snapshot.
- Sistema: rol de "experto en git que escribe mensajes de commit concisos"; formato de salida estricto (sin vallas de código).
- Diffs grandes: se resume por archivo (`--stat`) y se incluyen los hunks hasta un límite de caracteres; **siempre** se
  informa en el prompt de lo omitido (nunca se trunca en silencio).
- Se excluyen del diff archivos binarios, lockfiles y rutas que coincidan con patrones sensibles (`.env*`, `*.pem`, `id_rsa*`).

## Seguridad y privacidad
- Claves en `SecretStore` (Electron `safeStorage`); el renderer solo sabe `hasApiKey: boolean`.
- Nada se envía a la IA sin acción explícita del usuario; primera vez → aviso de que el diff sale del equipo.
- El usuario siempre revisa y edita la sugerencia antes de aplicarla.
- Refusals / `stop_reason` distinto de fin normal → mensaje claro y sin aplicar nada.

## Configuración (wizard F-12.1)
1. **Proveedor** — tarjetas (OpenRouter recomendado: "un único API key para cientos de modelos").
2. **Clave API** — campo password + enlace a dónde obtenerla; validación de formato básica.
3. **Modelo** — selector con búsqueda (lista dinámica) + campo libre.
4. **Probar** — petición mínima; muestra latencia y éxito/error comprensible (401 → "clave inválida", 429 → "límite de uso").
