# 02 · Especificación funcional

Cada feature tiene un ID `F-XX`, historias de usuario y criterios de aceptación en Gherkin.
Los tests citan el ID (`describe('F-04.2 …')`). Prioridad: **P0** (MVP v0.1), **P1** (v0.x), **P2** (v1.x).

---

## F-01 · Gestión de repositorios (Workspace) — P0

**Historia**: Como usuario quiero crear, inicializar, clonar y abrir repositorios desde una pantalla de inicio clara,
para empezar a trabajar sin usar la terminal.

### F-01.1 Abrir repositorio local
```gherkin
Escenario: Abrir una carpeta que es un repositorio git
  Dado que selecciono una carpeta que contiene un repositorio git
  Cuando confirmo "Abrir"
  Entonces el repositorio se abre en una pestaña
  Y se añade a "Recientes" con la fecha de último acceso

Escenario: Abrir una carpeta que no es un repositorio
  Dado que selecciono una carpeta sin repositorio git
  Cuando confirmo "Abrir"
  Entonces veo el mensaje "Esta carpeta no es un repositorio git"
  Y se me ofrece "Inicializar aquí" como siguiente paso
```

### F-01.2 Inicializar repositorio (wizard 3 pasos)
1. **Ubicación** — carpeta destino y nombre (validación: carpeta escribible, nombre válido).
2. **Opciones** — rama inicial (`main` por defecto), `.gitignore` por plantilla (Node, Python, Java, Go, Rust, …), licencia (MIT, Apache-2.0, GPL-3.0, ninguna), README inicial.
3. **Resumen** — lista de lo que se va a crear + botón "Crear repositorio".
```gherkin
Escenario: Crear repositorio con README y .gitignore
  Dado que completo el wizard con rama "main", plantilla "Node" y README
  Cuando pulso "Crear repositorio"
  Entonces se ejecuta "git init -b main"
  Y se crean README.md y .gitignore
  Y se hace un commit inicial "chore: initial commit"
  Y el repositorio se abre automáticamente
```

### F-01.3 Crear repositorio también en GitHub (opcional, requiere `gh`)
Paso adicional del wizard F-01.2: "¿Publicar en GitHub?" → owner (usuario u organización), nombre, visibilidad
(pública/privada), descripción. Ejecuta `gh repo create <owner>/<name> --source . --push --<visibility>`.
```gherkin
Escenario: gh no está autenticado
  Dado que gh no tiene sesión iniciada
  Cuando llego al paso "Publicar en GitHub"
  Entonces veo una guía para ejecutar el login y un botón "Comprobar de nuevo"
```

### F-01.4 Clonar repositorio (wizard 3 pasos)
1. **Origen** — pestañas: *URL* (HTTPS/SSH, validación de formato) · *Mis repos de GitHub* (lista vía `gh repo list`, buscable).
2. **Destino** — carpeta padre + nombre de carpeta (prellenado desde la URL); opciones: rama concreta, profundidad (shallow), submódulos.
3. **Progreso** — barra de progreso con fases de git (*Counting*, *Receiving*, *Resolving*), cancelable.
```gherkin
Escenario: URL inválida
  Dado que escribo "esto-no-es-una-url" en el campo URL
  Entonces el botón "Siguiente" está deshabilitado
  Y veo "Introduce una URL https://… o git@…:…"
```

### F-01.5 Recientes y favoritos
- Lista de recientes (máx. 20) con nombre, ruta, rama actual y fecha; marcar favoritos; quitar de la lista.
- Si la ruta ya no existe se muestra como "No encontrado" con opción "Localizar…" o "Quitar".

### F-01.6 Pestañas de repositorios
- Varios repositorios abiertos a la vez en pestañas; se restauran al reiniciar.

---

## F-02 · Grafo de commits — P0

