# ADR-0016 · Motor de resaltado de sintaxis para diffs y bloques de código

- **Estado**: Aceptado · **Fecha**: 2026-12-19
- **Contexto**: spec [F-33.9](../sdd/02-especificacion-funcional.md) e issue #394.
- **Relacionado**: [ADR-0008](0008-migracion-a-rust-tauri-leptos.md) (la UI es Leptos CSR compilada a WASM y
  `arka-ui` solo depende de `arka-contract`), [ADR-0014](0014-salida-de-los-commands.md).

## Contexto

Hay que colorear código en todos los visores de diff (Revisión, commit, cambios sin commit, historial de archivo,
conflictos y comparar) y en bloques de Markdown del asistente/issues/PR. Criterios:

- Funciona en `wasm32-unknown-unknown` (UI Leptos CSR) sin binarios ni herramientas nativas nuevas.
- Distingue como mínimo palabras clave, tipos, funciones, métodos, variables, parámetros, propiedades, constantes,
  cadenas, números, comentarios, operadores, anotaciones y macros.
- Debe reconocer la primera tanda de lenguajes (Rust, TS/JS, Python, Go, Java, Kotlin, C#, C/C++, PHP, Swift, SQL,
  Shell, HTML, CSS, JSON, YAML, TOML, Markdown y Dockerfile) y caer a texto plano si no lo conoce.
- Mantiene el estado de comentarios y cadenas multilínea dentro de un diff, también cuando un hunk empieza a mitad
  de bloque (mejor esfuerzo documentado).
- Impacto razonable en tamaño del WASM, sin problemas de licencias de gramáticas/temas y sin bloquear la UI con
  diffs grandes.
- Todo se pinta como nodos de texto (nunca HTML interpretado).

## Opciones evaluadas

| Criterio | `syntect` (fancy-regex, sin onig) | `tree-sitter` | Tokenizador propio en Rust |
|---|---|---|---|
| WASM / ubicación | Puede compilar con `fancy-regex`; requiere deserializar *syntax sets* y temas al arrancar | Gramáticas en C/C++: exigen toolchain nativa (`cc`/clang → wasm) o crates precompilados por gramática; muchas integraciones no compilan tal cual a `wasm32-unknown-unknown` en Leptos CSR | Rust puro, sin dependencias nuevas; corre en el mismo WASM y se puede probar en nativo |
| Tamaño | `syntect` + `fancy-regex` + *syntax dumps* comprimidos y temas: cientos de KB a ~1–2 MB adicionales de WASM y coste de carga inicial | Cada gramática añade su parser C + *highlights*; la primera tanda (~20 lenguajes) suma varios MB y código C compilado | Solo el código del lexer: unos pocos KB, sin datos serializados ni gramáticas |
| Precisión | Basada en *scopes* TextMate: buena para keyword/string/type/function/method; no es un AST y depende de la calidad de cada gramática | AST real, muy preciso (función vs método vs campo), pero exige consultas por lenguaje y construir el árbol | Heurístico por línea con listas de palabras clave/tipos por lenguaje y contexto (`.`, `(`, `::`, `@`, `#[`, mayúsculas/constantes, parámetros). Distingue los tokens pedidos con suficiente precisión para revisión de código; no hace análisis semántico |
| Licencias | Las gramáticas y temas incluidos tienen licencias heterogéneas (MIT/BSD/varias de paquetes Sublime): hay que revisar y conservar avisos | Núcleo MIT, pero cada gramática tiene su licencia y hay que auditar la primera tanda | Código propio del repo (GPL-3.0-or-later); las paletas CSS de esta ADR son valores de color propios inspirados en temas conocidos (GitHub Dark/Light, Monokai, One Dark), sin copiar archivos de tema licenciados |
| Diffs grandes | Tokenizar con regex por línea es razonable, pero el arranque y el parseo de cada lenguaje añaden coste y dependencias | Construir el AST de un archivo completo es caro; habría que truncar o limitar | Tokenización lineal por línea; con un límite de líneas se degrada a texto plano y se avisa |
| Compatibilidad con el repo | Añade features y crate al árbol de `arka-ui` (solo permitido si está justificado) | Añade compilación de C y cadenas de build | Cero dependencias nuevas; `arka-ui` sigue dependiendo solo de `arka-contract`/serde |

### Alternativa: resaltado en el backend Rust vía IPC

`arka-infra` podría usar `syntect` o `tree-sitter` y devolver tokens por IPC. Evita el coste WASM, pero obliga a un
round-trip por diff y por bloque Markdown, acopla la UI a un nuevo query y hace más lento el render inicial; los
diferenciadores y los bloques del asistente ya llegan como texto a la UI. Se descarta por latencia/complejidad para
esta entrega.

## Decisión

