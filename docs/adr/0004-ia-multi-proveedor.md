# ADR-0004 · IA multi-proveedor con OpenRouter como ciudadano de primera

- **Estado**: Aceptado (desde [ADR-0008](0008-migracion-a-rust-tauri-leptos.md) los adaptadores usan HTTP directo con `reqwest`) · **Fecha**: 2026-11-29

## Decisión
Un único puerto `AiCompletionPort`. Adaptadores:
- **OpenRouter** (obligatorio): SDK `openai` con `baseURL` de OpenRouter — da acceso a cientos de modelos con una clave.
- **Anthropic**: SDK oficial `@anthropic-ai/sdk`, modelo por defecto `claude-opus-5-5`, streaming y thinking adaptativo.
- **OpenAI**: SDK `openai`.
Las llamadas se hacen **solo desde el proceso main**; las claves se cifran con `safeStorage`.

## Consecuencias
- (+) OCP: añadir un proveedor = nuevo adaptador + contract test.
- (+) El usuario elige coste/calidad sin cambiar de app.
- (−) Diferencias de capacidades entre modelos: los prompts piden formato de salida simple y se post-procesa en dominio.