### F-02.1 Visualización
- Grafo con carriles (lanes) coloreados por rama, nodos de commit, merges con curvas.
- Columnas: grafo · mensaje (con etiquetas de ramas/tags) · autor (avatar por iniciales/Gravatar) · fecha relativa · hash corto.
- Virtualización: solo se renderizan las filas visibles. Carga paginada (500 commits por página).
- Fila especial "Cambios sin commit (N)" en la cabeza cuando hay working tree sucio. Es seleccionable,
  muestra el desglose (sin preparar / preparados / en conflicto), se actualiza al stage/unstage/commitear y
  abre el panel de cambios pendientes sin salir del historial. Si el repo se limpia, la fila desaparece y
  se conserva el commit seleccionado.

### F-02.4 Local vs. remoto (qué está subido)
- Cada etiqueta de rama en el grafo indica dónde existe: **💻 local**, **☁️ remoto** o **💻☁️ ambos** (fusionadas
  en un único chip cuando apuntan al mismo commit; separadas si divergen).
- Commits **locales sin subir** (alcanzables desde la rama local pero no desde su upstream) se marcan con nodo hueco y
  badge "↑ sin subir"; commits **remotos sin bajar** se muestran atenuados con badge "↓ en remoto".
- Cabecera de la vista: `main  ↑2 ↓1 respecto a origin/main` con botones Push/Pull contextuales.
- Panel lateral: secciones "Local" y "Remoto" (por remoto), con ↑/↓ por rama y ramas locales sin upstream marcadas "solo local".
- Toggle "Mostrar ramas remotas" en el grafo.
```gherkin
Escenario: Commits sin subir
  Dado que "main" está 2 commits por delante de "origin/main"
  Entonces esos 2 commits muestran "↑ sin subir"
  Y la etiqueta muestra "💻 main" y "☁️ origin/main" en commits distintos
```

### F-02.2 Filtros y búsqueda
Barra de filtros combinables (AND):
| Filtro | Comportamiento |
|--------|----------------|
| Texto en mensaje | `--grep` (case-insensitive) |
| Autor / email | `--author` (coincide con nombre o email) |
| Rama | Mostrar solo commits alcanzables desde ramas seleccionadas (multi-select) |
| Rango de fechas | `--since` / `--until` con selector de calendario |
| Ruta de archivo | commits que tocan una ruta (`-- <path>`) |
| Hash | salto directo a commit |
| Solo merges / sin merges | `--merges` / `--no-merges` |
```gherkin
Escenario: Filtrar por email de autor
  Dado un repositorio con commits de "ana@x.com" y "luis@y.com"
  Cuando filtro por autor "ana@x.com"
  Entonces el grafo solo muestra commits de ana@x.com
  Y un chip "Autor: ana@x.com" permite quitar el filtro
```
- Al hacer clic en una celda del mapa de actividad (F-03) se aplica el filtro de ese día.
- Los filtros se reflejan como *chips* eliminables; "Limpiar filtros" los quita todos.
- La barra se oculta por defecto para dejar más espacio al grafo. El botón «Filtros» la muestra u oculta
  (`aria-expanded`/`aria-controls`) y recuerda el estado por repositorio durante la sesión.
- Con la barra cerrada y filtros activos se muestra un resumen compacto con su número y los mismos
  chips eliminables, para que quitar un criterio no exija abrir el panel.

### F-02.3 Detalle de commit
Panel lateral: mensaje completo, autor/committer, fechas, padres (navegables), archivos cambiados con estado (A/M/D/R/C/T/U)
y +/−, árbol de carpetas colapsable con filtro por ruta, y diff por archivo. En commits merge se puede elegir
**vs padre 1 / vs padre 2**: la lista de archivos y el diff se recalculan contra el padre elegido. El panel se
comparte con la vista Cambios (mismo árbol y estados) y es plegable cuando no hay ancho suficiente. Acciones
contextuales (menú y botones): ver diff, copiar ruta, checkout, crear rama aquí, crear tag aquí, cherry-pick,
revert, reset a este commit, copiar hash, explicar con IA.

---

## F-03 · Mapa de actividad (cuadraditos) — P0
- Calendario de 53 semanas × 7 días; intensidad en 5 niveles (0, 1–25 %, 25–50 %, 50–75 %, >75 % del máximo en cuartiles).
- Selector: año / últimos 12 meses; filtro por autor(es) y rama.
- Tooltip: "N commits el 12 mar 2026".
- Estadísticas: total commits, racha actual, racha más larga, día más activo, top autores.
```gherkin
Escenario: Calcular niveles de intensidad
  Dado un repositorio con 0, 1, 4 y 10 commits en distintos días
  Cuando se calcula el mapa
  Entonces los días con 0 commits tienen nivel 0
  Y el día con 10 commits tiene nivel 4
```

