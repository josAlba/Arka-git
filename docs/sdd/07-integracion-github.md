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
| Mis repos | `gh repo list --limit 100 --json name,nameWithOwner,description,url,sshUrl,isPrivate,updatedAt` |
| Crear repo | `gh repo create <owner/name> --source . --push --public|--private [--description d]` |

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
