# 07 · Integración con GitHub (`gh` CLI)

## Por qué `gh`
- Reutiliza la autenticación del usuario (`gh auth login`), incluido SSO y 2FA, sin gestionar tokens en Arka.
- Salida JSON estable (`--json campo1,campo2`) → parseo robusto en una **capa anticorrupción**.
- Ver [ADR-0005](../adr/0005-gh-cli-para-github.md).

## Puerto
```ts
interface ForgeGateway {
  status(): Promise<Result<ForgeStatus>>;                     // instalado, versión, usuario autenticado
  listPullRequests(repo, filter): Promise<Result<PullRequest[]>>;
  getPullRequest(repo, number): Promise<Result<PullRequestDetail>>;
  createPullRequest(repo, draft: PullRequestDraft): Promise<Result<{ number: number; url: string }>>;
  checkoutPullRequest(repo, number): Promise<Result<void>>;
  listIssues(repo, filter): Promise<Result<Issue[]>>;
  createIssue(repo, draft: IssueDraft): Promise<Result<{ number: number; url: string }>>;
  listOwnRepositories(limit): Promise<Result<RemoteRepository[]>>;
  createRepository(path, options): Promise<Result<{ url: string }>>;
  listNotifications(all): Promise<Result<Notification[]>>;
  markNotificationRead(id): Promise<Result<void>>;
  markAllNotificationsRead(): Promise<Result<void>>;
}
```

## Comandos `gh` utilizados
| Acción | Comando |
|--------|---------|
| Estado | `gh --version`, `gh auth status --hostname github.com` |
| PRs abiertas | `gh pr list --state open --json number,title,author,headRefName,baseRefName,isDraft,url,labels,statusCheckRollup,reviewDecision,updatedAt` |
| Detalle PR | `gh pr view <n> --json …,body,files,commits,reviews` |
| Crear PR | `gh pr create --base <b> --head <h> --title <t> --body-file - [--draft] [--reviewer r] [--label l]` |
| Checkout PR | `gh pr checkout <n>` |
| Issues | `gh issue list --state open --json number,title,author,labels,assignees,url,updatedAt` |
| Detalle issue | `gh issue view <n> --json number,title,author,labels,assignees,url,updatedAt,body` |
| Crear issue | `gh issue create --title <t> --body-file - [--label l] [--assignee a]` |
| Rama desde issue | `gh issue develop <n> --name <rama> --base <base> --checkout`; si `gh` no lo admite, `git switch -c <rama> <base>` |
| Mis repos | `gh repo list [owner] --limit 100 --json name,nameWithOwner,owner,description,url,sshUrl,isPrivate,updatedAt,primaryLanguage` |
| Owners | `gh api user --jq .login` y `gh api user/orgs --jq '.[].login'` (organizaciones best-effort) |
| Crear repo vacío | `gh repo create <owner/name> --public|--private [--description d] [--add-readme]` |
| Publicar repo local | `gh repo create <owner/name> --public|--private [--description d]` y después `git remote add origin <url>` + `git push -u origin HEAD` con el `GitRunner` de Ajustes |
| Notificaciones | `gh api notifications?all=false&per_page=50` (el centro pide `all=true` para poder filtrar leídas) |
| Marcar hilo leído | `gh api -X PATCH notifications/threads/<id>` |
| Marcar todas leídas | `gh api -X PUT notifications` |

Todos con `execFile('gh', args, { cwd })`; el cuerpo por stdin (`--body-file -`) para evitar problemas de escape.

## UX
- Si `gh` no está instalado: tarjeta con enlace de instalación por SO y botón "Comprobar de nuevo".
- Si no hay sesión: explicación + botón que abre una terminal integrada (F-18) con `gh auth login` preescrito.
- PRs: lista con estado de checks (●verde/●rojo/●ámbar), draft, revisión; filtro "mías / para revisar / todas".
- Crear PR (wizard): ① ramas (base/head con ahead/behind) → ② título y descripción (✨ IA) → ③ opciones (draft, reviewers, labels) → ④ resumen.
- Issues: lista con labels y detalle dividido; filtros "todas / asignadas a mí / por label" y búsqueda. El cuerpo se
  pinta como Markdown simple sin HTML crudo (encabezados, listas, citas, código y enlaces http(s)).
- Crear issue (wizard): ① título y cuerpo → ② labels y asignados → ③ resumen.
- Rama desde issue (wizard): nombre propuesto `feature/<n>-<slug>` o `fix/…` editable → base → resumen. Exige árbol
  limpio, crea la rama y hace checkout, y muestra el comando equivalente.
- Mis repos (F-13.6): pestaña de Proyectos con lista de usuario/organización, búsqueda, visibilidad, lenguaje y fecha;
  «Clonar» abre el wizard F-01.4 precargando la URL y refresca recientes al terminar. Reutiliza la guía de F-13.1 si
  falta `gh` o la sesión.
- Añadir remoto desde GitHub (#159): el mismo picker de Mis repos se incrusta en el paso **Datos** del wizard F-08.
  La acción «Elegir» rellena nombre, `clone_url` de fetch y la misma URL de push; los campos siguen editables y la
  validación es la de `ValidateRemote`. Se compara la URL normalizada (sin esquema, `.git`, barra final ni caja del
  host) para no duplicar remotos y se ofrece editar el existente. Si `gh` falta, no hay sesión o `gh repo list`
  falla, el wizard muestra un aviso compacto con reintento y mantiene el modo manual.
- Notificaciones (F-13.1): pestaña con campana y badge de no leídas, filtros «Todas / No leídas»,
  «Abrir», «Marcar leída» y «Marcar todas». La URL web se deriva de `subject.url` (API) y nunca se
  abre `api.github.com`; si `gh` no tiene el scope `notifications`, se ofrece
  `gh auth refresh -s notifications`.
- Crear repositorio (F-01.3): el wizard «Crear» permite modo local o GitHub. En GitHub se elige owner usuario/org,
  nombre, visibilidad, descripción y, si está vacío, README; también se puede publicar una carpeta local existente con
  push. `gh repo create` no admite plantillas de `.gitignore` ni de licencia al crear un repositorio vacío: esas
  opciones viven en el modo local y se publican después.