---

## F-04 · Working tree, staging y commit — P0
- **F-04.1** Lista de archivos *Unstaged* / *Staged* con estado (nuevo, modificado, borrado, renombrado, conflicto).
- **F-04.2** Stage/unstage por archivo, por todos, y **por hunk o líneas** (patch parcial con `git apply --cached`).
- **F-04.3** Descartar cambios (archivo/hunk) → confirmación con previsualización del diff que se perderá.
- **F-04.4** Formulario de commit: resumen (contador 50/72), descripción, *amend*, firma (`-S` si configurada),
  co-autores, plantilla Conventional Commits (tipo/scope selector). Botón **"✨ Generar con IA"**.
- **F-04.5** Validación: no se puede commitear sin staged (salvo amend) ni con resumen vacío.
```gherkin
Escenario: Commit con resumen vacío
  Dado que tengo archivos en staged
  Y el resumen está vacío
  Entonces el botón "Commit" está deshabilitado y se indica "Escribe un resumen"
```

## F-05 · Ramas — P0
- Panel lateral: locales, remotas, tags, stashes, con ahead/behind (↑2 ↓1).
- Crear (desde HEAD / commit / rama), renombrar, borrar (wizard con aviso si no está mergeada), checkout,
  establecer upstream, comparar dos ramas.
- Checkout con cambios locales → wizard: "Hacer stash y cambiar", "Llevar cambios", "Cancelar".

## F-06 · Integración de ramas — P1
- **Merge** (wizard): origen → destino → estrategia (ff, no-ff, squash) → previsualización (commits que entran, archivos en conflicto previstos con `git merge-tree`) → ejecutar.
- **Rebase** (wizard) incluido **interactivo visual**: lista arrastrable de commits con acción pick/reword/squash/fixup/drop.
- **Cherry-pick** (uno o varios commits), **revert**.
- **Reset** (wizard): soft / mixed / hard explicado con diagrama de qué pasa con HEAD, índice y working tree.

## F-07 · Conflictos — P0
- **F-07.1** Banner "Merge/rebase en curso: N archivos en conflicto" con acciones Continuar / Abortar / Saltar (rebase).
- **F-07.2** Editor de 3 paneles (ours · resultado · theirs) por bloque de conflicto: "Aceptar nuestro", "Aceptar suyo",
  "Ambos (nuestro primero / suyo primero)", edición manual del resultado. Navegación siguiente/anterior conflicto.
- **F-07.3** **Resolver con IA** (si hay proveedor configurado): por bloque o archivo completo. La IA recibe base,
  ours, theirs y el mensaje de los commits implicados; devuelve propuesta + explicación. La propuesta se muestra como
  diff sobre el resultado y el usuario la **acepta, edita o descarta** — nunca se aplica sola.
- **F-07.4** "Resolver todo con IA": recorre todos los archivos en conflicto, deja cada propuesta pendiente de revisión
  y muestra un resumen con nivel de confianza; nada se marca como resuelto sin confirmación por archivo.
- **F-07.5** Marcar resuelto (`git add`) solo cuando no quedan marcadores `<<<<<<<`/`>>>>>>>`.
```gherkin
Escenario: La IA propone una resolución
  Dado un archivo con un bloque en conflicto y un proveedor de IA configurado
  Cuando pulso "Resolver con IA" en ese bloque
  Entonces veo la propuesta como diff y su explicación
  Y el bloque no cambia hasta que pulso "Aceptar propuesta"

Escenario: No se puede marcar resuelto con marcadores
  Dado un archivo que aún contiene "<<<<<<<"
  Entonces "Marcar como resuelto" está deshabilitado
```

## F-08 · Remotos y sincronización — P0
- Fetch (todos / uno, prune), pull (merge o rebase), push (con upstream, tags), **force push con lease** solo vía wizard.
- Gestionar remotos: añadir, renombrar, cambiar URL, borrar.
- Indicador de progreso y errores comprensibles (auth, rechazado por no fast-forward → sugerir pull).

