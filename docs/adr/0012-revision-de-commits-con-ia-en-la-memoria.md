# ADR-0012 · Revisión de commits con IA en la memoria del repositorio

- **Estado**: Aceptado · **Fecha**: 2026-12-10
- **Contexto**: spec [F-21.33](../sdd/02-especificacion-funcional.md#f-2133-revisión-de-commits-con-ia-en-la-memoria).
- **Relacionado**: [ADR-0004](0004-ia-multi-proveedor.md) (IA multi-proveedor),
  [ADR-0009](0009-indice-de-contexto-sqlite-y-mcp.md) (índice SQLite y MCP).

## Contexto

La memoria (F-21) responde «dónde» y «quién usa qué» a partir del código, pero el «por qué» depende de que alguien lo
haya escrito en un commit o en un ADR. La mayoría de los commits no lo explican. Lo que se quiere es que la IA lea cada
commit o merge y deje una nota con la intención, las decisiones y los riesgos, que después consuman el bundle, MCP y
el chat.

Las restricciones son: cada nota cuesta tokens y saca código del equipo, un repositorio puede tener miles de commits y
el núcleo no puede hacer E/S.

## Decisión

1. **Nota estructurada por commit, siempre `INFERRED`.** La IA responde en JSON (`summary`, `intent`, `decisions[]`,
   `risks[]`). El dominio interpreta la respuesta de forma tolerante (admite bloques ``` y texto alrededor), recorta
   longitudes y rechaza una respuesta sin `summary`. Nunca se inventa una nota.
2. **Lógica pura en `arka-core::memory::domain::commit_review`.** Selección de commits (automática por fecha de
   activación y manual por rama principal y primer padre), cuota diaria, filtrado del diff con la deny-list,
   redacción, recorte por bytes, prompt, interpretación y estimación de coste. Todo con tests y sin E/S.
3. **Puertos nuevos y segregados.** `CommitLog` (git: rama principal, commits por primer padre, diff de un commit) y
   `CommitNoteStore` (persistencia y ajustes). La IA se llama con el `Completion` de `assistant`, como ya hace la
   revisión de código (F-33/F-41), así que se respetan el proveedor, el modelo, el llavero y el idioma activos.
4. **Las notas viven en el `index.sqlite` del repositorio** (esquema v3: tablas `commit_notes` y `commit_review_meta`).
   Se borran con la memoria y nunca se mezclan entre repositorios.
5. **Trabajo en segundo plano en `arka-infra`** (`CommitReviewWorker`): una cola por repositorio, cancelable y con
   progreso. Se dispara cuando el indexador detecta un cambio de HEAD (revisión automática) y con el comando
   `memory.reviewCommits` (revisión manual).
6. **Coste acotado por diseño.** Diff de 24 000 bytes como máximo; modo resumen (estadística y archivos) para commits
   de más de 200 000 bytes o 300 archivos; ninguna llamada para commits vacíos; tope diario de 30 en automático; la
   revisión manual tiene un máximo de 500 y se confirma con una estimación previa.

## Consecuencias

- (+) El «por qué» existe aunque el autor no lo escribiera, con cita al commit y confianza explícita.
- (+) Reutiliza el proveedor de IA, la política de secretos y el almacén por repositorio; no hay servicios nuevos.
- (+) Sin IA configurada, o con la opción desactivada, la memoria funciona exactamente igual que antes.
- (−) Las notas son interpretaciones: pueden equivocarse. Por eso se marcan `INFERRED` y nunca `documented`.
- (−) Hay coste en tokens. Se limita con el tope diario y la confirmación previa, pero no desaparece.
- (−) El diff sale hacia el proveedor (redactado). Por eso es opt-in por repositorio.

## Alternativas consideradas

- **Revisar todo el historial automáticamente**: inviable en repositorios grandes por coste y tiempo.
- **Revisar todas las ramas**: duplica el trabajo (los commits de una rama vuelven a aparecer en el merge) y mete ruido
  de ramas abandonadas. El primer padre de la rama principal da una unidad por cambio integrado.
- **Guardar las notas en un JSON aparte**: se pierde el borrado conjunto con la memoria y la consulta desde el bundle.
- **Embeddings de los diffs**: se descartan por las mismas razones que en ADR-0009 (coste, determinismo, privacidad).
