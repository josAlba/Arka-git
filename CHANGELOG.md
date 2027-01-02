# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [SemVer](https://semver.org/lang/es/).

## [Unreleased]

### Corregido

- **Hooks** (F-29.1): la vista ya no dice «Aún no hay hooks» cuando no puede leer la carpeta. Explica si
  `core.hooksPath` apunta a una carpeta que no existe, si los archivos no tienen nombre de hook o si git ignora los de
  `.git/hooks`, y se recarga al cambiar de rama o volver a la ventana.

## [0.24.1] - 2027-01-01

### Corregido

- **Engram** (F-44.1): un proyecto sin memoria guardada se muestra como una lista vacía en vez de un error 404.
- **Errores**: la causa ya no muestra el JSON de la respuesta (sigue en «Detalle técnico») ni se sale de su tarjeta.

## [0.24.0] - 2026-12-27

### Añadido

- **Buscador en el selector de worktrees** (F-16.1): filtra por rama o carpeta, resalta la coincidencia y se maneja
  con el teclado (`↑`/`↓`, `Enter` y `Escape`).
- **Revisión a pantalla completa** (F-03, F-04): un botón junto a «Abrir en herramienta externa» abre el diff en un
  modal grande con todos los archivos modificados a la derecha. Permite marcar archivos como vistos y, en «Cambios
  pendientes», preparar, descartar y hacer commit sin salir. También está en la vista Cambios.

### Corregido

- **Modo cristal**: el panel de cambios y el detalle del commit ya no dejan ver el historial a través cuando se
  superponen a él (asistente abierto o ventana estrecha).
- **Diff**: el fondo de las líneas añadidas y borradas llega hasta el final al desplazar en horizontal, y el contador
  de archivos del visor ya no se parte en varias líneas.

## [0.23.1] - 2026-12-20

### Corregido