## F-09 · Stash — P1
- Crear (mensaje, incluir untracked), listar, ver diff, aplicar, pop, borrar.

## F-10 · Tags — P1
- Crear ligero/anotado, borrar local/remoto, push de tags.

## F-11 · Historial de archivo y blame — P1
- Historial de un archivo (`--follow`) y blame con autor/fecha por línea.

## F-12 · Asistente IA — P0 (OpenRouter, chat, commits, conflictos), P1 (resto)
Ver [06](06-integracion-ia.md).
- **F-12.1** Configurar proveedor (wizard): proveedor → clave API → modelo (lista dinámica) → probar conexión.
- **F-12.2** Generar **título y descripción** del commit a partir del diff staged: rellena los campos *Resumen* (≤ 72,
  Conventional Commits opcional) y *Descripción* (qué y por qué, viñetas) del formulario, en streaming; ambos quedan
  editables y se puede "Regenerar" o "Solo título". Idioma configurable (es/en).
```gherkin
Escenario: Generar título y descripción
  Dado que tengo cambios en staged y un proveedor configurado
  Cuando pulso "✨ Generar con IA"
  Entonces el campo Resumen se rellena con "feat(auth): añade login con GitHub"
  Y el campo Descripción se rellena con el detalle de los cambios
  Y no se hace commit hasta que pulso "Commit"
```
- **F-12.3** Explicar commit/diff en lenguaje llano.
- **F-12.4** Generar título y descripción de PR a partir de los commits de la rama.
- **F-12.5** Sugerir resolución de conflicto.
- **F-12.7** **Chat con la IA** (panel lateral "✨ Asistente", `Ctrl/Cmd+I`): conversación en streaming sobre el repo
  actual. Se puede **adjuntar contexto** con chips: cambios staged/unstaged, un commit, una rama vs. otra, un archivo,
  la PR actual o los conflictos. Muestra cuántos tokens/caracteres se enviarán antes de enviar.
- **F-12.8** **Biblioteca de prompts**: prompts guardados con nombre y variables (`{{diff}}`, `{{branch}}`,
  `{{commits}}`), incluidos de serie ("Revisa este diff", "Escribe tests para…", "Resume la rama") y editables.
- **F-12.9** Las respuestas con bloques de comandos git muestran "Ejecutar con wizard" (nunca ejecución directa) y
  las que proponen mensaje de commit/PR, "Usar como mensaje".
- **F-12.10** Historial de conversaciones por repositorio (local), borrable.
- **F-12.6** Responder en streaming (texto aparece progresivamente) y poder cancelar.
```gherkin
Escenario: Generar commit sin proveedor configurado
  Dado que no hay proveedor de IA configurado
  Cuando pulso "✨ Generar con IA"
  Entonces se abre el wizard de configuración de IA
```

## F-13 · GitHub (vía `gh`) — P1
Ver [07](07-integracion-github.md).
- **F-13.1** Detectar `gh` y estado de autenticación; guía si falta. Centro de notificaciones:
  hilos sin leer, badge y acciones para abrir o marcar como leídas.
- **F-13.2** Listar PRs abiertas (estado de checks, revisores, rama) y ver detalle.
- **F-13.3** Crear PR (wizard): base → head → título/descripción (✨ IA) → draft/reviewers/labels → crear.
- **F-13.4** Checkout de una PR (`gh pr checkout`).
- **F-13.5** Listar issues abiertas con labels y filtros; ver detalle; crear issue; crear rama desde issue.
- **F-13.6** Crear repositorio en GitHub (F-01.3) y clonar de la lista (F-01.4).

## F-14 · Ajustes — P0
- Identidad git (user.name/email global y por repo), tema (oscuro/claro/sistema), idioma (es/en),
  ruta del binario git, proveedor de IA por defecto, comportamiento de pull (merge/rebase).

## F-15 · Terminal de auditoría — P1
- Panel "Qué ha ejecutado Arka": lista de comandos git/gh ejecutados con su salida, para aprender y depurar.

