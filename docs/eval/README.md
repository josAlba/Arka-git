# Banco de evaluación · contexto para asistentes (F-21.23 / F-21.32)

El banco mide si `repo_map` + `get_context` reducen **tokens de entrada**, **tiempo hasta la
evidencia** y **lecturas de archivo** sin perder la evidencia necesaria. Es el mismo conjunto
de 10 tareas para la medición local (#153) y para CI (#168).

## Tareas

`casos-contexto.json` contiene E01–E10: tres de implementación, dos de revisión, tres de
diagnóstico y dos de explicación, sobre Arka-git y un repositorio ajeno. Cada caso declara la
evidencia esperada (por ejemplo `worktrees.rs`, `redaction.rs`, `adr`, `mcp`).

## Protocolo reproducible

1. Fija la revisión (`git rev-parse HEAD`), el cliente MCP y su versión.
2. Usa `temperature = 0`, semilla fija y el mismo presupuesto (`budget_bytes`) por cliente.
3. Ejecuta cada tarea dos veces:
   - **baseline**: sin Arka/MCP, el asistente investiga leyendo archivos.
   - **contexto**: con Arka abierta y MCP activo; una llamada a `repo_map` y otra a
     `get_context` como máximo antes de responder.
4. Registra tokens de entrada, tiempo hasta citar la evidencia y número de lecturas.
5. Marca como `medido` lo que expone el cliente y como `estimado` lo que se deriva
   (`bytes / 4`). Nunca presentes una estimación como medida.
6. Criterio de éxito: mediana de tokens y tiempo ≥ 30 % menor **y** evidencia preservada.
   Si no se cumple, se revisa el ranking antes de anunciar nada.

## Modo seco (CI, sin claves)

```bash
./scripts/eval-context.sh
```

Hace `cargo run -p arka-core --example context_eval -- --json`, imprime el resultado por caso
y la mediana, y termina con código ≠ 0 si el banco no pasa. No llama a ningún proveedor.

## Modo local medido

El modo local reutiliza `casos-contexto.json` y el mismo cliente real. Guarda los resultados
en un JSON con la misma forma que `ContextEvalReportDto` (incluye `mode: "measured"` y la
revisión/SHA usados). No se envía telemetría: todo queda en la máquina del usuario.
