---
name: arka-git-theme
description: Guía del tema de Arka Git para crear, modificar o revisar el frontend Leptos y Tauri. Usar al tocar vistas, CSS, botones, iconos, formularios, navegación, gráficos, diálogos, animaciones o accesibilidad.
---

# Tema de Arka Git

## Antes de editar

1. Localiza la vista en `crates/arka-ui/src/` y busca el mismo control en otra pantalla. Sigue el comportamiento descrito en [05-ux-ui.md](../../../docs/sdd/05-ux-ui.md). Comprueba los estados reales en [ui.rs](../../../crates/arka-ui/src/components/ui.rs) y la cascada completa en [styles.css](../../../crates/arka-ui/styles.css), incluidas las reglas finales, los temas y las consultas de tamaño.
2. Reutiliza el componente Leptos y sus clases. Si varias vistas necesitan el mismo cambio, corrige el patrón común. Para una excepción local, limita el selector al componente. Conserva los selectores de pruebas y los atajos.
3. Identifica los estados aplicables antes de diseñar. Incluye vacío, carga, datos largos, error recuperable, selección, foco, deshabilitado y operación en curso. Usa `t(...)` de `src/i18n.rs` para el texto visible y accesible.

Las rutas cortas siguientes parten de `crates/arka-ui/`.

## Superficies, texto y color

| Uso | Convención |
| --- | --- |
| Fondo y profundidad | Escala `--bg-0` a `--bg-3`, `--bg-hover` al pasar el puntero y `--border` para separar. Usa `--soft-surface` para énfasis suave. |
| Jerarquía | `--fg-0` para contenido principal, `--fg-1` para apoyo y `--fg-2` para metadatos. Parte de `--font-base`, respeta el mínimo `--font-xs` y reserva `--mono` para código, hashes y comandos. |
| Medidas | `--space-1` a `--space-8` en pasos de 4 px. Usa `--radius-sm`, `--radius-md` o `--radius-lg` según el tamaño del control, `--shadow-sm` o `--shadow-md` para elevación y `--row-h` en filas sincronizadas. |
| Acción y selección | `--accent` y `--accent-2` para interacción, `--action-fill` para la primaria, `--nav-selected` y `--nav-outline` para navegación activa. Reserva `--brand` al logo. |
| Estado | `--ok`, `--warn` y `--danger` con texto o icono identificable. En fondos sólidos usa `--on-accent` o `--on-danger` según corresponda. |

Define nuevos colores semánticos en `:root` y en la variante clara de `data-theme`. Verifica contraste AA en ambos. Mantén independiente el tema de sintaxis `data-code-theme`. Para cristal, sigue `src/appearance.rs`, `data-glass` y `--glass-opacity`. Aplica transparencia al fondo y conserva texto y controles opacos. Comprueba los extremos de opacidad y el modo opaco en la ventana principal y el asistente.

## Elegir un botón

| Intención | Clases y uso |
| --- | --- |
| Avanzar o guardar | `btn primary` para la acción principal del grupo, a la derecha en el pie del diálogo. |
| Acción habitual o alternativa | `btn` para una acción estándar, `btn secondary` para una alternativa visible y `btn tertiary` para menor énfasis. |
| Cancelar o cerrar | `btn ghost`. Usa `btn ghost icon-only sm` para un cierre compacto o `icon-btn` en barras que ya lo usan. |
| Espacio reducido | Añade `sm` a la variante. Conserva el área de interacción, el nombre accesible y el foco. |
| Inteligencia artificial | `btn ai` o `btn ai sm` con `sparkle`. Reserva ese icono para IA. En menús identifica la IA también en el texto. |
| Riesgo de pérdida | `btn danger` para iniciar la operación. Reserva `btn danger solid` para confirmar en `ConfirmDanger`. Explica el alcance y exige escribir el nombre ante pérdida irreversible. |

Usa un botón nativo con `type="button"` salvo envío de formulario. Asocia el evento a la acción real. Propaga `disabled` mientras esté ocupada, evita dobles envíos y muestra progreso con texto. Explica por qué una acción está bloqueada. Para controles de solo icono aporta `aria-label` localizado y ayuda visible al pasar el puntero. Mantén `:focus-visible`, `--control-ring` donde corresponda y estados distinguibles al pulsar y seleccionar.

