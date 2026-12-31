# Arka Git — Agentes y Workflow de Desarrollo

## Frontend de Arka Git

Antes de modificar el frontend, **lee y aplica [arka-git-theme](.agents/skills/arka-git-theme/SKILL.md)**. Se aplica también a cambios puntuales en Leptos, CSS, iconos, gráficos, animaciones, accesibilidad y apariencia de las ventanas.

Al terminar, revisa el diff visual y deja en el resumen una decisión justificada sobre la skill.

- **Actualízala en el mismo cambio** si introduces o modificas una regla reutilizable, un componente compartido, una variante, un estado, un token, el comportamiento visual o una referencia que quede obsoleta. Sincroniza también la especificación y las pruebas afectadas.
- **Consérvala** si solo aplicas un patrón existente, corriges una desviación local o ajustas contenido sin cambiar las pautas. Si el arreglo revela una regla que falta y sirve a más vistas, documéntala.

## Propósito
Documentar el flujo de trabajo con agentes (subagentes) para implementar issues del proyecto Arka Git.

---

## Flujo estándar para implementar issues P0

### 1. Preparación
```bash
# Listar issues P0
gh issue list --label "priority: P0" --json number,title,body,labels --limit 50

# Ver detalle de una issue
gh issue view <número> --json number,title,body,labels,comments
```

### 2. Crear worktree y rama
```bash
# Crear worktree aislado para la issue
git worktree add ../worktrees/issue-<número>-<slug> -b feature/<número>-<slug> develop

# O usar opencode worktree
opencode worktree create --name issue-<número>-<slug>
```

### 3. Asignar tarea a subagente
Crear subagente con prompt que incluya:
- Número y título de la issue
- Cuerpo completo de la issue (de `gh issue view`)
- Secciones relevantes del spec (`docs/sdd/02-especificacion-funcional.md`)
- ADRs relacionados (`docs/adr/`)
- Criterios de aceptación
- Archivos esperados a modificar
- Instrucciones TDD (test rojo → verde → refactor)
- No hacer push sin confirmación del usuario

### 4. Desarrollo (TDD)
1. **Test rojo**: Escribir tests que fallen
2. **Verde**: Implementar código mínimo para pasar tests
3. **Refactor**: Limpiar código manteniendo tests en verde
4. **Comandos de verificación**:
   ```bash
   cargo test -p arka-core
   cargo test -p arka-infra
   cargo test -p arka-ui
   cargo test
   cargo clippy --workspace --all-targets -- -D warnings
   cargo fmt --all
   ```

### 5. Smoke test
- Actualizar `src-tauri/src/smoke.rs` si hay cambios de UI
- Mantener selectores CSS usados por el smoke test
- Verificar que `cargo test` pasa

### 6. Commit (Conventional Commits)
```bash
git add <archivos>
git commit -m "<type>(<scope>): <descripción>

<cuerpo explicativo>

Closes #<número>"
```
**Tipos**: `feat`, `fix`, `chore`, `docs`, `refactor`, `test`, `ci`, `perf`, `style`

### 7. PR y Vinculación
- **NO hacer push** sin confirmación explícita del usuario
- Push solo cuando el usuario confirme: `git push origin feature/<número>-<slug>`
- Crear PR vinculando la issue: `gh pr create --base develop --title "..." --body "Closes #<número>"`

---

## Reglas de Oro
1. **TDD estricto**: Sin código de producción sin test
2. **arka-core sin E/S**: Verificado por `crates/arka-core/tests/architecture.rs`
3. **Procesos externos**: Solo `tokio::process::Command` con args en array (nunca shell)
4. **Claves IA**: Solo en llavero del sistema (keyring), nunca en logs/UI
5. **Acciones destructivas**: Wizard con resumen + confirmación
6. **Clases CSS**: Mantener las que usa el smoke test
7. **Commits**: Conventional Commits, ramas desde `develop`
8. **No push ni release** sin confirmación explícita del usuario

---

## Agentes del proyecto (`.claude/agents/`)
| Agente | Especialidad |
|--------|--------------|
| `domain-architect` | Arquitectura de dominio (DDD, CQRS, bounded contexts) |
| `tdd-implementer` | Implementación TDD, tests, refactoring |
| `git-infrastructure` | Adaptadores git, gh CLI, subprocess |
| `ui-designer` | Leptos, CSS, componentes, UX |
| `ai-integration` | OpenRouter, Claude, OpenAI, prompts |
| `release-engineer` | CI/CD, firma, notarización, auto-update |
| `reviewer` | Code review, arquitectura, seguridad |
| `docs-writer` | Documentación, ADRs, specs |

---

## Subagentes de OpenCode (disponibles en runtime)
| Agente | Uso |
|--------|-----|
| `explore` | Búsqueda rápida de código, patrones, preguntas sobre codebase |
| `general` | Tareas complejas multi-paso, investigación, implementación |

---

## Ejemplo: Issue #82 (mover ventana macOS)
```bash
# 1. Ver issue
gh issue view 82 --json number,title,body,labels

# 2. Worktree y rama
git worktree add ../worktrees/issue-82-drag-ventana-macos -b feature/82-drag-ventana-macos develop

# 3. Subagente con prompt completo
subagent general "fix macOS window drag" "
# Tarea: Implementar issue #82 - No se puede mover la ventana en macOS
...
"

# 4. Subagente trabaja (TDD, commits locales)
# 5. Usuario revisa y confirma
# 6. Push + PR
git push origin feature/82-drag-ventana-macos
gh pr create --base develop --title "fix(ui): mover ventana macOS" --body "Closes #82"
```

---

## Herramientas clave
- `gh` CLI: issues, PRs, releases
- `cargo`: test, clippy, fmt, tauri
- `git worktree`: aislamiento por issue
- `subagent`: paralelización de tareas complejas
- `skill gh-issue-reader`: referencia rápida comandos gh