## F-16 · Worktrees — P0
**Historia**: Como usuario quiero trabajar en varias ramas a la vez con worktrees, viéndolos y cambiando entre ellos
como si fueran pestañas, sin recordar comandos.

- **F-16.1** Barra de worktrees bajo la pestaña del repositorio: una "sub-pestaña" por worktree con rama, indicador
  de cambios sin commit (●), y marca del principal. Clic = cambiar el contexto de toda la vista a ese worktree.
- **F-16.2** Crear worktree (wizard 3 pasos): **rama** (existente o nueva desde X) → **carpeta** (sugerida:
  `../<repo>.worktrees/<rama>`) → **resumen** → `git worktree add [-b <nueva>] <ruta> <ref>`. Se abre en una sub-pestaña.
- **F-16.3** Eliminar worktree (wizard): muestra cambios sin commit que se perderían; opción "forzar" solo si hay
  cambios y tras confirmación escrita del nombre; ofrece borrar también la rama si está mergeada.
- **F-16.4** Bloquear/desbloquear (`lock`/`unlock`) con motivo, y "Limpiar huérfanos" (`git worktree prune`) mostrando qué se eliminará.
- **F-16.6** **Color por worktree**: cada worktree recibe un color estable (paleta de 8, asignado por orden de
  creación y editable con un selector). El color se usa en: su sub-pestaña, el borde superior de la vista, sus pestañas
  de terminal (F-18), su etiqueta en el grafo (el commit HEAD de cada worktree lleva un chip de su color) y la barra
  de estado. El color elegido se persiste por ruta de worktree.
- **F-16.7** **Ubicación de worktrees en otro disco**: carpeta base configurable (global y por repo), p. ej. una unidad
  externa con más espacio para compilar. El wizard muestra las unidades disponibles con **espacio libre** y avisa si
  queda poco (< 5 GB). Si la unidad no está montada, el worktree aparece como "🔌 unidad desconectada" (no se borra)
  y se ofrece "Reintentar" o "Limpiar" (prune) explícitamente.
- **F-16.5** Validaciones: no se puede crear un worktree de una rama ya extraída en otro worktree; la carpeta destino no debe existir o debe estar vacía.
```gherkin
Escenario: Crear worktree para una rama nueva
  Dado un repositorio abierto en "main"
  Cuando creo un worktree con rama nueva "feature/login" desde "main"
  Entonces se ejecuta "git worktree add -b feature/login <ruta> main"
  Y aparece una sub-pestaña "feature/login" activa

Escenario: Colores distintos por worktree
  Dado un repositorio con 3 worktrees
  Entonces cada sub-pestaña tiene un color distinto
  Y las terminales de cada worktree usan el mismo color que su sub-pestaña

Escenario: Rama ya en uso por otro worktree
  Dado que "develop" está extraída en otro worktree
  Cuando intento crear un worktree con "develop"
  Entonces veo "Esta rama ya está abierta en <ruta>" y la opción "Ir a ese worktree"
```

## F-17 · Mantenimiento y optimización — P1 (botón "Optimizar" P0)
- **F-17.1** Botón **"🗜 Optimizar repositorio"**: muestra tamaño actual (`git count-objects -vH`) → ejecuta
  `git gc --prune=now` (o `--aggressive` en modo avanzado) con progreso → muestra tamaño antes/después y ahorro.
- **F-17.2** Panel "Salud del repo": objetos sueltos, packs, tamaño, ramas remotas obsoletas, worktrees huérfanos,
  con acciones de un clic: `fetch --prune`, `worktree prune`, `remote prune`, `git maintenance run`.
- **F-17.3** Verificar integridad (`git fsck`) con resultado legible.
- **F-17.4** Programar mantenimiento automático (`git maintenance start/stop`).
```gherkin
Escenario: Optimizar muestra el ahorro
  Dado un repositorio de 120 MB
  Cuando pulso "Optimizar" y termina el proceso
  Entonces veo "120 MB → 84 MB (−30 %)"
```

## F-18 · Terminales por worktree — P0
**Historia**: Como usuario quiero abrir terminales dentro de cualquier worktree sin salir de Arka, para lanzar tests,
servidores o comandos en cada rama en paralelo.