- **Interfaz** (#438): la paleta ya no se desplaza en horizontal y clonar o editar un commit no duplica el foco. El
  buscador de ramas se integra en la barra lateral. En el asistente se alinean modelo y memoria, el historial tiene
  fondo opaco y los paneles de la ventana quedan separados.
- **Historia se abre aunque el repositorio aún no tenga índice**, respeta la selección manual y mantiene las esquinas
  al desplazar la columna.
- El selector de worktrees muestra rama, ruta y acciones, con animación compatible con movimiento reducido.

## [0.23.0] - 2026-12-20

### Añadido

- **Rediseño de herramientas, ajustes y panel de commit** (#432): comparar permite elegir referencias y muestra los
  commits exclusivos de cada lado; Revisión incorpora un selector de commits e historial local agrupado por PR; Notas
  permite seleccionar commits. Nuevo **modo cristal** con opacidad regulable, efectos de escritura configurables en el
  asistente y recuerdo de la última carpeta de clonado.
- **Asistente conversacional con panel de hallazgos y «Explicar con IA» integrado** (F-12, F-12.3, F-12.7,
  F-12.10, #392): «Explicar con IA» abre el asistente, adjunta el commit y envía sola una petición legible; el chat
  admite preguntas de seguimiento. El prompt pide hallazgos estructurados validados (bugs, posibles fallos, puntos
  fuertes y sugerencias) que se pintan en una columna derecha con icono, color y contador, ocultando categorías
  vacías y sin enseñar JSON crudo; se puede cerrar, expandir, redimensionar (ancho recordado) y se pliega en
  paneles estrechos. El Markdown admite tablas, separadores `---` y `<br>`. El compositor es una caja redondeada
  con adjuntar, selector de proveedor/modelo con capacidades (visión), contexto con antigüedad, anillo de uso,
  enviar/parar y ayuda de `@`/`/`. Cada respuesta tiene copiar, rebobinar, rehacer, modelo, tokens estimados y
  coste orientativo. La ventana aparte añade una columna izquierda de conversaciones agrupadas por fecha, con
  renombrar, archivar y borrar con confirmación, archivadas con contador y pantalla completa; nuevos commands
  `assistant.historyRename` y `assistant.historyArchive`.
- **Resaltado de sintaxis con temas** (F-33.9, #394): tokenizador propio en Rust puro (ADR-0016) con detección por
  extensión y nombre de archivo para 20 lenguajes (Rust, TS/JS, Python, Go, Java, Kotlin, C#, C/C++, PHP, Swift, SQL,
  Shell, HTML, CSS, JSON, YAML, TOML, Markdown y Dockerfile) y palabras clave, tipos, funciones, métodos, variables,
  parámetros, propiedades, constantes, cadenas, números, comentarios, operadores, anotaciones y macros. Temas GitHub
  claro, GitHub oscuro, Monokai y One Dark como tokens CSS con contraste AA, «Seguir el tema de la app» por defecto,
  selector con vista previa en Ajustes y acceso rápido en el visor de diff y en Revisión, elección persistida. Se
  aplica a Revisión, diffs de commit/cambios sin commit/comparar/reflog/historial de archivo, conflictos y bloques de
  código Markdown; los diffs de más de 1500 líneas caen a texto plano con aviso y el código nunca se interpreta como
  HTML.
- **Historial de archivo en el área central** (F-11, #372): línea de vida con un punto por commit (los muy próximos se
  agrupan con contador), eje temporal proporcional de meses y años, lista paginada con renombrados «Renombrado
  desde…» y diff del commit seleccionado con `DiffView` (unificado/dividido y binarios). La selección se sincroniza
  entre lista, línea de vida y teclado (`←`/`→`, `[`/`]`, `Inicio`/`Fin`, `Esc`), que anuncia el commit en un
  `listbox`. Se abre desde el visor de archivo, el diff de Cambios, el menú contextual del árbol, la paleta
  («Historial de …») y el panel lateral F-11.
- **Ramas: selección múltiple y borrado en lote** (F-05, #407): casillas o Ctrl/Cmd+clic y Mayús+clic en la
  barra lateral, selección de una carpeta completa, menú contextual «Eliminar todas las ramas de la carpeta» y
  wizard con resumen (rama actual y ramas en worktrees omitidas con aviso, no fusionadas y commits sin subir) y
  opción explícita de forzado; el resumen muestra el tip de cada rama y el resultado se informa por rama sin
  abortar las demás. El borrado en lote queda registrado y «Deshacer» intenta recrear todas las ramas borradas en
  su hash anterior, informando por rama si alguna falla.
- **Herramientas → Engram** (F-44.1): explora la memoria de los agentes de IA del proyecto (búsqueda, «Este proyecto /
  Todos los proyectos» y detalle con Qué / Por qué / Dónde / Aprendido). Si Engram está parado, se puede iniciar.
- **Memoria de Engram en el MCP de Arka** (F-44.2): con Engram instalado, el MCP expone sus herramientas `mem_*` y pide
  al agente guardar lo que descubra; no hace falta configurar Engram aparte.
- **Ajustes → Software de terceros** (F-43): estado y versión de `git`, `gh` y `engram`, comandos de instalación por
  sistema y botón «Instalar» (con confirmación) cuando el instalador está disponible y no necesita privilegios.
- **Actualizaciones automáticas activadas** (F-34, #56): la compilación incluye la clave pública del updater, así que
  las releases publican `latest.json` y sus firmas. A partir de esta versión, Arka Git avisa al arrancar si hay una
  versión nueva y la instala desde Ajustes → General. Las versiones anteriores se actualizan a mano una última vez.

### Corregido

Auditoría de arquitectura y bugs de 2026-12-17 (`docs/audits/2026-12-17-auditoria-ddd-cqrs-solid.md`):

- **Descartar, preparar y marcar como resuelto usan rutas literales** (#412). Antes, descartar un archivo llamado `*.log`
  borraba también `a.log` y `b.log`, y `[x]` afectaba a `x`.
- La interfaz ya no se queda bloqueada al cambiar de pestaña mientras termina un fetch u otra operación (#412).
- Al volver a la ventana ya no se pierden las resoluciones de conflicto sin guardar ni la selección de hunks (#412).
- **Piden confirmación con un resumen** (#412):
  - abortar o saltar una operación en curso (merge, rebase, cherry-pick, `am`);
  - borrar una conversación del asistente, un borrador de revisión o una regla de identidad;
  - compactar la memoria.
- **Robustez de git** (#415):
  - Los comandos ya no se cuelgan si un hook deja procesos en segundo plano.
  - Las rutas con espacios, comillas o saltos de línea se leen bien en conflictos, comparar, historial y vista previa de
    merge.
  - El progreso ya no muestra caracteres rotos.
- **El rebase interactivo** no pisa la rama si esta se movió durante el rebase, y el revert con mensaje, el reword y el
  squash respetan los hooks (#413, #415).
- **El índice de memoria respeta todos los `.gitignore`** (también los anidados, `info/exclude` y `core.excludesFile`) y
  el vigía ya no reacciona a `.git`, `target` ni `node_modules` (#415).
- **Errores que antes se ignoraban:**
  - Un ajuste dañado ya no genera una copia `.corrupt` en cada lectura.
  - Al borrar un worktree en segundo plano no se elimina la carpeta de otro borrado en curso.
  - Si no se puede guardar una cuenta de forja, su token no se queda huérfano en el llavero.
  - Los fallos de «Quitar de recientes» y de la revisión automática de commits ahora se muestran (#415).
- Un reset avisa (`reset.head-moved`) si HEAD cambió desde la vista previa (#414).
- Resolver todos los conflictos con IA se detiene al cancelar (#414).
- La vista Engram ya no envía la ruta del repositorio a un Engram remoto (`ENGRAM_HTTP_URL`): usa el nombre de la
  carpeta como proyecto (F-44.1).

### Seguridad

- **Los tokens de forja solo se exportan para el host del remoto** de cada operación, así que los hooks ya no ven los de
  otras cuentas (#413).
- **Los clientes HTTP de forjas e IA no siguen redirecciones a otro origen,** para que `PRIVATE-TOKEN` y `x-api-key` no
  salgan del servidor (#413).
- **Las rutas SSH remotas rechazan `\`,** porque permitía inyectar comandos con `fish` como shell remoto (#413).
- **La terminal integrada toma el shell de Ajustes,** no de la interfaz. Las capabilities de Tauri se recortan a lo que
  usa la ventana (#413).
- **Archivos abiertos con la aplicación del sistema:** las revisiones se guardan en una carpeta temporal privada y los
  ejecutables se muestran en su carpeta en lugar de abrirse (#413).
- **MCP:** el token solo se acepta en la cabecera `Authorization` y las configuraciones de clientes se escriben de forma
  atómica (#413).
- **Privacidad de la IA:**
  - El asistente ya no guarda la clave en memoria después de configurarla (#413).
  - El chat, el agente y las mejoras ocultan la ruta del home en lo que envían (#414).

### Cambiado

- **Resumen de cambios del commit al estilo GitHub** (#428, F-02.3): líneas añadidas en verde y negrita,
  eliminadas en rojo y negrita y barra decorativa de 5 cuadros verdes, rojos y grises según su proporción;
  el recuento de archivos del panel usa i18n. Las filas del árbol no cambian.
- **La pestaña «Dependencias» se oculta** si el repositorio no tiene submódulos ni usa Git LFS (S13).
- **Rendimiento** (#416):
  - El Historial ya no se recarga entero tras cada operación.
  - Los diffs enormes se cortan en 3000 filas, con un botón «Mostrar todo».
  - Los commits con miles de archivos y el markdown con delimitadores sin cerrar se procesan al instante.
  - La Historia de memoria solo se recarga cuando avanza la revisión.
- **El índice de memoria necesita un repositorio git,** porque lista los archivos con `git ls-files` (#415).
- **Arquitectura:**
  - El [ADR-0014](docs/adr/0014-salida-de-los-commands.md) define qué puede devolver un command (#414).
  - Las refs y rutas se validan con value objects comunes; la validación es algo más estricta y rechaza `..` y espacios
    en refs (#414).
  - Se rompe el ciclo entre los contextos assistant y memory (#414).
  - El contrato IPC se divide en módulos por contexto (#417).
  - Los puertos de mantenimiento y GitHub se separan en lectura y escritura (#417).

## [0.22.0] - 2026-12-16

### Añadido

- **Conflict Wizard** (#405, F-07.6): guía la resolución de conflictos paso a paso, con textos según el glosario e i18n.
- **Borrado de worktrees en segundo plano** (#404, #400): eliminar un worktree ya no bloquea la app y un indicador en el
  footer muestra el progreso.

### Corregido

- El borrado de un worktree se quedaba colgado para siempre y era lento con carpetas pesadas (#400).
- Las tarjetas de lados del Conflict Wizard ya no llevan franja lateral (#285) y los atajos del editor usan el token
  `--font-sm`.

## [0.21.0] - 2026-12-15

### Cambiado

- **Asistente rediseñado** (#392, #401): la ventana independiente y el panel derecho comparten un hilo sin bocadillos,
  con acciones bajo cada respuesta. El historial se abre a la izquierda y las conversaciones abiertas tienen pestañas que
  conservan borradores, adjuntos, modo y plan. Contexto, Investigar y Plan muestran su nombre al pasar el ratón, el anillo
  de contexto indica el porcentaje y el consumo de tokens, y «Pensando» muestra la actividad actual. Los hallazgos se
  agrupan por categoría.
- Los paneles se ajustan al tamaño de la ventana: el área central se mantiene entre las columnas y el pie, la barra de
  Git pasa a dos filas hasta 800 px y el asistente ocupa el ancho disponible hasta 680 px.
- Terminal, Notificaciones y Ajustes comparten un área de clic de 32 × 32 px; la campana se cierra al pulsar fuera o con
  Escape. Remoto y Tags aparecen plegados y la búsqueda los abre cuando hay coincidencias.

### Corregido

- El logo plegado y los iconos de Inicio comparten el mismo eje, y la fila del reflog cabe en 1024 px sin desbordarse.
- El aviso de la barra lateral usa la escala tipográfica del diseño.
- Test de `git_robustez` inestable en Windows: se ejecutan de uno en uno para que un git de otro test no se confunda con
  un proceso vivo en el repositorio.

## [0.20.0] - 2026-12-14

### Añadido

- **Buscador en la barra lateral** (#384) con `/` o `Mod+Shift+B`: ignora acentos, resalta las coincidencias, se maneja
  con flechas y Enter y oculta las secciones vacías.
- **Crear una rama directamente en un worktree nuevo** (#370), con validación de la ruta, espacio libre y opción de
  abrirlo al terminar.
- **Ramas remotas en árbol** por carpetas, plegables (#390).
- **Asistente** (#392, en parte): «Explicar con IA» abre el chat con el commit adjunto, los hallazgos se muestran en una
  columna lateral redimensionable y cada respuesta permite copiar, volver a ese punto o rehacer. El Markdown admite
  tablas, separadores y saltos de línea.
- **Botón «›» para las pestañas de repositorio que no caben** (#396), con la pestaña activa siempre a la vista.
- Búsqueda en Pull Requests, Issues y Remotos SSH, y vista de cuadrícula o lista en Repositorios.

### Cambiado

- **Inicio rediseñado**: historial reciente del último repositorio con acceso a su grafo, rama activa en los favoritos y
  mapa de actividad con celdas cuadradas. Las PR e issues se despliegan con su descripción, revisores y estadísticas, y
  muestran el avatar del proveedor, Gravatar o las iniciales.
- La memoria se consulta desde dentro de cada repositorio.
- La pestaña «Cambios» se oculta si no hay cambios y «GitHub» si falta `gh` (#375).
- Ajustes ocupa todo el ancho, con el contenido limitado a 820 px (#373).

### Corregido

- El icono de IA queda centrado en el botón de la tarjeta de commit (#391).
- Si falla la creación de un worktree, no queda una rama huérfana (#370).
- Test inestable del indexador de memoria.

## [0.19.0] - 2026-12-13

### Añadido

- **Selección múltiple en el grafo** (#367): `Shift`/`Ctrl+clic` y `Shift+↑/↓`, con squash, fixup y drop mediante un
  asistente (resumen, mensaje editable, aviso de force push, progreso con abortar y enlace a conflictos), y
  cherry-pick y revert del conjunto.
- **Arrastrar una rama sobre otra** (#369) para fusionar, hacer rebase (también interactivo), crear un PR o comparar;
  alternativa por teclado en el menú de la rama. Soltar solo abre el asistente, nunca ejecuta nada.
- **Pestañas con estado** y botón «+» con el diálogo «Añadir repositorio» (`Mod+T`), y refresco en segundo plano del
  estado de los repositorios (#361).
- **Stashes visibles y seleccionables en el grafo** (#364) y **diff de un archivo en el área central** del Historial
  (#365).
- **Paleta con chips de filtro** (autor, ruta, rama, hash, mensaje) y «Mostrar en el grafo» (#363).
- Al crear un commit: casillas «Corregir último commit», «Publicar tras el commit» y «Saltar hooks» (#362).
- **Ramas locales en árbol por prefijo** (#382): carpetas plegables (`claude/…`, `feature/…`) con contador y un punto
  del mismo color que la rama en el grafo.

### Cambiado

- **Rediseño visual** (#359): tonos en degradado, iconos de git específicos (#360), panel derecho más limpio (#362),
  diálogos con variantes (#363) e Inicio como píldora.
- **Grafo con codos de radio fijo y carriles compactos** (#374): un cambio de carril ya no cruza el grafo en
  diagonal, los merges se dibujan como anillo y las ramas reutilizan carriles libres.
- La barra lateral se pliega con una ✕ en su cabecera, en lugar del botón redondo del borde (#382).
- Dependencias: rusqlite 0.44, notify 9, walkdir 3, nix 0.32 y sha2 0.11 (#380), y `actions/cache` v6 (#379).

### Corregido

- **Grafo con muchas ramas** (#381): la columna del grafo ya no crece sin límite ni descuadra la tabla; lo que no
  cabe se desplaza en horizontal (trackpad, Shift + rueda o deslizador) y la columna sigue al commit seleccionado.

## [0.18.0] - 2026-12-13

### Añadido

- **Benchmarks reproducibles** (`crates/arka-bench`, `scripts/bench.sh`): miden abrir repo, primera página y scroll
  del grafo, status, detalle de un commit grande, ramas/tags e indexación de memoria (completa e incremental) sobre
  git/git, rust-lang/rust y torvalds/linux, a través de los mismos handlers y adaptadores que usa la app y frente a
  los mismos comandos de `git` como línea base. Resultados y metodología en el README y en `docs/benchmarks/`.
- Capturas del README regeneradas con la UI actual (Playwright en Chromium headless).

### Seguridad

- El asistente ya no envía diffs sensibles sin redactar si se omiten todos los archivos, y redacta claves privadas
  PEM multilínea (#319).
- Las refs se validan ya recortadas (`" -f"` no llega a git como opción) (#322) y el clonado rechaza `.` y `..` como
  carpeta destino (#323).

### Rendimiento

- **Indexar rust-lang/rust pasa de no terminar en más de 12 min a ~35 s**: `resolve_refs` ya no recorre todos los
  nodos por cada candidato de cada referencia.
- **Memoria incremental real**: solo se leen y reparsean los archivos cuya huella cambió, la instantánea se
  actualiza por filas y `.gitignore`/`.arkaignore` se leen una vez por pasada (#324); sin cuellos O(N·E) en mapa,
  contexto y hechos negativos (#325); estado y búsqueda sin bloquear la UI (SQLite en el pool bloqueante, sin N+1)
  (#327).
- Listar tags no toca la red y publicar varios tags usa un solo `git push` (#326).
- Árbol de archivos con agregados precalculados (#333) y streaming del asistente sin re-parseo por fragmento (#335).

### Corregido

- **git con límites de tiempo** por defecto (local 60 s, red 120 s sin salida, operaciones largas 30 min), cancelación
  que mata el grupo de procesos y «Limpiar bloqueo» de `index.lock` huérfano en Salud (#329).
- **Terminal robusta**: escritura sin bloquear, UTF-8 incremental, salida por lotes con control de flujo y cierre que
  mata el grupo del shell (#331).
- Memoria: nodos por worktree sin pisarse (#320), vigía con debounce real y un solo indexado por repo (#330), caché
  de contexto con estado git (#336) y registro corrupto en solo lectura en lugar de cerrar la app (#337).
- `JsonDocumentStore` resistente a corrupción y escrituras concurrentes (#321); cambiar de worktree no recrea el
  asistente (#328); el foco de la ventana ya no reinicia la paginación del Historial (#332); textos que siguen al idioma
  activo (#334); streams IPC liberados siempre (#337) y otros arreglos de auditoría (#338).

## [0.17.0] - 2026-12-11

### Añadido

- **Selector de modelo de IA junto a cada acción** (F-12): un chip «Proveedor · modelo» abre un buscador con pestañas
  por proveedor, insignia «Gratis» e id escrito a mano; cambia el modelo activo sin tocar la clave. Está en Mejoras con
  IA, el asistente, Generar PR, la revisión de historial de Memoria y, en versión compacta, en el formulario de commit,
  Explicar commit, Revisión de código, el editor de conflictos y «Resolver todos con IA». Todos se sincronizan.
- **Progreso del análisis de mejoras** (F-41.3): pasos con iconos (cambio preparado, proveedor razonando o
  respondiendo, mejoras detectadas con el archivo en revisión, estimación de código IA) y consumo estimado de tokens:
  entrada, salida, razonamiento, total, velocidad y tiempo.
- **Ramas desde el menú** (F-02.7): «Cambiar a la rama X» en el menú de un commit y «Cambiar a esta rama» / «Borrar
  rama…» en la barra lateral.
- **Descartar cambios…** en la fila «Cambios sin commit», con confirmación, lista de archivos y comandos; los
  conflictos no se tocan.
- **Tamaño del grafo** (60–160 %) en el menú Columnas, persistido.

### Corregido

- **El análisis de mejoras ya no se queda colgado**: con modelos razonadores el razonamiento se muestra como progreso
  (nunca como texto), se pide esfuerzo bajo y el análisis se corta con un error claro a los 4 min razonando sin
  responder o a los 12 min en total.
- **El panel de detalle del Historial se puede cerrar desde su cabecera**: los «Cambios pendientes» de la fila WIP
  y el detalle de un commit tienen una X («Cerrar el panel de detalle»). Con el asistente abierto ya no deja el grafo
  estrecho sin salida; la selección se conserva y otra fila (o Enter) lo vuelve a abrir.

## [0.16.0] - 2026-12-10

### Añadido

- **La IA revisa los commits y lo guarda en la Memoria** (F-21.33, ADR-0012): por cada commit o merge deja una nota
  con resumen, intención, decisiones técnicas y riesgos. Es automática y opcional por repositorio para los commits
  nuevos, con un tope diario. Además se puede revisar a mano el historial de la rama principal (primer padre, los N
  más recientes sin nota) tras ver una estimación de tokens. El diff se recorta, excluye la deny-list y va redactado.
  `get_context`, `explain`, MCP y el chat usan las notas como hechos `INFERRED` citados con `commit:<sha>`.

### Cambiado

- **Nueva pestaña Memoria** (F-21.4): el grafo animado por carriles se sustituye por dos vistas.
  - **Mapa**: los módulos agrupados por crate; el tamaño indica los símbolos y el color la salud (funciones sin
    tests, riesgos de la IA y aristas ambiguas). Muestra las dependencias entre módulos y, al pulsar uno, su detalle.
  - **Historia**: línea de tiempo de la rama principal con la nota de la IA de cada commit y los módulos que toca.
  - La indexación pasa a una barra de progreso.

### Corregido

- Las ramas de la barra lateral se usan con teclado y tienen un nombre accesible que empieza por el texto visible.
- Al elegir el color de un worktree el foco vuelve a su botón.
- En el grafo, a 1024 px el resumen de la fila de cambios sin commit ya no queda aplastado.
- Los campos numéricos del asistente de revisión de commits tienen la etiqueta asociada.

## [0.15.0] - 2026-12-10

### Añadido

- **Errores que enseñan** (#268): si el Historial, Salud o una tarjeta no pueden cargar, muestran qué falló, la causa
  y la acción sugerida, con «Reintentar» y el detalle técnico plegado; nunca se confunden con un estado vacío. Los
  toasts de error se quedan hasta cerrarlos y todos tienen botón «Cerrar aviso».
- **Paleta de comandos ampliada** (#280): busca ramas, commits y archivos cambiados del worktree activo, además de
  vistas y acciones. Atajos de red (`Mod+Shift+F/L/P` para traer, actualizar y publicar) con las mismas reglas que la
  barra: publicar crea el upstream si falta y sin remoto o upstream se explica con un aviso.
- **Ver antes de hacer en el reset** (#279): el wizard de reset muestra los commits y archivos afectados y el comando
  equivalente antes de confirmar; «Hard» se etiqueta «Descartar cambios y hacer reset».
- **Selector de worktrees en la barra del repositorio** (#281): sustituye a la barra de worktrees; muestra el
  worktree activo y abre un panel con terminal, color, bloqueo, borrado y «Limpiar huérfanos».
- **Borrar todos los worktrees desde Salud** (F-16.8, #300) con la fase y el tiempo de cada borrado (#298).
- **Inicio como herramienta** (#275): sección «Continuar» con los últimos repositorios y lo que tienen pendiente,
  estadísticas en una fila y un primer arranque con Abrir, Clonar y Escanear.
- **Menú contextual propio** en el grafo y en la fila de cambios sin commit (#287), y autocompletado de ramas en
  «Revisar» (#293).

### Cambiado

- **Un solo sistema de diseño** (#273, #274, #276, #285): todas las vistas y secciones de Ajustes empiezan con la
  misma cabecera (`ViewHeader`) y un solo «Recargar»; colores semánticos únicos (sin paleta paralela en Inicio),
  contraste AA en los dos temas, escala tipográfica con tokens (mínimo 11 px) y estados marcados con borde o tinte en
  lugar de franjas laterales. Las acciones de IA comparten el mismo botón.
- **Un estado por entidad** (#278): submódulos, memoria, hooks e identidad muestran un único chip coherente; los
  contadores a cero se ocultan y GitHub sin sesión muestra solo cómo conectarse.
- **Glosario de verbos git** (#283): la interfaz en español usa Traer (fetch), Actualizar (pull), Publicar (push),
  Cambiar a, Fusionar y «asistente paso a paso»; «Recargar» vuelve a leer una vista. El comando literal solo aparece
  en la vista previa. Los recuentos concuerdan en singular y plural (#271).
- **Barras más ligeras** (#281): vistas principales Historial · Cambios · GitHub · Salud y el resto en
  «Herramientas»; barra de herramientas agrupada (Deshacer · Sincronizar · Rama · Stash · Integrar · Paneles) y cada
  remoto una sola vez en la barra lateral.
- **Ajustes agrupados** (#286): General se divide en Apariencia, Herramientas, Comportamiento y Privacidad; los
  interruptores son `switch` accesibles y el tema es un control segmentado.
- **Historial con paneles abiertos** (#269): con el asistente abierto el detalle del commit pasa a un cajón; el
  mensaje conserva al menos 240 px ocultando primero autor, hash y fecha, y las ramas van en chips por debajo de
  1366 px.
- **Un único formulario de commit** (`CommitForm`, #277) en Cambios y en el panel del Historial; en ventanas bajas la
  lista de archivos y el formulario tienen scroll propio y no se tapan.
- Tarjetas de Repositorios con acciones en un menú «⋯» y estado vacío propio (#282); tags de la barra lateral con
  nombre visible y accesibles con teclado (#270); animaciones dentro del presupuesto del spec (#284).

### Corregido

- Escape dentro del cajón del detalle ya no lo cierra mientras se escribe el commit o hay un diálogo abierto.
- Redimensionar columnas del historial ya no corta el arrastre ni pierde el foco.
- El selector de worktrees devuelve el foco al elegir, bloquear o borrar.
- Vista, refresco y «revelar» del grafo con un worktree activo; un fetch sin novedades no recarga la vista (#291);
  el clic en una rama la revela sin filtrar el grafo (#294); los menús de la barra se cierran al pulsar fuera (#292).
- Wizard de stash que no se cerraba y stash aplicado por commit en lugar de por índice (#296).
- Pestaña GitHub deshabilitada si el repositorio no tiene remotos (#295); nombre de directorios no rastreados con
  barra final (#289).
- Tareas sugeridas sin chip de IA falso y pull/push con vista previa (#272).
- Worktrees cuyo estado no se puede leer ofrecen forzar el borrado (F-16.3).
- El asistente revisa los cambios pendientes en vivo y genera el mensaje de commit con modelos razonadores (#299);
  límite de tokens correcto en OpenAI.

### Seguridad

- Los diffs de cambios pendientes que se envían a la IA filtran secretos y el contexto de `git status` está acotado.

## [0.14.0] - 2026-12-09

### Añadido

- **Bisect guiado** (F-35, #208): «Buscar regresión desde aquí (bisect)…» en el menú contextual del Historial abre un
  wizard que valida que el commit bueno sea ancestro del malo (HEAD por defecto) y estima los pasos. Un panel sobre
  las pestañas muestra el commit a probar con sus cambios, «Bueno / Malo / Saltar», el rango pendiente, el registro
  de decisiones (`git bisect log`) y, al terminar, el primer commit malo con «Ver detalle», «Crear rama», «Terminar y
  revertir…» y «Abrir en el asistente». «Abortar bisect» pide confirmación y deja el repo como estaba. Un bisect a
  medias se detecta al abrir el repositorio y sobrevive a reiniciar la app. `git bisect run` queda para más adelante.

- **Archivar y notas de commit** (F-38, #212): «Archivar…» en el menú contextual de ramas y tags de la barra lateral y
  «Archivar este commit…» en el Historial exportan el árbol con `git archive` a ZIP o tar.gz, con carpeta de destino
  elegida en el diálogo nativo, carpeta raíz opcional, patrones a excluir (`:(exclude)`) y el tamaño resultante; nunca
  incluye `.git` ni pisa un archivo existente sin permiso. El detalle del commit muestra su nota
  (`refs/notes/commits`) y permite añadirla, editarla o eliminarla con confirmación; la nueva pestaña «Notas» lista y
  busca los commits con nota y ofrece «Publicar notas» (`git push <remoto> refs/notes/*`) tras confirmar, porque el
  push normal no las sube.

- **Exportar e importar parches** (F-36, #210): «Exportar como parche…» en el menú contextual del Historial genera
  con `git format-patch` un commit, un rango o una rama como un solo `.patch` o como serie numerada en la carpeta
  elegida (sin sobrescribir archivos). «Aplicar parche…» en el menú Integrar acepta archivos `.patch`/`.mbox`/`.diff`
  o texto pegado, muestra commits, autor, asunto, archivos y los conflictos posibles (`git apply --check`) y, tras
  un resumen con confirmación, aplica con `git am --3way` (conserva el autor) o `git apply` (solo árbol de trabajo).
  Un conflicto en `git am` deja la operación en curso con Continuar, Saltar y Abortar y el editor de conflictos.

- **Visor de imágenes y binarios en el diff** (F-37, #211): en el detalle de commit, Cambios, el stash y Comparar,
  las imágenes (PNG, JPEG, GIF, WebP, SVG y AVIF) se ven antes/después lado a lado o con cortinilla, con formato,
  dimensiones, tamaño y hash, y un placeholder si el archivo se añadió o se borró. El SVG se muestra siempre dentro
  de `<img>` (sus scripts no se ejecutan). Los demás binarios muestran tamaño antes/después, hash corto y tipo MIME
  sin intentar pintar su contenido, y los punteros de Git LFS su OID y tamaño. Por encima de 10 MiB no se carga el
  contenido y se ofrece «Abrir en el visor del sistema». La carga es perezosa y respeta `prefers-reduced-motion`.

- **Configuración de git y herramientas externas** (F-39, #209): nueva sección «Configuración de git» en Ajustes con
  pestañas Global y Local (con un repositorio abierto), clave, valor y archivo de origen de cada entrada, búsqueda,
  edición en línea, alta con validación de la clave y borrado con wizard de confirmación (`git config --unset-all`).
  Atajos para `core.autocrlf`, `core.editor`, `core.pager`, `pull.rebase`, `fetch.prune`, `diff.tool` y
  `merge.tool` con el valor efectivo y aviso cuando global y local definen la misma clave con valores distintos. Los
  valores sensibles (tokens, contraseñas, `credential.*`, `http.*.extraheader`, URLs con credenciales) se redactan
  antes de llegar a la interfaz y tampoco quedan en la auditoría; `credential.helper` es de solo lectura. Detecta las
  herramientas de diff y merge instaladas y añade «Abrir en herramienta externa» en el diff de Cambios y del detalle
  de commit y «Resolver en herramienta externa» en los conflictos (`git difftool` / `git mergetool` como proceso
  aparte), con aviso si no hay ninguna configurada o instalada.

- **Sparse checkout y clonado parcial para monorepos** (F-40, #207, MVP): el wizard de clonar ofrece clonado parcial
  (`--filter=blob:none` o `tree:0`) y sparse checkout por carpetas, y resume el modo antes de clonar. Nueva tarjeta
  «Rutas del worktree» en Salud con el modo (completo, parcial, sparse), las carpetas incluidas y las de primer nivel
  que están fuera; añadir una carpeta es directo y quitarla, activar o desactivar pasan por un wizard con las carpetas
  que aparecen o desaparecen y confirmación explícita si quedan cambios sin commit fuera. La barra de estado muestra el
  modo del worktree. Diferido: materializar archivos bajo demanda, estimar el tamaño y patrones no cono.

- **Git LFS completo en Dependencias** (F-26.12–F-26.16, #206): tabla de objetos con ruta, OID, tamaño y estado
  (descargado, en caché o solo puntero) a partir de `git lfs ls-files --json` (o `--long --size` en versiones
  antiguas); «Descargar archivos» y «Traer objetos» para todo o para una ruta (`--include`), con progreso;
  «Comprobar integridad» (`git lfs fsck --dry-run`) con la lista de problemas; aviso «Activar Git LFS» si faltan los
  hooks (`git lfs install --local`); casilla «Descargar objetos LFS» al clonar (`GIT_LFS_SKIP_SMUDGE=1`); insignia
  «LFS» en Cambios y bloque legible con OID y tamaño para el diff de un puntero. Sin `git-lfs`, todas las acciones
  quedan deshabilitadas con enlace para instalarlo.

- **Mejoras de código con IA** (F-41, #192): «Analizar mejoras con IA…» en el menú contextual de un commit del
  Historial y «Mejoras con IA» en la Revisión de una PR o rama y en Comparar. Antes de enviar nada muestra archivos,
  líneas, tokens aproximados, proveedor y modelo; nunca envía archivos bloqueados por la política de secretos y recorta
  el diff por archivo con un marcador visible. Los hallazgos (simplificación, legibilidad, rendimiento, errores,
  seguridad, tests y arquitectura; importante/menor/detalle; evidencia o inferencia) se filtran por severidad y
  categoría y se pueden copiar, descartar, convertir en comentario borrador de la revisión (F-33) o aplicar al working
  tree con un wizard que comprueba el diff con `git apply --check` y pide confirmación. Opcionalmente estima qué
  bloques parecen generados por IA (trailers como `Co-Authored-By: Claude` o juicio del modelo, que nunca pasa de
  «posible»), con un aviso de que es una heurística y el filtro «Revisar con más cuidado».

- **Claves SSH: cargar protegidas, importar, borrar y forja** (F-32.6–F-32.9, #235): «Añadir al agente» pide la
  passphrase en un campo de contraseña si la clave está protegida; «Importar» copia una clave y su `.pub` a `~/.ssh`
  con permisos 0600/0644 tras un resumen, sin sobrescribir; la papelera borra una clave solo tras escribir su nombre
  (y la saca del agente); y una fila abre la página de claves SSH de GitHub, GitLab o Bitbucket. Detectar la clave que
  falta al añadir o clonar un remoto SSH queda para más adelante.

- **Seguir en segundo plano y restaurar el estado** (F-42, #258): Arka tiene icono en la bandeja del sistema con
  «Abrir Arka», el número de tareas en curso y «Salir». Con el nuevo ajuste «Al cerrar la ventana» (General) en
  «Seguir en segundo plano», el valor por defecto, cerrar la ventana la oculta y el fetch automático, la indexación de
  Memoria, el mantenimiento, las notificaciones y las terminales siguen funcionando; la primera vez lo explica una
  notificación. «Salir» desde la bandeja o con Cmd/Ctrl+Q pide confirmación si hay operaciones en curso. Abrir Arka de
  nuevo (o pulsar el Dock en macOS) muestra la ventana existente: nunca hay dos instancias. Al relanzar se restauran la
  posición y el tamaño de la ventana, la pestaña activa, la vista y el worktree de cada repositorio, el commit
  seleccionado y los filtros del Historial, el panel del asistente con su conversación y las terminales (en la misma
  carpeta, con un shell nuevo). En Linux sin bandeja (sin StatusNotifier) se cae a «Salir» con un aviso.
  Completado en #260: nueva opción «Arrancar con el sistema» (desactivada por defecto) que abre Arka oculto en la
  bandeja al iniciar sesión (visible si no hay bandeja); también se restauran el desplazamiento del Historial y el
  borrador del asistente; Cmd/Ctrl+Q aparece en la ayuda de atajos y los textos de la bandeja cambian de idioma al
  momento.

### Corregido

- **Servidor MCP: 400 intermitente en Linux** (#265): si una señal (el SIGCHLD de un proceso hijo lanzado por otro
  hilo) interrumpía la lectura de la petición, el servidor respondía «400 Bad Request». Con un tiempo de espera de
  lectura, Linux no reinicia la llamada ni con `SA_RESTART`. Ahora la lectura se reintenta.

- **Tests de `gh` intermitentes bajo carga** (#257): los stubs de `gh` y `git` de `github::cli` fallaban a veces con
  «Text file busy» (`ETXTBSY`) porque otro hilo de la suite heredaba al hacer `fork` el descriptor con el que se
  acababa de escribir el script. Ahora el ejecutable lo crea `install` en su propio proceso, sin esperas ni
  reintentos.

- **Pestañas del repositorio con 12 vistas** (#256): ya no se desplazan con flechas ni dejan «Historial» cortado. La
  barra muestra las pestañas que caben enteras y agrupa el resto en un menú «Más ▾» al final; la pestaña activa
  siempre se ve (si estaba en el menú, ocupa el sitio de la última visible). Se recalcula al cambiar el ancho de la
  ventana o abrir el asistente. El menú se recorre con flechas, Inicio y Fin, y Escape lo cierra y devuelve el foco;
  las flechas siguen recorriendo las doce pestañas.

- **Auditoría visual de todas las pantallas** (#250): en Salud → Mantenimiento programado el chip de estado
  («Programado en este sistema») ya no se monta sobre la frecuencia; parte el texto dentro de su columna. Además: la
  tabla de repositorios de Inicio cabe en su panel entre 1100 y 1400 px, la barra del repositorio recorta nombre,
  rama y upstream largos con elipsis y tooltip, la fila «Cambios sin commit», los títulos de sección del panel WIP y
  las pestañas de GitHub no parten su etiqueta, la fecha relativa del Historial no invade el hash, la tabla de
  submódulos no se sale a 1024 px, «Corregir último» baja de línea y la barra lateral de Inicio en iconos conserva el
  nombre accesible. En tema claro los colores semánticos, los carriles del grafo y los avatares llegan a contraste AA
  (`.integration-state.ok`, `.badge.up`, refs, hashes, contadores y estados). Nueva spec `layout-audit` que comprueba
  solapes y desbordes en las pantallas principales a 1024 y 1440 px en ambos temas.

### Seguridad

- **La passphrase de las claves SSH ya no va en la línea de órdenes** (F-32.5, #235): `ssh-keygen` y `ssh-add` la
  piden por `SSH_ASKPASS` (con `SSH_ASKPASS_REQUIRE=force`) al propio binario de Arka, que la recibe por el entorno
  del proceso hijo; antes iba en `ssh-keygen -N` y era visible en `/proc/<pid>/cmdline` para cualquier usuario local.
  Si OpenSSH no usara el ayudante, Arka detecta la clave sin cifrar, la borra y avisa.

## [0.13.0] - 2026-12-09

### Añadido

- **Reflog rediseñado y «Recuperar estado»** (F-25.7, F-25.8, #228): métricas (movimientos, HEAD actual, puntos
  anteriores), filtros por operación, búsqueda, línea de tiempo con un color por tipo y panel de detalle con
  «Comparar con HEAD», «Crear rama aquí», «Recuperar este estado» y «¿Por qué se hizo este cambio?» (adjunta el commit
  al asistente). Muestra la caducidad configurada (`gc.reflogExpire*`). «Recuperar estado» es un wizard que enseña
  qué archivos cambian, qué commits salen de la rama y los cambios sin commit, deja elegir soft/mixed/hard y crea
  antes una rama de seguridad (activada por defecto).
- **Pestaña «Dependencias»** (F-26.8–F-26.11, #229): sustituye a «Submódulos» con métricas (sincronización,
  actualizaciones disponibles, tamaño LFS), la estructura del repositorio con submódulos anidados, tabla con «Abrir en
  Arka», «Actualizar» y «Más…», insignia de cambios locales, enlace «Ver N commits nuevos», barra de LFS por tipo de
  archivo, detector de archivos grandes y el wizard «Configurar LFS» (`git lfs install --local`, `track` y
  `untrack`, sin commit).
- **Revisión de código** (F-33, #191, MVP): nueva pestaña «Revisión» que se abre con «Revisar» en una PR de la
  pestaña GitHub o con «Revisar rama» en el menú contextual de una rama. Reutiliza la comparación de F-30
  (`base...head`) y añade:
  - casilla «Revisado» por archivo guardada en local por repositorio, PR o rama y blob: si el archivo cambia vuelve a
    pendiente («Cambió desde tu revisión»); barra de progreso «7 / 12 revisados» y filtros Todos / Pendientes /
    Revisados;
  - comentarios en borrador en cualquier línea del diff (ruta, línea, lado y commit head), editables y eliminables,
    y «Publicar revisión…» en PRs de GitHub con un wizard de resumen y confirmación que envía una única revisión con
    `gh api` (cuerpo por stdin);
  - comentarios de revisión ya publicados en la PR, en línea en el diff;
  - «Revisar con IA» de todo el cambio o de un archivo con el proveedor configurado: los hallazgos (severidad, línea,
    mensaje y sugerencia) llegan como comentarios sugeridos que se aceptan, editan o descartan; nunca se muestra el
    JSON crudo ni se publica nada sin confirmar;
  - seguimiento de correcciones: cada comentario indica «Posiblemente corregido» si sus líneas cambiaron desde el
    commit en que se escribió o «Pendiente» si no.
  Fuera de esta entrega: resolver hilos, aprobar o pedir cambios, GitLab/Bitbucket y aprobaciones de varios revisores.
- **Asistente: indicador vivo mientras investiga o responde** (#224): un icono animado con el paso actual
  («Buscando `favicon`…», «Leyendo `README.md`…», «Consultando el repo map…»), el tiempo transcurrido en directo
  («1 min 13 s»), los pasos ya hechos y «Detener». `assistant.agent` ahora se lanza por `dispatch_stream` y emite su
  progreso como JSON (`AgentProgressDto`); el texto interno del modelo ya no se mezcla con el progreso. Respeta
  `prefers-reduced-motion`.
- **Asistente: resumen de la investigación dentro de la respuesta** (#225): la lista plana «Investigación · N paso(s)»
  del pie se sustituye por un bloque plegable en el propio mensaje con un resumen de una línea («5 pasos · 2 archivos
  leídos · 1 sin resultados · 1 error»), un icono por tipo de paso (búsqueda, repo map, lectura, contexto, git,
  historia), el estado de cada uno (OK, sin resultados o error, discreto pero visible) y los archivos citados como
  enlaces que abren la vista Cambios (diff, historial y blame). La traza se guarda con el mensaje en el historial.
- **Asistente: panel rediseñado** (#227): estado vacío con sugerencias de preguntas que preparan el texto, el modo y
  los adjuntos; respuestas maquetadas en Markdown (títulos, listas, código en línea) con bloques de código con
  «Copiar» y «Ejecutar con wizard» (las acciones destructivas siguen pasando por un wizard) y «Copiar respuesta»;
  composer en una tarjeta con los adjuntos como chips con icono, «Contexto / Investigar / Plan» como selector
  segmentado accesible con flechas, botón de envío según el modo (o «Detener» mientras responde) y un indicador
  de contexto legible («Contexto: 12 % · 4.1k tokens», con el detalle en el tooltip) en lugar del anillo con «0%».
  Botón «Nueva conversación» en la cabecera, iconos nuevos y animaciones de entrada y escritura discretas, en tema
  claro y oscuro y con `prefers-reduced-motion`.
- **Hooks de git visibles y gestionables** (F-29, #201): nueva pestaña «Hooks» del repositorio con cada hook de
  `.git/hooks` o de `core.hooksPath` (nombre, ruta, activo, ejecutable, gestor husky / lefthook / pre-commit y última
  salida conocida).
  - Cuando un commit, un push o un cambio de rama fallan por un hook, Arka lo detecta con trace2 y abre un panel con
    el hook, su código, su duración y su salida («Ver salida completa», «Copiar salida» y «Reintentar»). Nunca salta
    el hook.
  - Acciones con confirmación: activar/desactivar (renombrado reversible a `.disabled`), ver el contenido en solo
    lectura y copiar la ruta, «Ejecutar ahora» (`git hook run`, o el script directamente con git < 2.36) con salida,
    código y duración, e instalar un `commit-msg` de ejemplo que valida Conventional Commits sin pisar uno existente.
  - El formulario de commit avisa cuando se ejecutarán `pre-commit` o `commit-msg`.
- **Verificación de firmas GPG/SSH en commits y tags** (F-31, #205): el historial marca con un badge discreto los
  commits con firma verificada, en ámbar los de clave no confiable, caducada, revocada o desconocida y en rojo los de
  firma inválida; los commits sin firma no llevan badge. La verificación va en segundo plano, solo para los commits
  visibles y por lotes, con caché por hash que se invalida al cambiar la configuración de confianza. El detalle del
  commit y los tags anotados muestran estado, firmante, clave o huella, fecha de la firma y una explicación. En
  Ajustes → Firmas se ocultan los badges, se elige el `GNUPGHOME` y se ven (solo lectura) las claves del llavero GPG
  y de `allowed_signers`.
- **Comparar dos ramas, tags o commits** (F-30, #203): nueva pestaña «Comparar» del repositorio con selectores de
  base y comparada (autocompletado y recientes), estado (iguales, fast-forward posible, ya integrada o divergidas),
  `↑ahead ↓behind`, merge base y los commits exclusivos de cada lado, que abren su detalle en el Historial. El diff
  agregado reutiliza el árbol de archivos y el visor del detalle de commit, con filtros por ruta, por autor y «solo
  archivos cambiados en ambos lados». Acciones: crear una PR (con `gh`), preguntar al asistente con la comparación
  adjunta y lanzar merge (`--ff-only` si es fast-forward) o rebase con el wizard precargado. Se abre con «Comparar
  con…» en el menú contextual de las ramas de la barra lateral o desde la paleta.
- **Proveedor y modelo visibles en el chat del asistente** (F-12.7): la cabecera muestra «Proveedor · modelo»
  (p. ej. «OpenRouter · openrouter/free») con acceso directo a Ajustes → IA, y cada respuesta indica el modelo que la
  generó: el que informa el proveedor (el modelo concreto al que enruta `openrouter/free`, o el real tras el fallback
  de servidor de Anthropic) o, si no lo informa, el configurado. `assistant.chat` devuelve ahora `ChatReplyDto`
  (`text`, `model`) y el modelo se guarda con el mensaje en el historial.
- **Reflog más completo** (F-25.3–F-25.6, #199): cada entrada muestra sus cambios respecto a HEAD y copia su hash;
  la nueva sección «Commits perdidos» (`git fsck --no-reflogs`) permite inspeccionar commits que ya no alcanza
  ninguna rama y recuperarlos creando una rama sin mover HEAD; tras un `reset --hard`, un rebase o un force push
  aparece el aviso «Puedes deshacerlo desde Reflog» con enlace, y Ajustes → Avanzado permite limpiar el reflog
  (`git reflog expire`) con resumen y confirmación escrita.
- **Submódulos completos** (F-26.3–F-26.7, #200): cada submódulo muestra su rama de `.gitmodules`, cuántos commits
  va por delante o por detrás de su remoto y los anidados sangrados; asistentes para añadir un submódulo con la ruta
  validada, quitarlo (deinit + rm) eligiendo si se conservan la carpeta y la entrada de `.gitmodules` con
  confirmación escrita, y actualizar su puntero al remoto viendo antes el rango de commits, siempre sin hacer commit.
  También se abre en la terminal integrada, y la insignia de Cambios y el diff de un commit con cambio de puntero
  enlazan a la pestaña Submódulos.
- **Ignorar con más control** (F-27.2–F-27.5, #202): al ignorar se elige el `.gitignore` de la raíz o el de la
  carpeta del archivo y se avisa si ya está ignorado y por qué regla (`git check-ignore -v`); nuevo editor de
  `.gitignore`/`.gitattributes` que guarda exactamente lo escrito, resalta cada línea, muestra qué archivos casa
  cada patrón y crea el archivo si falta; detecta archivos con seguimiento que ya se ignoran y ofrece
  `git rm --cached` tras confirmar; enlace a la documentación de patrones.
- **Gestión de claves SSH** (F-32, #204): nueva sección Ajustes → Claves SSH con las claves públicas de `~/.ssh`
  (tipo, bits, comentario, huella de `ssh-keygen -lf`) y si están cargadas en `ssh-agent`.
  - Wizard «Generar clave» (Ed25519 por defecto o RSA 4096, comentario = email global de git, passphrase opcional
    con confirmación y resumen): usa `ssh-keygen` con argumentos en array, crea `~/.ssh` con 0700 si falta y nunca
    sobrescribe una clave existente. La passphrase solo llega al proceso: no se guarda, no aparece en `Debug`, en
    errores ni en la auditoría y el wizard la borra al terminar.
  - Por clave: copiar la pública, añadirla al agente (`ssh-add`, con explicación si pide passphrase o no hay agente),
    probar la conexión con GitHub, GitLab o Bitbucket (`ssh -T` con `BatchMode` y `accept-new`, distinguiendo
    autenticado, clave rechazada, clave de host cambiada e inalcanzable) y, con `gh` autenticado, subirla a GitHub
    (`gh ssh-key add`) tras un resumen y confirmación.
- **Actualizaciones automáticas firmadas** (F-34, #56): Ajustes → General → «Buscar actualizaciones» consulta el
  `latest.json` de GitHub Releases y abre un wizard con la versión nueva y sus notas, confirmación, descarga con
  progreso y «Reiniciar». La firma se verifica antes de instalar (también la versión firmada); si falla, la app sigue
  en la versión actual. «Comprobar al iniciar» (activado) solo avisa si hay versión nueva. Se autoactualizan `.app`,
  NSIS y AppImage; con `.deb`/`.rpm` se remite al gestor de paquetes. Mientras no haya clave pública del updater la
  app indica «Actualizaciones no configuradas» sin hacer peticiones de red.
- **Firma de código y updater en las releases** (#55, #56, ADR-0011): `release.yml` firma y notariza en macOS
  (app y DMG) y firma en Windows (`.pfx` o Azure Trusted Signing), y publica los artefactos del updater y
  `latest.json`, cada cosa solo si existe su secreto; sin secretos la release sale como hasta ahora. Guía paso a paso
  en `docs/release/firma-y-actualizaciones.md`.

### Cambiado

- **macOS x64 se compila en el mismo runner Apple Silicon que arm64** (ADR-0011): la 0.12.0 perdió cuatro veces el
  job x64 esperando un segundo runner de macOS; ahora un único job genera las dos DMG.

### Corregido

- Las etiquetas de los adjuntos del asistente (commit, rama y archivo) mostraban `{ref}` en lugar de la referencia.
- **Memoria** (F-21.4, #216):
  - el grafo de indexación solo dibuja lo que hay en el índice: módulos del repo map, símbolos centrales y puntos de entrada, y tests reales, sin relleno ni arcos inventados;
  - sin nada indexado muestra un estado vacío con «Indexar ahora» en lugar de un grafo y de «Índice completo»;
  - todo nodo se puede seleccionar con ratón o teclado: un módulo abre el Mapa y un símbolo, concentrador o test abre su detalle;
  - los rombos salen centrados y ningún nodo se sale del carril;
  - las píldoras «Desactualizado» y «Cambios sin indexar» ya no desbordan la tarjeta de estado.
  - el grafo ya no se sale del lienzo; se puede hacer zoom (rueda o botones), moverse arrastrando, encajarlo todo con doble clic y verlo en grande en un modal a pantalla completa (Esc para cerrar).

- **Respuesta final de la investigación como Markdown** (F-22.1): al terminar, el chat podía mostrar el JSON crudo
  `{"final":"…"}` con comillas escapadas. El protocolo del agente se interpreta ahora de forma tolerante (JSON plano,
  dentro de una valla ```json, con texto antes o después, con saltos o comillas sin escapar y `final` doblemente
  codificado) y se desescapa; si el modelo ignora el formato se muestra su texto tal cual, nunca JSON.

- **El chat usa la memoria indexada del repositorio**: solo se adjuntaban los extractos que coincidían con la
  pregunta, así que una pregunta general («¿de qué trata el proyecto?») llegaba con un contexto vacío y el modelo
  respondía que no tenía información. Ahora cada mensaje incluye el mapa del repositorio (módulos, símbolos centrales,
  puntos de entrada), el README (acotado, con aviso si se recorta) y los extractos de la búsqueda, y el prompt de
  sistema indica al modelo que tiene ese contexto y no debe negarlo ni proponer `ls`/`cat` para obtenerlo.

- **Avatar del usuario en el chat del asistente**: mostraba la inicial de «Tú». Ahora usa la identidad git efectiva
  del repositorio (`user.name`/`user.email`) con el mismo componente que el historial: Gravatar si está activado y
  existe, e iniciales del nombre si no.

- **Enter envía en el chat del asistente**: antes solo Ctrl/Cmd+Enter enviaba. Ahora Enter envía, Shift+Enter
  inserta un salto de línea y no se envía durante una composición IME ni con una respuesta en curso.

- **Editar un proveedor de IA ya configurado** (F-12.1): en Ajustes → Inteligencia artificial cada tarjeta se puede
  pulsar (o usar «Editar») para abrir el asistente con ese proveedor directamente en la clave: «Siguiente» conserva la
  clave guardada y permite cambiar el modelo por defecto. Nuevos botones «Activar» (elige el proveedor activo entre los
  configurados) y «Quitar clave», que pide confirmación y borra la clave del llavero (`assistant.removeKey`); si era el
  activo, pasa a otro configurado.

- **Probar la conexión con modelos razonadores de OpenRouter** (F-12.1): con `openrouter/free` (o cualquier modelo
  que razona) el paso «Probar» fallaba con «El modelo no devolvió texto» porque el ping mínimo se gastaba entero en
  razonamiento. Ahora la prueba da la conexión por buena cuando el modelo responde pero agota el límite razonando, el
  razonamiento nunca se muestra como texto, se entiende el contenido como array de partes y OpenRouter recibe
  `max_tokens` (su parámetro documentado). Nuevos códigos estables: `ai.truncated` (límite de tokens agotado antes de
  responder) y `ai.reasoning-only`; los errores dentro de una respuesta 200 (`choices[].error`,
  `finish_reason: "error"`) se traducen a códigos estables y el límite de uso muestra el detalle del proveedor (p. ej.
  el límite diario de los modelos gratuitos).

- Con el asistente abierto, la barra de pestañas del repositorio partía «Cambios (2)» en dos líneas y cortaba las
  últimas pestañas (#230). Ahora las pestañas nunca se parten, el contador va en una insignia y, si no caben, la
  barra se desplaza en horizontal con degradado y botón en cada borde (también con la rueda). La pestaña activa se
  mantiene siempre a la vista y las flechas, `Inicio` y `Fin` recorren las pestañas.
- La flecha que abre el submenú de «Integrar» y de «Pull» aparecía como una píldora gris suelta, más alta que el botón
  (#231). Ahora es un botón dividido: acción y chevron forman un único control con la misma altura, un separador
  sutil, hover y foco compartidos, `aria-haspopup`/`aria-expanded`, chevron que gira al abrir y `Escape` para cerrar.

## [0.12.0] - 2026-12-08

### Cambiado

- **Salud del repositorio como dashboard** (F-17.2): la pestaña Salud ocupa todo el ancho y muestra una puntuación
  de salud en un anillo animado con las comprobaciones (integridad, referencias remotas, worktrees y mantenimiento
  pendiente), recomendaciones con «Optimizar repositorio», el almacén de objetos con barra apilada, la evolución del
  tamaño, tarjetas desplegables de ramas remotas, worktrees e integridad y el mantenimiento programado con estado,
  frecuencia y próxima ejecución. Las animaciones respetan «reducir movimiento».
- **CI más rápido y robusto**: la interfaz WASM, su Clippy y el formato solo se comprueban en Linux; límites de tiempo
  en todos los jobs, `apt` con reintentos y cachés de Rust y de Playwright mejor aprovechadas.

### Añadido

- **Evolución del tamaño del repositorio** (F-17.2): Arka guarda una muestra de tamaño al día por repositorio y la
  pestaña Salud la dibuja para los últimos 7, 30 o 90 días. Con menos de dos días muestra un estado vacío.
- **Fetch automático** (F-08.1): el repositorio abierto comprueba solo si hay cambios en sus remotos
  (`git fetch --all --prune`) cada 5 minutos por defecto; el intervalo se cambia en Ajustes → General (Desactivado, 1,
  5, 10, 15, 30 o 60 min). Nunca pide credenciales, no se lanza con otra operación de red en curso ni con la ventana
  oculta, y la barra del repositorio muestra «Fetch hace X» y un aviso «↓N en origin/main» cuando hay commits por
  traer. Si falla, no hay toasts: el indicador pasa a aviso con el error en el tooltip. Los repositorios de Proyectos
  que no están abiertos quedan fuera.
- **Repositorios remotos por SSH** (F-24, [ADR-0010](docs/adr/0010-repositorios-remotos-por-ssh.md)): nueva sección
  Inicio → «Remotos SSH» (también desde «Añadir repositorio»).
  - Conexiones con un wizard por pasos (servidor, autenticación con ssh-agent, clave privada o alias de
    `~/.ssh/config`, prueba de conexión y resumen). Se guardan sin secretos: Arka no pide ni almacena contraseñas.
  - Explorador de carpetas remoto, búsqueda de repositorios git bajo una carpeta (profundidad 1–6) y clonado en el
    servidor por pasos con progreso y cancelación.
  - Los repositorios remotos aparecen en Repositorios con la insignia de su conexión, su rama y sus cambios, y abren
    una terminal `ssh -t` en su carpeta dentro del panel de Terminal.
  - Usa el cliente `ssh` del sistema con argumentos en array, `BatchMode` y `StrictHostKeyChecking=accept-new`; las
    rutas y valores del comando remoto van entrecomillados para el shell del servidor.
- **Reflog y «Deshacer la última acción»** (F-25): nueva pestaña Reflog con las entradas de HEAD, desde donde se
  restaura HEAD (`reset --keep`) u otra rama (`branch -f`) o se crea una rama en cualquier punto. El botón
  «Deshacer» (también en la paleta) usa un diario de las operaciones hechas desde Arka para revertir la última
  (commit, amend, reset, rebase, merge, checkout o borrado de rama) con un wizard que enseña el comando, avisa de
  los cambios sin commit y bloquea si no es seguro. Nunca usa `--hard`.
- **Submódulos y Git LFS** (F-26): nueva pestaña Submódulos con la ruta, la URL, el commit esperado y el actual y el
  estado de cada submódulo, con «Actualizar» (`update --init --recursive`), «Sincronizar URL» y «Abrir» como
  repositorio. En Cambios, los submódulos modificados llevan su insignia. Si el repositorio usa Git LFS, la pestaña
  lista los archivos que son solo puntero, avisa si falta `git-lfs` y ofrece «Descargar archivos» (`git lfs pull`).
- **Ignorar desde Cambios** (F-27): clic derecho (o el botón «Ignorar…») sobre un archivo sin preparar para ignorar
  ese archivo, todos los `*.ext` o su carpeta en `.gitignore`, o excluirlo solo en local (`.git/info/exclude`). El
  wizard enseña la línea y el archivo destino antes de confirmar, no duplica reglas y, si el archivo ya está
  versionado, ofrece `git rm --cached` con confirmación.
- **Notificaciones del sistema** (F-28): si Arka no está en primer plano, avisa al terminar o fallar un clonado, al
  fallar fetch, pull o push, cuando un merge o rebase termina o deja conflictos y al acabar de indexar la Memoria.
  Se desactivan en Ajustes («Notificaciones del sistema», activado por defecto).

## [0.11.0] - 2026-12-08

### Añadido

- **Arrastrar ramas en el grafo** (F-02.6): arrastra la etiqueta de una rama de la columna «Rama / Tag» y suéltala
  sobre otra rama o commit para abrir un menú con fast-forward, merge, rebase y reset, como en los clientes de
  escritorio. Las opciones que necesitan otra rama en checkout aparecen deshabilitadas con la indicación; cada una
  abre su wizard ya rellenado y nada se ejecuta sin confirmar.
- **Grafo animado de la memoria** (F-21.4): la pestaña Memoria muestra en el centro cómo se construye el índice, por
  carriles (orquestar, escanear, extraer, enlazar, tests y publicar), con nodos que se encienden al trabajar, aristas
  que se dibujan y una línea de tiempo con reproducir, velocidad y arrastre. Mientras se indexa va en directo, con
  el progreso real y el módulo en el que entra el indexador; en reposo repite la última indexación. Pulsar un símbolo
  central abre su detalle.

### Cambiado

- **Grupos en la barra de filtros de Repositorios** (F-19.2): la tarjeta lateral de grupos desaparece; Favoritos, cada
  grupo y «Sin grupo» son chips junto a «Todos / Con cambios / Por detrás», con contador y botón «Nuevo grupo». Las
  tarjetas se siguen arrastrando sobre el chip de un grupo, y la rejilla gana todo el ancho.
- **Pestaña Memoria a todo el ancho** (F-21.4): grafo en el centro y una columna derecha con el estado, las acciones
  y las pestañas Actividad, Símbolos, Mapa y MCP, en lugar de tarjetas apiladas.
- **Terminal al primer clic** (F-18.1): el botón Terminal de un repositorio abre ya una sesión en el worktree activo,
  sin tener que pulsar «+» dentro del panel.

### Corregido

- El nodo de «Cambios sin commit» del Historial queda alineado con el carril de HEAD (un hueco de 8 px lo
  desplazaba) y su línea discontinua llega hasta HEAD aunque quede por debajo de la parte visible.

## [0.10.0] - 2026-12-08

### Añadido

- **Modal «Añadir repositorio»** en la barra lateral de Inicio (F-19.8): elige entre abrir un repositorio existente,
  clonar (URL, GitHub, GitLab o Bitbucket), crear uno nuevo o escanear una carpeta, en lugar de ir directo al
  selector de carpetas.

### Corregido

- Los iconos de las métricas, la memoria del proyecto y las listas de Inicio quedan centrados en su círculo o cuadro
  (el contenedor del icono medía 1em y el SVG desbordaba hacia abajo a la derecha).

## [0.9.0] - 2026-12-08

### Añadido

- **Nuevo Inicio (dashboard)** (F-19.8): barra lateral con Inicio, Repositorios, Pull Requests, Issues, favoritos,
  estado del MCP y modelo de IA; hero con accesos a memoria, cambios, revisión IA y contexto de bugs; métricas
  animadas (repos, PRs, issues, con cambios, en revisión); tabla de repositorios con filtros (todos, favoritos, con
  cambios, inactivos) y menú de acciones (fetch, pull, terminal integrada o del sistema, explorador, quitar);
  actividad reciente, PRs con estado de checks, tareas sugeridas a partir del estado real y cobertura de memoria.
  Las animaciones respetan «reducir movimiento».
- **Listas agregadas de Pull Requests e Issues** de tus repositorios favoritos y recientes (vía `gh`).
- **Buscador y terminal en la barra superior** (F-19.9): el buscador abre la paleta (`Ctrl/Cmd+K`); el botón de
  terminal despliega la del repositorio activo o, en Inicio, deja elegir repositorio.
- **Integraciones** (F-23.1) en Ajustes: conecta cuentas de GitHub (y GitHub Enterprise), GitLab (y autogestionado)
  y Bitbucket Cloud con un token que se verifica contra la API y se guarda solo en el llavero del sistema.
- **Credenciales de git por cuenta** (F-23.2): `clone`, `fetch`, `pull`, `push` y `ls-remote` por HTTPS usan el
  token de la cuenta del host mediante un *credential helper* por entorno; nunca en argumentos, URL ni logs.
- **Clonar por pasos** (F-23.3): cuenta (gh, cuenta conectada o URL manual) → búsqueda de repositorios propios y
  públicos → destino → progreso global por fases (contar, comprimir, recibir, resolver, preparar archivos) con
  cancelación y reintento.

### Cambiado

- La vista de tarjetas de proyectos pasa a la sección **Repositorios** de Inicio.

## [0.8.0] - 2026-12-06

### Añadido

- **Cambios sin commit dentro del grafo**: la fila WIP es la primera del historial, con nodo discontinuo enlazado con
  HEAD. Con cambios y sin commit seleccionado, el panel derecho muestra los archivos y un formulario de commit
  (resumen, descripción, IA y «Corregir último»; `Ctrl/Cmd+Enter` confirma).
- **Botón «Terminal»** en la barra de herramientas del repositorio.
- **Barra lateral plegada como carril de iconos** (Local, Remoto, Stashes, Tags y Worktrees) con el botón de abrir
  arriba, en lugar de un botón flotando sobre las pestañas.

### Cambiado

- **Cabecera del historial en una sola fila**: «Filtros» a la izquierda y, a la derecha, el contador y los botones
  de icono para expandir el grafo, columnas (⚙, con la leyenda dentro) y panel.
- **«Optimizar» sale de la barra de herramientas**: sigue disponible en Salud y en la paleta de comandos.

### Corregido

- **Grafo inmersivo colgado con muchos commits**: los tramos rectos de cada carril se funden por bloque (de miles de
  trazos SVG a decenas), la tarjeta ya no se recrea en cada fotograma, cada página se pide una sola vez y la
  búsqueda del tip de una línea pasa de cuadrática a lineal.

## [0.7.0] - 2026-12-06

### Añadido

- **Asistente redimensionable**: el panel del asistente se ensancha o estrecha con el ratón o el teclado (doble clic
  restablece) y recuerda el ancho.
- **Asistente en ventana aparte**: botón en la cabecera del asistente que lo abre en su propia ventana, una por
  repositorio; si ya está abierta, se trae al frente.
- **Botón en el borde de la barra lateral** para plegarla y volver a abrirla.

### Corregido

- **Menú «Columnas» del historial**: se abría pero quedaba recortado por la barra de la leyenda.
- **Pie del asistente**: «Enviar» ya no se corta cuando el panel es estrecho.
- **Historial con poco espacio**: la cabecera ya no se pinta sobre el detalle del commit y el mensaje conserva un
  ancho mínimo; la leyenda se oculta si no cabe en lugar de truncarse.

## [0.6.0] - 2026-12-05

### Añadido

- **Grafo inmersivo estilo metro (F-02.5, #173)**: modal a pantalla completa solo con el grafo, trazado Metro u
  Topológico, zoom centrado en el cursor, paneo con inercia, minimapa, niveles de detalle y tarjeta del commit con
  padres navegables, «Abrir detalle», «Seguir ruta» y checkout. Filtros que atenúan (texto, autor, merges, aislar
  línea) y navegación completa por teclado. Se abre con «Expandir grafo», el atajo `G` o la paleta de comandos.
- **Paneles redimensionables**: la barra lateral de ramas y el detalle del commit se redimensionan con el ratón o el
  teclado (doble clic restablece) y se ocultan con un botón; se recuerda la preferencia.
- **Columna «Rama / Tag» en el historial**: las ramas y tags del commit en su propia columna con conector al nodo, y
  anillo en el commit seleccionado.
- **Nuevo logo de Arka Git** en la app, los instaladores y el README.

### Corregido

- **Separadores de columnas del historial**: ya no pierden el arrastre, compensan la barra de scroll (la columna
  AUTOR salía cortada) y no se recortan.
- **`prefers-reduced-motion`**: la regla global ya no anula los `transform` de la interfaz.

## [0.5.1] - 2026-12-05

### Añadido

- **Agente interno de solo lectura (#171)**: el chat puede investigar en varios pasos con `repo_map`, búsqueda,
  contexto, lecturas acotadas, Git e historial; muestra la traza, conserva citas y hechos negativos y no escribe nada.
- **Modo Plan y descarga Markdown (#172)**: genera un plan basado en la revisión real, bloquea el plan si no hay
  evidencia suficiente y permite guardarlo con el diálogo nativo en `.md`.

### Corregido

- **Redimensionar columnas del historial**: los separadores ahora se arrastran en horizontal, tienen un trazo
  discreto, foco de teclado y doble clic para restaurar el ancho; ya no aparecen como controles blancos.

## [0.5.0] - 2026-12-05

### Añadido

- **Memoria en el chat interno (#130)**: el asistente usa automáticamente el índice del repositorio (extractos
  citados, consumidores, tests, decisiones y hechos negativos) sin pasar por MCP; si no hay índice, el chat no cambia.
  Un anillo junto a Enviar muestra el uso estimado de la ventana de contexto y avisa al acercarse al límite.
- **Avatares dentro del grafo (#162)**: la foto de Gravatar se muestra dentro del nodo del commit conservando el
  anillo del carril, los estados merge/sin subir/solo remoto y el fallback al círculo de color.
- **Columnas del historial configurables (#157)**: cabecera fija, anchos arrastrables, selector para ocultar
  grafo/autor/fecha/hash/refs/badges y persistencia en Ajustes.
- **Añadir remoto desde GitHub (#159)**: picker reutilizable de Mis repos con búsqueda, propietario y
  autocompletado de nombre/URLs; detecta duplicados y degrada al modo manual si `gh` no está listo.

### Cambiado

- **Gravatar activado por defecto (#169)**: el check de Ajustes → General viene marcado en instalaciones nuevas
  y en ajustes antiguos sin el campo. Se puede desmarcar; solo se envía el hash MD5 del email y, si no hay cuenta
  o falla la red, se muestran las iniciales.

### Corregido

- **Panel derecho del historial (#154)**: un clic en un commit lo reabre; las flechas no, y `Enter` o «Ver
  detalle» también lo abren.
- **Clic en una rama (#156)**: selecciona su último commit, abre el detalle y desplaza el grafo hasta él.

## [0.4.1] - 2026-12-05

### Corregido

- **DMG de macOS**: se elimina `.VolumeIcon.icns` del volumen para que no aparezca en Finder.
- **Diff de archivos**: al pulsar un archivo de un commit se abre en el centro con botón de cierre,
  en lugar de quedar al final de la columna derecha.
- **Detección de `gh`**: se resuelve el binario en `PATH` y ubicaciones habituales (Homebrew, MacPorts,
  Program Files, snap), por lo que funciona al abrir la app desde Finder/Launchpad.
- **Barra lateral**: pulsar una rama o un tag cambia automáticamente a Historial; se añade una sección
  de Worktrees con cambio de contexto.
- **Menú de perfil**: el nombre de usuario abre un menú (editar/gestionar perfil, IA y ajustes) en vez
  de saltar directamente a Ajustes.
- **Tarjeta de identidad** en Cambios: diseño compacto sin solapamientos.


## [0.4.0] - 2026-12-05

### Añadido

- **Worktrees como sub-pestañas**: crear, cambiar, eliminar, lock/unlock, prune, color estable editable,
  carpeta base global/por repo, espacio libre por unidad, aviso de poco espacio y unidades desconectadas.
- **Terminales integradas por worktree**: PTY real con `portable-pty`, xterm.js, panel plegable (`Ctrl/Cmd+J`),
  shell configurable, apertura en terminal del sistema y cierre seguro al eliminar un worktree.
- **Git completo con wizards**: merge (`ff-only`/`no-ff`/`squash`), rebase interactivo visual,
  cherry-pick, revert, reset, continuar/abortar/saltar operaciones y force push con `--force-with-lease`.
- **Conflictos en tres paneles**: nuestro/base/suyo/resultado, navegación por bloques y resolución con IA
  revisable; “Resolver todo con IA” deja propuestas pendientes y nunca aplica sin confirmación.
- **Staging y descarte por hunk/línea**, con detección de cambios concurrentes y patch parcial seguro.
- **Stash completo y tags**: listar, diff, apply, pop, drop; tags ligeros/anotados, push y borrado remoto.
- **GitHub vía `gh`**: estado/auth, PRs con checks y revisores, crear PR, checkout, issues con detalle y
  rama desde issue, notificaciones con badge, “Mis repos”, crear repositorio y clonar desde la lista.
- **IA ampliada**: explicar commits, generar PRs, chat con adjuntos del repo, biblioteca de prompts,
  historial de conversaciones y acciones seguras (wizard/copia, nunca ejecución directa).
- **Proyectos**: grupos con drag & drop, filtros combinables, acciones rápidas, fetch global con concurrencia,
  escaneo de carpetas y estado perezoso con máximo 4 procesos.
- **Identidad 2.0**: perfil activo global, sincronización con `.gitconfig`, reglas por carpeta/remoto,
  aviso preventivo e importación de la identidad global.
- **Salud y mantenimiento**: tamaño/objetos, ramas remotas obsoletas, worktrees huérfanos, poda, `git fsck`
  interpretado, `git maintenance start/stop/run` y botón de optimización con ahorro antes/después.
- **Historial y blame**: `git log --follow` con renombrados y `git blame` agrupado por commit.
- **Auditoría de comandos git/gh** con redacción de secretos, filtros y copia.
- **Paleta de comandos `Ctrl/Cmd+K`**, registro central de atajos y ayuda de teclado.
- **i18n español/inglés** con cambio instantáneo desde Ajustes.
- **Accesibilidad WCAG 2.1 AA** y **E2E Playwright + axe** en CI.
- **Panel de archivos** por commit con selección de padre en merges y fila WIP para cambios pendientes.
- **Avatares Gravatar opt-in** con fallback a iniciales.
- **Rendimiento del grafo**: layout incremental y caché paginada; 50 000 commits fluidos.
- **Filtros del historial plegables** con resumen de filtros activos.

### Corregido

- Rutas de worktrees en Windows (comparaciones con `Path`).
- `SettingsPatch` distingue campo ausente de `null`, por lo que “volver al valor por defecto” funciona.
- Bucle reactivo al abrir un repositorio en el panel de terminal.
- Éxito falso al crear un stash sin cambios.
- CSS mal cerrado que anidaba y desactivaba los estilos posteriores en pantallas anchas.


## [0.3.0] - 2026-12-04
### Añadido
- **Rediseño visual completo**: sistema de diseño con contraste AA, iconografía SVG (sin emojis), componentes y
  pantallas renovados, estados vacíos con ilustración y microinteracciones.
- **Barra superior estilo GitKraken**: notificaciones, ajustes y perfil; barra lateral con secciones colapsables
  (LOCAL / REMOTE / TAGS) con icono y contador.
- **Menú contextual de commit** (clic derecho): checkout, copiar SHA y ver detalle.
- **Pull con tipo**: fast-forward si es posible, solo fast-forward o rebase.
- **Branch / Stash / Pop** en la barra del repositorio (con soporte en el backend).
- **Wizard de identidad** por pasos (Identidad → Firma → Resumen) y **overlay de carga** al abrir repositorios.

### Corregido
- **macOS**: arrastrar la barra superior mueve la ventana (`data-tauri-drag-region`) en lugar de seleccionar texto.

## [0.2.2] - 2026-11-30
### Corregido
- **macOS:** al abrir la app en Apple Silicon aparecía «está dañada». El binario se publicaba sin firma (el `strip`
  eliminaba la firma ad-hoc del enlazador); ahora Tauri firma la app ad-hoc y la release falla si la firma no es válida.
- El *smoke test* espera a que cada pantalla cargue (hasta 15 s) en lugar de usar una pausa fija.

## [0.2.1] - 2026-11-30
### Corregido
- Linux sin llavero del sistema (Secret Service): la pantalla de ajustes de IA aparecía vacía. Ahora muestra los
  proveedores como «sin configurar» y, al guardar una clave, explica que hace falta GNOME Keyring o KWallet.

## [0.2.0] - 2026-11-30
### Cambiado
- **Arka Git está escrito íntegramente en Rust** ([ADR-0008](docs/adr/0008-migracion-a-rust-tauri-leptos.md)): Tauri 2 en
  lugar de Electron e interfaz en Leptos (WebAssembly) en lugar de React. Instaladores mucho más pequeños y menos memoria.
- Arquitectura por crates (`arka-contract`, `arka-core`, `arka-infra`, `arka-ui`, `arka-app`): el compilador impone las capas.
- Las claves de IA se guardan en el llavero del sistema con `keyring`.
- Nombres de los instaladores: `win-setup-{x64,arm64}.exe`, `mac-{arm64,x64}.dmg`, `linux-{x86_64,aarch64}.AppImage`,
  `linux-{amd64,arm64}.deb` y `.rpm`.

## [0.1.1] - 2026-11-30
### Cambiado
- Nombres de los artefactos de Windows: `win-setup*.exe` (instalador) y `win-portable-x64.exe` (portable). En 0.1.0 el portable x64 sustituyó por error al instalador x64.

### Corregido
- El detalle de un commit de merge mostraba «0 archivos»; ahora muestra los cambios integrados (respecto al primer padre).
- En ventanas estrechas el panel de detalle ya no oculta los mensajes del historial.
- El símbolo «+» se veía como un cuadrado vacío en Linux.
- El diff de archivos nuevos sin seguimiento aparecía vacío.
- El botón «Commit» se salía del panel en ventanas estrechas.

## [0.1.0] - MVP
### Añadido
- Vista de proyectos con tarjetas de estado, recientes y favoritos.
- Asistentes para abrir, inicializar y clonar repositorios.
- Grafo de commits virtualizado con carriles, etiquetas y distinción local/remoto (sin subir, en remoto).
- Filtros de historial: mensaje, autor/email, rama, fechas, ruta y merges.
- Detalle de commit con diff por archivo.
- Mapa de actividad con rachas y autores más activos.
- Staging por archivo, descarte con confirmación y formulario de commit con *amend*.
- Ramas: crear, cambiar y borrar con asistente. Fetch, pull, push y publicar rama.
- Asistente de IA: OpenRouter, Anthropic (Claude) y OpenAI; generación de título y descripción del commit.
- Perfiles de identidad con reglas por carpeta/remoto.
- CI en Windows, macOS y Linux y pipeline de release con instaladores.
- Licencia GPL-3.0-or-later.
