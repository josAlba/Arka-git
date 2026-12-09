# 06 · Integración de IA

## Proveedores

| Proveedor | Prioridad | Transporte | Modelo por defecto | Notas |
|-----------|-----------|-----------|--------------------|-------|
| **OpenRouter** | **Imprescindible (P0)** | HTTP (`reqwest`) a `https://openrouter.ai/api/v1`, Chat Completions con SSE | `anthropic/claude-opus-5.5` (editable) | Lista dinámica de modelos vía `GET /models`. Cabeceras `HTTP-Referer` y `X-Title: Arka Git`; `max_tokens` con margen para el razonamiento (×4, mínimo 8000) y `reasoning: {effort}` (`low` para commits, `medium` en el chat) |
| **Anthropic (Claude)** | P1 | HTTP directo a la Messages API (no hay SDK oficial para Rust), SSE | `claude-opus-5-5` | `thinking: {type:"adaptive"}`; esfuerzo `low` para commits; *fallback* de servidor ante rechazos |
| **OpenAI (GPT)** | P1 | HTTP, Chat Completions con SSE | configurable | `max_completion_tokens`: con el mismo margen para el razonamiento (×4, mínimo 8000) solo en modelos razonadores (`o1*`, `o3*`, `o4*`, `gpt-5*`); en el resto (gpt-4o, gpt-4-turbo, gpt-3.5…) el límite pedido tal cual, para no superar su tope de salida (16384 o 4096) |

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
| `assistant.chat` | repo, mensajes, adjuntos | respuesta en streaming |
| `assistant.chatPreview` | repo, texto, adjuntos | caracteres y tokens estimados (≈ caracteres / 4) |
| `assistant.renderPrompt` | repo, plantilla | plantilla con `{{diff}}`, `{{branch}}`, `{{commits}}` resueltos |
| `assistant.prompts` / `savePrompt` / `deletePrompt` | biblioteca editable | prompts guardados (JSON local) |
| `assistant.history` / `historyGet` / `historySave` / `historyDelete` | repo | conversaciones locales (`chat-history.json`) |

### Chat (F-12.7–F-12.10)
- Adjuntos: `staged`, `unstaged`, `commit`, `branch` (`base...head`), `file`, `pullRequest` y `conflicts`.
  `branch` usa `git diff base...head`; `conflicts` lee los archivos sin resolver; `pullRequest` usa `gh` si está disponible y,
  si no, el chat sigue funcionando con una nota en el contexto.
- **Memoria interna (#130):** si el repositorio tiene índice de memoria, el chat añade automáticamente un
  bundle acotado (`get_context`, 12 KB) con extractos citados, consumidores, tests, decisiones y hechos negativos.
  No requiere MCP, token ni servidor: usa el mismo `MemoryService` en proceso. Si no hay índice, el chat sigue
  exactamente igual. La vista previa muestra este adjunto como «Memoria del repositorio».
- **Anillo de contexto:** junto al botón Enviar se muestra un círculo con el porcentaje estimado de la ventana
  del modelo usado (conversación + borrador + adjuntos + memoria). El tooltip indica tokens usados/límite; amarillo
  a partir del 70 % y rojo a partir del 90 %. La ventana se estima por familia de modelo si el proveedor no la expone.
- La vista previa resuelve exactamente los mismos adjuntos que el envío (`chatPreview`), sin llamar al modelo.
- La biblioteca de prompts vive en `chat-prompts.json` con tres prompts de serie editables; el historial en
  `chat-history.json`, con título automático del primer mensaje del usuario. Nunca se persisten claves.
- F-12.9: los bloques ```bash ofrecen revisión y confirmación explícita; fetch/pull/push/checkout/stash se ejecutan solo
  tras confirmar y merge/rebase/reset abren su wizard. Los bloques ```commit y ```pr ofrecen «Usar como mensaje».
  Los comandos que no tienen una equivalencia segura exacta se muestran para copiar; nunca se ejecutan directamente.

## Prompts
- Viven en `crates/arka-core/src/assistant/domain` (`PromptBuilder`), con tests.
- Sistema: rol de "experto en git que escribe mensajes de commit concisos"; formato de salida estricto (sin vallas de código).
- Diffs grandes: se resume por archivo (`--stat`) y se incluyen los hunks hasta un límite de caracteres; **siempre** se
  informa en el prompt de lo omitido (nunca se trunca en silencio).
- Se excluyen del diff archivos binarios, lockfiles y rutas que coincidan con patrones sensibles (`.env*`, `*.pem`, `id_rsa*`).

## Seguridad y privacidad
- Claves en `SecretStore` (llavero del sistema vía `keyring`); la UI solo sabe `configured: bool`.
- Nada se envía a la IA sin acción explícita del usuario; primera vez → aviso de que el diff sale del equipo.
- El usuario siempre revisa y edita la sugerencia antes de aplicarla.
- Refusals / `stop_reason` distinto de fin normal → mensaje claro y sin aplicar nada.

## Configuración (wizard F-12.1)
1. **Proveedor** — tarjetas (OpenRouter recomendado: "un único API key para cientos de modelos").
2. **Clave API** — campo password + enlace a dónde obtenerla; validación de formato básica.
3. **Modelo** — selector con búsqueda (lista dinámica) + campo libre.
4. **Probar** — petición mínima; muestra latencia y éxito/error comprensible (401 → "clave inválida", 429 → "límite de uso").
   Los modelos razonadores (p. ej. `openrouter/free`) pueden gastar el ping entero razonando: `ai.truncated`
   (`finish_reason: "length"` sin texto) y `ai.reasoning-only` cuentan como conexión correcta en la prueba; en el resto
   de usos son errores. El razonamiento (`reasoning`, `reasoning_content`, `reasoning_details`) nunca se emite como texto.

En Ajustes → IA cada proveedor configurado se **edita** (la tarjeta o «Editar» abren el wizard en el paso Clave con
ese proveedor; dejar la clave vacía conserva la guardada), se **activa** («Activar») o se **desconecta** («Quitar
clave», con confirmación: `assistant.removeKey` borra la clave del llavero y, si era el activo, activa otro configurado).

### Agente interno de solo lectura y modo Plan (F-22.1/F-22.2)
- `assistant.agent` ejecuta un bucle acotado de herramientas en proceso: `repo_map`, `search`, `context`,
  `read_file`, `git` y `history`. No usa MCP, no escribe archivos y no ejecuta comandos.
- El proveedor responde con un protocolo JSON interno (`tool`/`args` o `final`), validado y tolerante a errores.
- Cada paso produce una traza con resumen, citas y confianza; el presupuesto y el número de pasos son acotados.
- En modo **Plan**, el resultado es Markdown con evidencia, archivos, pasos, tests, riesgos y criterios. Si no hubo
  ninguna revisión real, se devuelve un error explícito en vez de un plan inventado.
- El plan se descarga con `shell.saveMarkdown` y el diálogo nativo (`dialog:allow-save`).