Reutiliza `Icon` y los SVG de `src/icons.rs`. Consulta `src/action_tone.rs` para conservar el mismo tono en barra, menú y paleta. El degradado de cada operación se aplica al trazo del icono mediante `ToneDefs`. Si amplías los tonos, revisa el mapeo de comandos, ambos extremos del degradado en ambos temas y las pruebas de tokens.

## Componer una vista

- **Navegación y listas.** Distingue selección persistente de hover y foco. Usa `aria-current` para navegación y `aria-expanded` para desplegables. Mantén el buscador fijo, centra los iconos al plegar y lleva las pestañas sobrantes al menú de desbordamiento. Permite encoger columnas con `min-width: 0`. Limita el scroll a la zona que lo necesita.
- **Tarjetas, tablas y paneles.** Alinea encabezado, acciones y datos. Mantén las acciones accesibles con rutas largas. Conserva el valor completo al truncar. Usa `badge` para estados breves y `Empty` para explicar cómo empezar. En el asistente comprueba el panel estrecho, el historial flotante y la ventana separada.
- **Formularios.** Usa `Field` con etiqueta asociada, ayuda y validación junto al campo. Usa `Toggle` para preferencias binarias. Conserva teclado, foco y lectura del error. Distingue error de campo de fallo de la operación.
- **Diálogos.** Reutiliza `Dialog` con su capa `overlay`, cabecera, cuerpo desplazable y pie. Comprueba foco inicial, recorrido con Tab, Escape y devolución del foco. Usa `Wizard` para varios pasos, con resumen y confirmación. Usa `CommandPreview` si conviene mostrar el comando.
- **Avisos.** Usa `Callout` para contexto persistente, `Toasts` para avisos breves y `ErrorState` para indicar causa, solución y reintento. Conserva las regiones de anuncio y el cierre accesible.
- **Grafo y diff.** Usa los tokens de carril `--lane-0` a `--lane-7` y de intensidad `--heat-0` a `--heat-4` en sus visualizaciones respectivas. Conserva la correspondencia entre nodos y filas, la lista accesible y la selección al hacer zoom o filtrar. Prueba muchas ramas y limita el scroll horizontal al carril o bloque de código. Distingue altas y bajas también mediante signos.

## Movimiento y progreso

Usa `--dur-1` para microinteracciones de hasta 150 ms y `--dur-2` para superficies y progreso de hasta 200 ms, con `--ease-out` sin rebote. Anima propiedades concretas. Evita desplazar controles vecinos al pasar el puntero. Limita los bucles a indicadores de actividad admitidos en `tests/motion_budget.rs`.

Con avance conocido, reutiliza la barra de la vista, por ejemplo `.memory-progress > span`, y actualiza el relleno con el valor real y su equivalente accesible. Con duración desconocida usa `.spinner` o el indicador indeterminado existente con un mensaje de estado. En `prefers-reduced-motion: reduce` conserva la información y las transformaciones necesarias para la posición.

## Verificar y mantener la guía

Desde la raíz, ejecuta las pruebas pertinentes, con este comando.

```sh
cargo test -p arka-ui --test design_tokens --test ai_buttons --test motion_budget --test layout_rules
```

Revisa la vista en claro y oscuro, con teclado, movimiento reducido, panel estrecho y ancho normal. Comprueba los estados modificados y una segunda vista si comparten el control. Revisa `src-tauri/src/smoke.rs` si cambian los flujos. Indica qué comprobaste y qué quedó sin probar.

Antes de cerrar, pregúntate si otra vista que siguiera esta guía quedaría desactualizada. Si cambia un patrón reutilizable, actualiza aquí la regla y su ejemplo en el mismo cambio. Si solo corriges una instancia, conserva la guía. Por ejemplo, añadir una variante de botón requiere documentar cuándo elegirla. Cambiar un botón de IA aislado a la variante ya descrita no requiere editarla. Comunica la decisión y el motivo.