- **F-18.1** Panel inferior "Terminal" (plegable, `Ctrl/Cmd+J`) con **pestañas de terminal**; cada pestaña está ligada
  a un worktree y muestra su rama como título (`feature/login · zsh`).
- **F-18.2** Botón "＞_" en cada sub-pestaña de worktree y en el menú contextual: "Abrir terminal aquí" → nueva
  pestaña de terminal con `cwd` = ruta del worktree.
- **F-18.3** Al cambiar de worktree, el panel filtra/resalta las terminales de ese worktree (opción "mostrar todas").
- **F-18.4** "Abrir en terminal del sistema" (Terminal/iTerm en macOS, Windows Terminal/PowerShell en Windows,
  `x-terminal-emulator`/GNOME Terminal/Konsole en Linux), configurable en Ajustes.
- **F-18.5** Shell configurable (por defecto `$SHELL` / PowerShell). Cerrar el worktree avisa si hay terminales con
  procesos vivos.
- **F-18.6** Eliminar un worktree (F-16.3) cierra antes sus terminales, previa confirmación.
```gherkin
Escenario: Abrir terminal en un worktree
  Dado un worktree "feature/login" en "/repos/app.worktrees/feature-login"
  Cuando pulso "Abrir terminal aquí"
  Entonces aparece una pestaña de terminal "feature/login" con el directorio de trabajo en esa ruta
```

## F-19 · Vista de proyectos — P0
**Historia**: Como usuario con muchos repositorios quiero una vista general de todos mis proyectos, para saber de un
vistazo dónde tengo trabajo pendiente y saltar a él.

- **F-19.1** Pantalla "Proyectos" (inicio por defecto): rejilla de **tarjetas** (o modo lista) con: nombre, ruta,
  rama actual, nº de worktrees (puntos de color F-16.6), cambios sin commit, ahead/behind respecto al upstream,
  último commit (mensaje + fecha relativa), **mini-mapa de actividad** de las últimas 12 semanas y, si hay `gh`,
  nº de PRs/issues abiertas.
- **F-19.2** **Grupos** (p. ej. "Trabajo", "Personal", "OSS"): crear, renombrar, borrar, arrastrar tarjetas entre
  grupos; un repo pertenece a 0..1 grupo. Favoritos arriba.
- **F-19.3** Búsqueda por nombre/ruta y filtros rápidos: "con cambios", "por detrás del remoto", "con PRs abiertas".
- **F-19.4** Acciones rápidas por tarjeta: abrir, fetch, pull, abrir terminal, abrir en el explorador, optimizar, quitar.
- **F-19.5** "Fetch de todos" con progreso global; refresco en segundo plano configurable (por defecto cada 10 min, desactivable).
- **F-19.6** "Escanear carpeta…": busca repos git en una carpeta (profundidad configurable) y permite añadirlos en bloque.
- **F-19.7** El estado de las tarjetas se calcula de forma perezosa (solo tarjetas visibles) y en paralelo limitado (máx. 4 procesos git).
```gherkin
Escenario: Filtrar proyectos con cambios
  Dado 5 proyectos, 2 de ellos con cambios sin commit
  Cuando activo el filtro "con cambios"
  Entonces solo veo esas 2 tarjetas

Escenario: Escanear una carpeta
  Dado una carpeta con 3 repositorios git en subcarpetas
  Cuando la escaneo
  Entonces veo los 3 repositorios seleccionables y puedo añadirlos en bloque
```

## F-20 · Perfiles de identidad (quién firma los commits) — P0
**Historia**: Como usuario que trabaja en repos personales y de empresa quiero tener varios perfiles (nombre, email,
firma) y que cada repo use el correcto, pudiendo cambiarlo en un clic, para no subir commits con el email equivocado.

- **F-20.1** Gestionar perfiles: crear/editar/borrar con *nombre del perfil* ("Trabajo"), `user.name`, `user.email`,
  clave de firma opcional (GPG o SSH, `user.signingkey` + `gpg.format`), firmar por defecto (sí/no) y color/emoji.
