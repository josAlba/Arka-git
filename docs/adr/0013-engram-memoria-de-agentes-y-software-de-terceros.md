# ADR-0013 · Engram como memoria de agentes y software de terceros

- **Estado**: Aceptado · **Fecha**: 2026-12-16
- **Contexto**: specs [F-43](../sdd/02-especificacion-funcional.md#f-43--software-de-terceros--p1) y
  [F-44](../sdd/02-especificacion-funcional.md#f-44--memoria-de-agentes-con-engram--p1).
- **Relacionado**: [ADR-0009](0009-indice-de-contexto-sqlite-y-mcp.md) (índice SQLite y MCP),
  [ADR-0005](0005-gh-cli-para-github.md) (`gh` CLI).

## Contexto

[Engram](https://github.com/Gentleman-Programming/engram) guarda lo que aprenden los agentes de IA (decisiones, bugs,
descubrimientos) entre sesiones. Queremos: ver esa memoria desde Arka, que los agentes que ya usan el MCP de Arka la
tengan sin configurar Engram aparte, y que el usuario sepa qué herramientas externas (`git`, `gh`, `engram`) tiene y
cómo instalar las que faltan. Restricciones: el núcleo no hace E/S, nunca se usa un shell y Arka no debe acoplarse al
esquema SQLite de Engram.

## Decisión

1. **Vista de solo lectura por la API HTTP local de Engram** (`127.0.0.1:7437`, `ENGRAM_PORT`, `ENGRAM_HTTP_URL`):
   `/health`, `/project/current?cwd=`, `/observations/recent` y `/search`. Puerto `EngramGateway` en el contexto nuevo
   `agent_memory` de `arka-core`; adaptador `EngramHttp` en `arka-infra`. Si el servicio no responde y Engram está
   instalado, «Iniciar Engram» ejecuta `engram run -d` (el demonio oficial). `/project/current` (que lleva la ruta del
   repositorio) solo se pide a un Engram local; con uno remoto el proyecto es el nombre de la carpeta.
2. **Puente MCP por stdio, un proceso por petición.** El MCP de Arka añade a `tools/list` las herramientas `mem_*` de
   `engram mcp --tools=agent` (mismos nombres y esquemas, con un argumento opcional `repo`) y reenvía `tools/call`:
   lanza `engram mcp` con el repositorio como directorio de trabajo, escribe `initialize` + la llamada en stdin y lee
   las respuestas al cerrar stdin. Así Engram resuelve el proyecto como si lo usara el agente directamente. El catálogo
   se cachea 5 minutos (30 s tras un fallo). Las `instructions` del MCP piden guardar descubrimientos con `mem_save`.
3. **Software de terceros como catálogo de dominio.** `system::domain::third_party` define herramientas, métodos de
   instalación por sistema operativo (programa + argumentos) y el parseo de versiones. Un método es automático solo si
   su instalador existe y no requiere `sudo`; los privilegiados solo se muestran. La sonda (`SystemToolProbe`) busca
   en `PATH`, en las ubicaciones habituales y en carpetas de usuario (`~/go/bin`, `~/.local/bin`, `~/.cargo/bin`).

## Consecuencias

- (+) Un cliente MCP configurado con Arka obtiene la memoria de Engram sin más configuración.
- (+) Sin Engram nada cambia: `tools/list` es el mismo y la vista explica cómo instalarlo.
- (+) Sin acoplamiento al SQLite de Engram ni procesos residentes propios: el demonio es el de Engram.
- (−) Cada llamada `mem_*` arranca un proceso (decenas de ms); aceptable frente a mantener un hijo vivo por cliente.
- (−) La vista depende del servicio HTTP de Engram; si no está en marcha hay que iniciarlo.
