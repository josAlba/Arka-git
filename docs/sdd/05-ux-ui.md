# 05 · UX / UI

## Principios
1. **Ver antes de hacer** — toda acción muestra su efecto previsto (commits que entran, archivos afectados, comando git equivalente).
2. **Un paso, una decisión** — los wizards tienen 2–5 pasos con barra de progreso, "Atrás" siempre disponible y resumen final.
3. **Errores que enseñan** — cada error dice *qué pasó*, *por qué* y *cómo arreglarlo* (con botón si es posible).
4. **Color con significado** — ramas/carriles y worktrees tienen color estable; verde = añadido, rojo = borrado, ámbar = modificado/conflicto.
5. **Teclado primero** — paleta de comandos `Ctrl/Cmd+K` con todas las acciones.

## Mapa de pantallas
```
Repositorios ───────┬─ Tarjetas / lista, grupos, filtros, escanear
                    └─ Wizards: Abrir · Inicializar · Clonar
Repositorio (pestaña)
 ├─ Barra del repositorio: nombre · selector de worktrees [F-16] · Deshacer · Sincronizar (Traer, Actualizar,
 │  Publicar) · Rama · Stash · Integrar · Paneles (iconos: Asistente, Auditoría, Terminal, Carpeta)   (#281)
 ├─ Barra lateral: Stashes · Ramas locales · Remotos (cada remoto una vez, con sus ramas debajo) · Tags · Worktrees
 ├─ Centro (vistas): Historial [F-02] · Cambios [F-04] · GitHub [F-13] · Salud [F-17] y, en «Herramientas ▾»,
 │  Actividad [F-03] · Memoria · Reflog · Dependencias · Hooks · Comparar · Revisión · Notas   (#256, #281)
 ├─ Panel derecho: Detalle de commit o WIP / formulario de commit / detalle de PR
 └─ Panel inferior: Terminales por worktree [F-18] · Auditoría de comandos [F-15]
Ajustes: General (Apariencia · Herramientas · Comportamiento · Privacidad) · Terminal · IA · Perfiles · Integraciones · Claves SSH · Git · Firmas · Avanzado
```

## Sistema de diseño
- **Tema oscuro** por defecto (claro disponible). Tokens CSS (`--bg-0..3`, `--fg-0..2`, `--accent`, `--accent-2`,
  `--ok`, `--warn`, `--danger`, y `--on-accent`/`--on-danger` para el texto sobre esos colores sólidos), en un solo
  bloque `:root` y un solo bloque `:root[data-theme='light']`.
- **Un solo sistema de color (#274)**: ninguna pantalla tiene paleta propia (Inicio usa los mismos tokens que el
  resto); `--brand` (violeta de marca) solo se usa en el logo; los botones de IA (`.btn.ai`) son sólidos con
  `--accent-2`; ningún texto lleva degradado.
- **Contraste (#273)**: los pares texto/fondo clave (`--fg-0..2` sobre `--bg-0..3`, los semánticos sobre
  `--bg-0..2` y `--on-*` sobre su color) llegan a AA (4,5:1) en los dos temas; los placeholders usan `--fg-2`.