1. **Tokenizador propio, puro en Rust, dentro de `arka-ui` (`crates/arka-ui/src/syntax.rs`).** Sin dependencias
   nuevas. La lógica (detección de lenguaje, tokenización, estado multilínea, límite de líneas y resolución de tema)
   se prueba en nativo con `cargo test -p arka-ui`.
2. **Detección** por extensión y nombre de archivo (`detect_language`) y por el bloque de código Markdown
   (`Language::from_fence`). El diff deduce el archivo de `+++ b/…` o `diff --git a/… b/…` (`diff_language`). Si no
   se reconoce, `PlainText`.
3. **Tokens con clase semántica propia** (`TokenKind`): keywords, tipos, funciones, métodos, variables, parámetros,
   propiedades, constantes, cadenas, números, comentarios, operadores, anotaciones y macros. Cada clase tiene su
   variable CSS `--syn-*` y los temas la redefinen en `styles.css`:
   - **GitHub Dark**, **GitHub Light**, **Monokai** y **One Dark** (paletas propias con contraste AA sobre
     `--bg-*` y sobre los fondos de línea añadida/borrada del tema).
   - Por defecto «Seguir el tema de la app»: `Theme::Dark` → GitHub Dark y `Theme::Light` → GitHub Light. La elección
     se guarda en `AppSettingsDto.syntaxTheme` (`SyntaxTheme`) y se aplica con `data-code-theme` en `<html>`, de modo
     que los `<pre>` y líneas de diff heredan las variables.
4. **Estado multilínea y heuristic del inicio de hunk**:
   - El estado (`LexState`) guarda el comentario de bloque abierto y la cadena multilínea abierta (Python `"""`/`'''`,
     JS/TS/backticks, Kotlin/Swift `"""`, Go backticks, SQL comillas simples, comentarios `/* */`, `<!-- -->`).
   - Dentro de un diff el estado se conserva entre líneas de contexto/añadidas/borradas y entre hunks.
   - **Mejor esfuerzo**: si un hunk empieza con estado vacío y una línea contiene un cierre (`*/`, `-->`, `"""`,
     `'''`, backtick) antes de cualquier apertura, se pinta como comentario/cadena hasta ese cierre. Es una
     heurística y no reconstruye el archivo completo fuera del diff; se documenta en F-33.9.
5. **Diffs grandes**: si un diff supera `MAX_HIGHLIGHT_LINES` (1500 líneas), no se tokeniza y se muestra el texto
   plano con un aviso (`syntax.limit_notice`). Los bloques de código grandes también caen a texto plano. Así el
   render no bloquea la UI aunque el diff sea enorme.
6. **Seguridad**: los tokens se pintan como nodos de texto de Leptos (`{text}`), nunca con `inner_html`; `<script>`
   o etiquetas en el código quedan visibles como texto.
7. **Aplicación**: `DiffView` (commit, cambios sin commit, comparar, reflog, historial de archivo, visor de stage),
   la vista Revisión, el editor de conflictos y los bloques de código de Markdown (asistente e issues/PR). El
   selector de tema vive en Ajustes → General → Apariencia con vista previa y como acceso rápido en el visor de diff
   y en Revisión.

## Consecuencias

- (+) Cero dependencias nuevas y tamaño WASM prácticamente sin cambios.
- (+) Tests deterministas de detección/tokenización/temas en nativo y en WASM; sin toolchain C.
- (+) Fácil añadir lenguajes: listas de palabras clave y reglas en `syntax.rs`.
- (−) La tokenización es heurística, no semántica: un identificador con nombre ambiguo puede clasificarse como
  variable/tipo/propiedad de forma aproximada en casos límite (p. ej. macros de otro lenguaje o tipos en minúscula).
- (−) El estado multilínea al inicio de un hunk es mejor esfuerzo; si el fragmento empieza dentro de un bloque sin
  marcador de cierre visible en la primera línea, esa línea puede quedar como texto normal hasta que aparezca el
  cierre.
- (−) Los temas son paletas propias de CSS, no ficheros de tema externos; si en el futuro se quieren importar temas
  de terceros habrá que revisar sus licencias y añadir un formato de tema.

## Alternativas consideradas

- **`syntect` con `fancy-regex` en la UI**: descartado por peso (crate + syntax sets + temas) y licencias
  heterogéneas de gramáticas/temas; tampoco distingue mejor método/función que las reglas contextuales para esta
  primera tanda.
- **`tree-sitter`**: descartado por la compilación de gramáticas en C/C++ hacia WASM, tamaño de la primera tanda y
  coste de AST en diffs grandes.
- **`syntect`/`tree-sitter` en `arka-infra` vía IPC**: descartado por latencia, nuevos mensajes de contrato y
  duplicación de estado; la UI ya tiene el texto del diff.
- **Resaltado solo con expresiones regulares globales**: demasiado frágil para comentarios/cadenas multilínea y no
  separa función/método/constante con el mismo lexer por línea.