- **F-20.2** Asignar un perfil a un repo → escribe `git config --local user.name/user.email[/user.signingkey/commit.gpgsign]`.
- **F-20.3** **Reglas automáticas**: por carpeta (`~/work/**`) o por host/owner del remoto (`github.com/mi-empresa/*`).
  Al abrir un repo sin identidad local se aplica la regla que coincida (la más específica) y se avisa con un toast.
- **F-20.4** **Selector en la barra de estado** y en el formulario de commit: muestra avatar + email activos; cambiarlo
  aplica el perfil al repo (o solo a este commit con `--author`, opción "solo este commit").
- **F-20.5** Aviso preventivo: si el email del repo no coincide con la regla aplicable (o no hay identidad), el botón
  Commit muestra "⚠ Vas a commitear como X" con opción de cambiar.
- **F-20.6** Importar la identidad global actual como primer perfil al iniciar por primera vez.
```gherkin
Escenario: Regla automática por carpeta
  Dado un perfil "Trabajo" con email "ana@empresa.com" y regla "~/work/**"
  Cuando abro "~/work/api" que no tiene identidad local
  Entonces se configura user.email "ana@empresa.com" en ese repo
  Y veo "Perfil Trabajo aplicado"

Escenario: Email inválido
  Cuando creo un perfil con email "ana@"
  Entonces veo "Introduce un email válido" y no se puede guardar
```

## F-53 · Paleta de comandos y atajos — P1
**Historia**: Como usuario que trabaja con el teclado quiero abrir cualquier acción desde una paleta con búsqueda,
sin recordar dónde está cada botón, y consultar los atajos disponibles.

- **F-53.1** **Paleta** con `Ctrl/Cmd+K`: overlay modal con búsqueda difusa por nombre, sinónimos y sección;
  `↑/↓` para navegar, `Enter` para ejecutar, `Esc` para cerrar, contador de resultados y estado vacío.
- **F-53.2** **Acciones**: abrir/cerrar pestañas de repositorio; ir a Historial, Cambios, Actividad, GitHub y Salud;
  mostrar/ocultar Terminal, Auditoría y Asistente; fetch/pull/push; commit (solo con cambios preparados);
  nueva rama; stash/pop; nuevo tag; nuevo worktree; optimizar; ajustes; tema; la propia paleta y la ayuda de atajos.
- **F-53.3** **Sin duplicar lógica**: las acciones delegan en el `Store` y en las vistas/wizards existentes. Las
  operaciones destructivas conservan sus confirmaciones y wizards.
- **F-53.4** **Atajos con registro central**: `Ctrl/Cmd+K` paleta, `Ctrl/Cmd+/` ayuda, `Ctrl/Cmd+J` terminal,
  `Ctrl/Cmd+I` asistente, `Ctrl/Cmd+Enter` commit, `Ctrl/Cmd+1..5` vistas y `Ctrl/Cmd+,` ajustes. La ayuda se
  pinta desde el mismo registro que resuelve los eventos.
- **F-53.5** **Guardia de escritura**: los atajos globales no se disparan con el foco en `input`, `textarea`,
  `select` o `contenteditable`; la excepción es `Ctrl/Cmd+K`, que siempre abre o cierra la paleta.
- **F-53.6** **Accesibilidad**: `role="dialog"`/`listbox`, `aria-activedescendant`, foco atrapado durante la paleta
  y devuelto al cerrar, etiquetas `aria-label`, foco visible y contraste AA.
```gherkin
Escenario: Ejecutar una acción desde la paleta
  Dado un repositorio abierto con cambios preparados
  Cuando pulso Ctrl/Cmd+K y escribo "subir"
  Entonces la paleta muestra "Push al remoto" como primera opción
  Cuando pulso Enter
  Entonces se ejecuta el push y la paleta se cierra

Escenario: Los atajos no interrumpen la escritura
  Dado el foco en el resumen del commit
  Cuando pulso Ctrl/Cmd+J
  Entonces no se abre la terminal
  Pero Ctrl/Cmd+K sigue abriendo la paleta

Escenario: Ayuda de atajos
  Cuando pulso Ctrl/Cmd+/
  Entonces veo la lista de atajos agrupada por secciones
```