- **Escala tipográfica (#273)**: `--font-xs` 11 px (mínimo), `--font-sm` 12, `--font-base` 13, `--font-md` 14,
  `--font-lg` 15, `--font-xl` 18, `--font-2xl` 22 y `--font-display` 28 (cifras grandes). `styles.css` no usa
  `font-size` en px sueltos, y los componentes (`src/**/*.rs`) tampoco los ponen en `style=`: usan clases
  (`.text-xs`, `.text-sm` u otras propias con tokens). Lo comprueba `crates/arka-ui/tests/design_tokens.rs`.
- **Jerarquía de texto**: `--fg-1` (secundario) se distingue de `--fg-2` (apagado) en los dos temas. En claro,
  un `.btn.primary` deshabilitado usa `--bg-3` con `--fg-2`, sin opacidad reducida.
- **Márgenes de vista**: las vistas de herramientas (Actividad, Salud, …) usan `--space-4` de margen lateral.
- **Paleta de carriles/worktrees** (8): `#7aa2f7 #9ece6a #e0af68 #f7768e #bb9af7 #2ac3de #ff9e64 #73daca`.
  F-16.6 expone el índice en `WorktreeDto.color` (0–7) y el helper `worktree_color(index)`; las terminales de
  F-18 deben usar el mismo color de su worktree para pestañas, borde e indicadores.
- **Heatmap** (5 niveles) en verde: `#161b22 #0e4429 #006d32 #26a641 #39d353` (oscuro).
- Tipografía: la del sistema (`system-ui`: SF Pro, Segoe UI, Ubuntu) para sentirse nativa, monoespaciada para hashes/diffs (`JetBrains Mono`, `ui-monospace`).
- Espaciado en múltiplos de 4 px; radio 8 px; sombras sutiles; animaciones ≤ 150 ms y respetando `prefers-reduced-motion`.
- **Movimiento (#284)**: tokens `--dur-1` (120 ms, microinteracciones), `--dur-2` (200 ms, solo entrada de
  superficies —paneles, modales, tarjetas— y barras de progreso) y `--ease-out` (sin rebote: `cubic-bezier`
  con valores en [0, 1]). Escalonados ≤ 30 ms por elemento. Los bucles infinitos solo se permiten en indicadores
  de carga o de estado vivo (spinners, shimmers, skeletons, pulsos de «en directo»); nada decorativo en bucle.
  Con `prefers-reduced-motion` los spinners no se congelan: pulsan en opacidad lentamente. Lo comprueba
  `crates/arka-ui/tests/motion_budget.rs`.
- **Avatares (#90, #169)**: iniciales con color estable por defecto. Gravatar viene activado por defecto en
  Ajustes → General (se puede desmarcar) y solo envía el hash MD5 del email (nunca el email en claro); si no hay
  cuenta o falla la red, se mantienen las iniciales.

- **Suelo de oficio (#285)**: sin franjas laterales de color (`border-left: 3px solid …`, `box-shadow: inset 3px 0 0 …`)
  sobre cajas redondeadas; el estado (activa, sin leer, severidad, resultado) se marca con el borde completo o con un
  tinte `color-mix(in srgb, <color> N%, <fondo>)`. Solo las cajas con la esquina izquierda recta (citas) pueden llevar
  franja. Lo comprueba `crates/arka-ui/tests/side_stripes.rs`. Nada de glifos de texto como iconos («>_», «+»): se
  usan los iconos `terminal` y `plus`.

- **Tonos de acción (#360)**: cada familia de acciones tiene un color propio que se pinta como un **degradado
  suave en el trazo del icono** (nunca en el texto ni en el fondo del botón), igual en la barra del repositorio,
  sus menús, la paleta de comandos y las secciones Stashes/Tags de la barra lateral. Los colores son tokens
  `--tone-<clave>-from/-to` en los dos bloques de tema: pastel en oscuro y más saturados y oscuros en claro.
  Cada extremo cumple **≥ 3:1** (WCAG 1.4.11) sobre `--bg-1` y `--bg-3` en ambos temas; lo comprueba
  `action_tone.rs`. El componente `ToneDefs` declara una vez los `<linearGradient>` (`userSpaceOnUse` sobre la
  caja 24×24, para que las líneas rectas no pierdan el trazo) y `Icon` recibe `tone=Tone::…`. Una acción
  deshabilitada vuelve a `currentColor`. Las vistas, paneles y ajustes no llevan tono.

  | Tono (`Tone`) | Acciones | Oscuro | Claro |
  |---|---|---|---|
  | `fetch` | Traer | cian | cian oscuro |
  | `pull` | Actualizar | ámbar | ámbar tostado |
  | `push` | Publicar / Push | índigo | índigo |
  | `branch` | Rama, revelar rama | menta | verde azulado |
  | `stash` | Stash, Pop, Aplicar | lavanda | violeta |
  | `integrate` | Integrar: merge, rebase, parches; comparar | rosa | frambuesa |
  | `undo` | Deshacer, reflog | pizarra | pizarra |
  | `commit` | Commit, revelar commit | verde | verde |
  | `tag` | Tags | melocotón | teja |
  | `worktree` | Worktrees | lima | oliva |
  | `ai` | Asistente | rosa → violeta | magenta → violeta |
  | `danger` | Reset, borrar un stash | coral | rojo |

- **Iconos (#360)**: Lucide (ISC) en `crates/arka-ui/src/icons/`, registrados en `icon_set.rs`. Las acciones de
  git usan los iconos específicos: `fetch` (cloud-download), `pull` (arrow-down-to-line), `push`
  (arrow-up-from-line), `branch-plus` (git-branch-plus), `merge` (git-merge), `stash-save` / `stash-pop`
  (archive-arrow-down/up). En la barra, sus menús y la paleta el trazo baja a 1,75 px.

- **Trazo del grafo (F-02.1, #374)**: codos de radio fijo (medio carril, como mucho ¼ de fila) en vez de
  Bézier que recorren toda la distancia en una fila; `stroke-linecap` y `stroke-linejoin` redondos; nodo
  macizo para commits normales y anillo hueco (relleno `--bg-0`, borde del color del carril) para merges.
  Los colores `--lane-0` … `--lane-7` cumplen 3:1 sobre `--bg-0`, `--bg-1` y `--bg-2` en los dos temas
  (`tests/design_tokens.rs`). Sin animaciones nuevas.
- **Grafo inmersivo (F-02.5, #173)**: modal solo de grafo con metáfora de plano de metro; lo que no coincide
  con los filtros se atenúa (opacidad ~20 % y gris) en vez de desaparecer. Las animaciones respetan
  `prefers-reduced-motion`; la regla global solo quita transiciones y animaciones (no `transform`, que romperría
  el zoom, el paneo y los centrados).
- **Paneles redimensionables (#173)**: separador fino que se resalta con el acento al pasar, al arrastrar o con
  foco; sin «pastillas» ni fondos.
- **Historial con paneles abiertos (#269)**: la decisión es pura (`history_layout.rs`) y depende del ancho de la
  ventana y de los paneles abiertos. Prioridad: el asistente manda; si con él abierto el historial acoplado se
  quedaría por debajo de 560 px, el detalle del commit pasa a un **cajón superpuesto** a la derecha (se cierra con
  `Escape` o con su botón; la barra lateral no cambia). Un `Escape` que sale de un campo de texto (el mensaje del
  commit) o de un diálogo pintado dentro del cajón no lo cierra. El mensaje conserva al menos 240 px: antes ceden
  las columnas de metadatos (autor, luego hash, luego fecha); en la cabecera se ocultan sin recrearse, así que un
  separador que se está arrastrando no pierde el puntero ni el foco. Por debajo de 1366 px la columna «Rama / Tag» pasa a
  chips al inicio del mensaje (se siguen pudiendo arrastrar). La cabecera del grafo muestra un icono, o nada si
  no cabe entero.

## Componentes base
`Button` (primary/secondary/danger/ghost) · `Wizard` + `WizardStep` · `Field` (label, ayuda, error inline) ·
`TextInput` · `Select` · `Toggle` · `Chip` · `Badge` · `Tabs` · `Dialog` · `Toast` · `EmptyState` · `Spinner` ·
`Avatar` · `Splitter` · `DiffView` · `CommitGraph` · `GraphFocusModal` · `ActivityHeatmap` · `ProjectCard` · `TerminalPanel` ·
`ErrorState` · `CommitForm` · `ViewHeader`.

### Diálogos (#363)
- `Dialog` tiene variantes (`dialog_kind.rs`): `Plain` (por defecto, clase `dialog`), `Info`, `Confirm` y
  `Danger`. Cada variante pone un icono con su tono en la cabecera (o el que se pase con `icon`) junto al título y
  al subtítulo. La × de la esquina solo aparece cuando el diálogo no tiene pie: con pie ya hay
  «Cerrar»/«Cancelar» y serían dos controles con el mismo nombre. Va al final del DOM para no robar el foco
  inicial; los wizards no la llevan (siempre tienen «Cancelar»). En `Danger` el foco
  empieza en «Cancelar» (`.dialog-cancel`) y el borde y la acción primaria llevan acento rojo. Los wizards
  heredan el acento cuando el paso confirma algo destructivo (`next_danger`), sin perder el resumen de la regla 6.
- Fondo con `backdrop-filter: blur` (también en la paleta), elevación según el tema y entrada de `--dur-2`
  (sin animación con `prefers-reduced-motion`). El pie lleva las secundarias a la izquierda y la primaria a la
  derecha.

### Ajustes (#286)
- **General** se divide en subsecciones con encabezado: Apariencia (tema, idioma), Herramientas (rutas de git y `gh`,
  carpeta de worktrees), Comportamiento (pull, refresco y fetch automáticos, notificaciones, cierre, arranque con el
  sistema, actualizaciones) y Privacidad (Gravatar). El reparto vive en `crates/arka-ui/src/settings_layout.rs`.
- **`Toggle`** es un interruptor: `<input type="checkbox" role="switch">` con dibujo propio (pista y botón), foco
  visible y el mismo comportamiento de teclado (Espacio). Se usa en lugar de casillas nativas.
- **Tema**: control segmentado (`role="radiogroup"`, opciones `role="radio"` con *roving tabindex*); flechas,
  `Inicio` y `Fin` cambian la opción y el foco. Guardar el tema no recarga la sección, así el foco no se pierde.
- Los desplegables de Ajustes miden como mucho 420 px. La acción principal de cada sección va en la cabecera
  (`ViewHeader`) como `btn primary` con icono; las acciones de IA mantienen `btn ai` y las destructivas, `btn danger`.

### Errores que enseñan (#268)
- **`ErrorState`**: cuando una vista o tarjeta no puede cargar, muestra qué no se pudo hacer, la explicación
  (título, causa y acción de `explain_git_error(code, stderr)`), «Reintentar» y un plegable «Detalle técnico» con el
  mensaje original de git. Nunca se confunde con un estado vacío: si `vc.history` falla, el Historial no dice «sin
  commits»; si el análisis de Salud falla, las tarjetas muestran «Sin datos» en vez de un skeleton eterno.
- **Toasts**: todos tienen un botón «Cerrar aviso». Los de error van en una región `role="alert"`
  (`aria-live="assertive"`) y se quedan hasta cerrarlos; los demás, en `role="status"` y desaparecen solos
  (4 s; 8 s si llevan enlace).

### Formulario de commit (#277)
- **`CommitForm`**: el mismo formulario de commit en Cambios y en el panel WIP del Historial; sus
  reglas (contador, validación y motivo de deshabilitado) son funciones puras en `crates/arka-ui/src/commit_form.rs`.
  «Generar con IA» lleva icono y texto. Cuando el formulario mide menos de 340 px (consulta de contenedor),
  el texto pasa a solo lectores de pantalla: queda el icono, el nombre accesible sigue siendo «Generar con IA»
  y el `title` explica la acción o por qué está deshabilitado. El botón Commit deshabilitado enlaza con
  `aria-describedby` la pista que explica el motivo.
- **Tarjeta de commit (#362)**: resumen, descripción y pie dentro de una tarjeta con `--radius-lg` que resalta
  el borde al enfocar. El ✦ de IA (`btn ai`, tono `ai`) va dentro del campo de resumen. El botón de commit es
  circular, con su rótulo para lectores y en el `title`. Las opciones son casillas nativas con `accent-color`.


### Cabecera y estado (#276, #278)
- **Cabecera de vista (`ViewHeader`, #276)**: Salud, GitHub, Memoria, Dependencias, Actividad, Reflog, Hooks,
  Comparar, Revisión, Notas y las secciones de Ajustes (también Integraciones, Claves SSH y Configuración de git)
  empiezan igual: título, descripción de una línea, un chip de estado opcional y las acciones, con
  **como mucho una principal** y **un solo «Recargar»** por vista (`btn` con icono `refresh` y texto). Comparar y
  Revisión no lo necesitan: su acción es el formulario de refs (base ⇆ comparada, botón `btn primary`). Los títulos
  de sección y las etiquetas de campo van en minúscula normal (`--font-md`, `--fg-0`), sin eyebrows en mayúsculas.
- **IA = `sparkle` = `btn ai`**: el icono `sparkle` se reserva a la IA, y todo botón `.btn` que lo lleva usa
  `btn ai` (o `btn ai sm`). Lo comprueba `crates/arka-ui/tests/ai_buttons.rs`.
- **Un estado por entidad (#278)**: cada entidad muestra un único chip calculado por una función pura
  (`entity_status`), nunca varias insignias que se contradigan. Lo más urgente manda (p. ej. un submódulo con
  commits nuevos en su rama remota es «Por actualizar», no «Al día»; la memoria indexada sin fecha conocida
  muestra «—», no «Nunca»; un hook es «No ejecutable», «Activo» o «Desactivado», en ese orden de prioridad; la
  identidad global del perfil activo es «Activo (global)», sin un «Global» aparte). Los contadores a cero se
  ocultan (`↑0`, cifras vacías, la sección «En conflicto» del panel WIP sin conflictos). Si una vista depende de una
  sesión que falta (GitHub sin `gh auth login`), no muestra pestañas ni contadores: un único `Empty` con la acción.

## Patrón Wizard
```
┌ Crear worktree ─────────────────────────────── ① Rama ─ ② Carpeta ─ ③ Resumen ┐
│  ¿En qué rama quieres trabajar?                                               │
│  ( ) Rama existente  [ develop            ▾]                                  │
│  (•) Rama nueva      [ feature/login       ]  desde [ main ▾]                 │
│      ✓ Nombre válido                                                          │
│                                                                               │
│  Comando equivalente:  git worktree add -b feature/login ../app.worktrees/…   │
│                                              [Cancelar]   [Atrás] [Siguiente →]│
└───────────────────────────────────────────────────────────────────────────────┘
```
- Validación en vivo con el mismo VO de dominio (resultado vía query `validate.*`) → una sola fuente de verdad.
- Paso "Resumen" con lista de efectos y el **comando equivalente** (aprendizaje).
- Acciones destructivas: botón rojo + escribir el nombre para confirmar cuando la pérdida no es recuperable.

## Accesibilidad
- Contraste AA; foco visible; todos los controles con `aria-label`; el grafo expone una lista accesible equivalente.
- Navegación: `↑/↓` filas del grafo, `Enter` detalle, `Space` stage/unstage, `Ctrl/Cmd+Enter` commit.
- **Panel de archivos (#94)**: la fila WIP de la cabeza del grafo abre el mismo panel derecho que un commit,
  con el árbol de carpetas (`role="tree"`, `aria-level`, `aria-expanded`) y foco visible. `↑/↓` recorren los
  archivos, `←/→` pliegan o despliegan carpetas, `Enter` abre el diff y `Space` prepara o quita el archivo.
  En ancho reducido el panel se pliega con el botón «Panel» y, por debajo de 760 px, se superpone al grafo.
  En el panel WIP la lista de archivos (`.wip-files`, mínimo 120 px) tiene scroll propio y el `CommitForm`
  va debajo sin superponerse: a 1024×700 la fila «Sin preparar · Descartar · Preparar» se ve entera.
  En la fila WIP del grafo el resumen (`.wip-summary`) nunca baja de 14ch (se ve al menos «1 sin preparar», con
  elipsis) y la pista «Abrir» (`.wip-hint`) encoge primero hasta ocultarse: a 1024 px el resumen mide más de 40 px.
- Enlace «Saltar al contenido» como primer foco; los diálogos atrapan `Tab`/`Shift+Tab`, enfocan su primer
  control y devuelven el foco al cerrar. Los errores de formulario se anuncian (`role="alert"`).
- El grafo es un `listbox` virtualizado con `aria-activedescendant`, `Home`/`End` y texto alternativo para lectores.
- Las pestañas con botón de cerrar (documentos y worktrees) son botones de navegación con `aria-current`/
  `aria-pressed` en lugar de `role="tab"`: así no se anidan controles interactivos y se mantiene el foco visible.
- **Tags de la barra lateral (#270)**: cada fila es un `<button class="side-item tag">` que se alcanza con
  `Tab`; su nombre accesible reúne nombre, «anotado», fecha y estado remoto. La firma y las acciones (publicar,
  borrar) son hermanas del botón, no hijas, y las acciones aparecen al pasar el ratón o al llegar con el teclado.
  El nombre nunca baja de 6ch; si no cabe todo, la fecha es lo primero que se oculta. La auditoría de
  maquetación (`e2e/tests/layout-audit.spec.ts`) marca cualquier texto pintado con 0 px de ancho.
- **Ramas de la barra lateral (F-05)**: igual que los tags, cada rama local o remota es un
  `<button class="side-item branch">` dentro de `.branch-row`, alcanzable con `Tab`. Clic revela su commit en el
  grafo, doble clic cambia a la rama y el clic derecho abre su menú. Las acciones
  (ver solo esta rama, nueva rama desde aquí, borrar) son hermanas del botón y aparecen con el ratón o el foco.
  El nombre accesible empieza por el texto visible (nombre e insignias `↑n`/`↓n`) y añade lo que solo se ve con
  iconos: «Rama actual», «También en el remoto» / «Solo local» o, en una remota, «Tienes una rama local que la sigue».
- **Color de un worktree (F-16.6)**: al elegir un color en el selector de worktrees, la lista se recarga; cuando
  llega, el foco vuelve al botón de color de esa misma fila (`data-worktree-path`) o, si ya no existe, al
  disparador del selector. Nunca cae en `body`.
- La auditoría automática vive en `e2e/tests/a11y.spec.ts` (axe, WCAG 2.1 AA, sin exclusiones).

## Paleta de comandos y atajos (F-53)
- `Ctrl/Cmd+K` abre la paleta; se busca por nombre, sinónimos y sección con ranking difuso.
- La paleta es un modal de teclado: `↑/↓`, `Enter`, `Esc`, un único contador de resultados y estado vacío. Las
  acciones reutilizan botones/wizards existentes; nunca duplican lógica de git. No se lista a sí misma.
- Ranking (#280): título exacto > principio del título > principio de una palabra del título > sinónimo >
  subcadena > sección > palabras sueltas > subsecuencia. Ramas, commits y archivos (secciones propias, con el
  hash/autor o el estado como texto secundario) solo aparecen al escribir y como mucho 8 por sección.
- Registro central de atajos: `Ctrl/Cmd+K`, `Ctrl/Cmd+/` (ayuda), `Ctrl/Cmd+J` (terminal), `Ctrl/Cmd+I`
  (asistente), `Ctrl/Cmd+Enter` (commit), `Ctrl/Cmd+1..5` (vistas), `Ctrl/Cmd+,` (ajustes) y, desde #280,
  `Ctrl/Cmd+Shift+F` (fetch), `Ctrl/Cmd+Shift+L` (pull) y `Ctrl/Cmd+Shift+P` (push). Los atajos y la paleta
  siguen las reglas de la barra (`sync_rules.rs`): sin rama remota, publicar hace `push --set-upstream`; sin
  remoto, con HEAD desacoplado o (al actualizar) sin rama remota se explica el motivo con un aviso. Se descartan `Ctrl+Shift+U`
  (IBus lo reserva en Linux) y las flechas (las usa el grafo); `Ctrl/Cmd+F` sigue siendo la búsqueda del grafo
  inmersivo, que ignora la variante con Shift.
- `Kbd` (`components/kbd.rs`) pinta cualquier combinación: símbolos nativos en macOS (`⌘⇧K`, `↩`, `⇥`) y
  `Ctrl+Shift+K` en el resto, letras en mayúscula, `Esc` y `Espacio` iguales en toda la app; el lector de pantalla
  recibe los nombres (`Cmd+Shift+K`). La ayuda de atajos incluye la sección «Grafo».
- **Conflicto documentado**: `Ctrl/Cmd+J` y `Ctrl/Cmd+I` los consumían componentes sueltos; ahora los resuelve
  un único listener global para que la ayuda y la ejecución no diverjan. `Ctrl/Cmd+Enter` sigue funcionando
  dentro del formulario de commit y, fuera de un campo de texto, lleva el foco al resumen.
- Con el foco en `input`/`textarea`/`select`/`contenteditable` no se disparan atajos globales, salvo `Ctrl/Cmd+K`.
- **Chips (#363)**: los prefijos de filtro (F-53.7) se pintan como píldoras dentro del campo, cada una con su
  icono y su ×. Los resultados llevan iconos de color (tonos de #360), cabeceras de sección en versalitas
  monoespaciadas y una fila activa con un tinte suave. La pista de prefijos va en el pie.

## i18n
- Diccionarios `es` y `en` en `crates/arka-ui/src/i18n.rs`; claves semánticas por pantalla
  (`graph.filters.author`, `settings.language`, `changes.commit_button`). El español es el
  idioma por defecto y el *fallback*.
- `t("clave")` devuelve el texto reactivo del idioma activo; `ts("clave")` es para props
  `&'static str`; `tf("clave", &[("n", n)])` interpola `{n}` y `tp("uno", "muchos", n)` aplica
  el plural simple. Las claves se declaran una sola vez y nunca se duplican.
- **Plurales (#271):** todo recuento usa un par de claves `<clave>_one`/`<clave>_many` con
  `tp("…_one", "…_many", n)` o, si hay más marcadores, `tpf("…_one", "…_many", n, &[…])`.
  Nunca «archivo(s)» ni «terminal(es)»: el test `issue_271_spanish_dictionary_has_no_parenthesized_plurals`
  lo prohíbe en el diccionario `es`. Cuando la frase no admite un plural limpio, se reformula
  («Tags con fallo: {failed} de {total}»).
- **Glosario de género (#271):** «la PR» / «las PR» y «la issue» / «las issues» (femenino, como
  «la petición» y «la incidencia»): «PR abierta», «Issues abiertas», «Nueva issue». El test
  `issue_271_pr_and_issue_are_feminine` vigila las formas masculinas más comunes.
- **Glosario de verbos git (#283):** la interfaz en español no mezcla idiomas ni usa jerga. Las
  etiquetas usan el término de la columna «Interfaz»; el verbo git solo aparece en la vista previa
  del comando equivalente (`.cmd-preview`), nunca como etiqueta, título ni entre paréntesis
  («Preparados (staged)» no; «Preparados» sí).

  | git | Interfaz (es) | Ejemplos |
  |---|---|---|
  | branch | rama | «Nueva rama», «Rama actual» |
  | commit (sustantivo) | commit | «Hacer commit», «Commit corregido»; nunca «commitear» |
  | stage / staged / unstage | preparar / preparados / quitar de preparados | «Preparados», «Quitar de preparados» |
  | stash | stash | «Guardar en el stash», «Stash aplicado» |
  | fetch | Traer | «Traer», «Traer todos», «Traer automáticamente», «Cambios traídos» |
  | pull | Actualizar | «Actualizar», «Rama actualizada», «Tipo de actualización» |
  | push | Publicar | «Publicar», «Forzar publicación con lease» |
  | checkout / switch | cambiar a | «Cambiar a este commit», «Cambiar a esta PR», «Crear rama y cambiar a ella» |
  | merge | fusionar / fusión | «Fusionar ramas», «Commit de fusión», «está fusionada» |
  | fast-forward | avance rápido | «Avance rápido posible» |
  | sparse checkout | árbol parcial | «Activar árbol parcial» |
  | reset `--soft/--mixed/--hard` | reset Soft / Mixed / Hard | «Descartar cambios y hacer reset» (botón del modo Hard) |
  | wizard | asistente paso a paso | «Ejecutar paso a paso», «Abrir asistente paso a paso» |

  Se mantienen como sustantivos técnicos, sin traducir: commit, stash, tag, rebase, cherry-pick,
  reset, HEAD, worktree, diff, blame, reflog, hook y remoto («origin»). «Asistente» a secas es el
  panel de IA; para los diálogos guiados se dice «asistente paso a paso».
  El test `issue_283_spanish_dictionary_follows_the_git_verb_glossary` prohíbe en el diccionario
  `es` las formas vetadas (`commite…`, `wizard`, `staged`, `fetch`, `pull`, `push`, `checkout`,
  `fast-forward`, `merge`, `branch`, `--hard`), salvo en la lista blanca de claves que muestran el
  comando git literal como comando equivalente (`ISSUE_283_COMMAND_PREVIEWS`); «pull request» y los
  marcadores `{…}` no cuentan.
- **Recargar no es Actualizar:** volver a leer una vista es «Recargar» (`common.refresh`, «Reload» en inglés);
  «Actualizar» queda solo para pull. `issue_283_reload_is_not_pull` impide que una clave `*refresh*` diga
  «Actualizar».
- **Plurales pendientes de #271 (#283):** `graph.commits`, `audit.count`, `rules.*`, `bisect.*`,
  `wizard.ai_models`, `improve.summary`, `worktrees.dirty_count` y `ssh.changes` también son pares
  `_one`/`_many`.
- **Separadores:** los datos que comparten fila se separan con « · » (nombre · correo · aviso),
  nunca se concatenan sin espacio.
- El selector «Idioma de la interfaz» de Ajustes → General persiste `Language` con
  `UpdateSettings` y aplica el cambio al instante (`set_language`), sin recargar. Al arrancar,
  `App` carga el idioma desde `GetSettings`.
- No se traducen datos de git (ramas, commits, rutas), nombres de comandos ni formatos
  técnicos. Los `aria-label`/`title`/placeholders visibles también pasan por el diccionario.

### Cómo añadir un idioma
1. Añade la variante a `Language` en `crates/arka-contract` (y su opción en Ajustes).
2. Amplía `Entry` con el campo del nuevo idioma y cada entrada de `DICT`; los tests de
   completitud exigen que ninguna clave quede vacía.
3. Añade el código BCP-47 en `i18n::locale` y las opciones del selector.
4. Actualiza `translate` y ejecuta `cargo test -p arka-ui` (claves usadas, huérfanas,
   interpolación y plural) y el E2E de Ajustes.

### Cobertura
Migradas todas las cadenas visibles de la navegación global, Proyectos, Repositorio (barra,
pestañas y conflictos), Historial/filtros, Cambios (lista, commit y selección de diff),
Ajustes (General, Terminal, IA y Perfiles), GitHub (cabecera, pestañas, filtros, listas,
detalle, notificaciones, checkout y wizards de PR/issue/rama), Asistente (panel, contexto,
comandos y biblioteca de prompts), Salud, worktrees/stashes/tags, todos los wizards, árbol de
archivos, editor de conflictos, auditoría, terminal, historial/blame, paleta de comandos,
registro de atajos y formatos de fecha/tiempo relativo.

Quedan sin traducir únicamente datos técnicos o nombres propios: ramas, commits, rutas,
comandos git/gh, lenguajes («Español»/«English»), nombres de proveedores y formatos como
`HEAD~1`, `--no-commit` o `PR #42`. El test `no_raw_common_ui_literals_outside_the_dictionary`
vigila que no vuelvan literales comunes como «Cancelar», «Guardar» o «Cerrar».
