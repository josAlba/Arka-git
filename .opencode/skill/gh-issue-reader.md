# gh-issue-reader Skill

This skill provides guidance on how to read GitHub issues using the `gh` CLI for the Arka Git project.

## Commands

### List all P0 issues
```bash
gh issue list --label "priority: P0" --json number,title,body,labels --limit 50
```

### View a specific issue in detail
```bash
gh issue view <issue-number> --json number,title,body,labels,comments
```

### View issue with markdown body
```bash
gh issue view <issue-number> --json title,body,labels --jq '.body'
```

## Workflow for implementing P0 issues

1. **List all P0 issues** to get an overview.
2. **For each issue**, view details to understand requirements.
3. **Check related spec** in `docs/sdd/02-especificacion-funcional.md` for feature ID (F-XX).
4. **Check ADRs** in `docs/adr/` for technical decisions.
5. **Create a subagent** to implement the issue following TDD:
   - Write failing tests first (red)
   - Implement minimal code to pass tests (green)
   - Refactor (refactor)
6. **Run tests** to ensure nothing breaks:
   ```bash
   cargo test -p arka-core
   cargo test -p arka-infra
   cargo test -p arka-ui
   cargo test
   ```
7. **Run clippy and fmt**:
   ```bash
   cargo clippy --workspace --all-targets -- -D warnings
   cargo fmt --all
   ```
8. **Update smoke test selectors** if UI changes.
9. **Commit with Conventional Commits** (no push without user confirmation).

## Important Notes

- The project uses Rust, Tauri 2, Leptos (WASM).
- Architecture: DDD, CQRS, SOLID, TDD.
- `arka-core` has no I/O; `arka-infra` handles adapters.
- UI in `crates/arka-ui` (Leptos CSR).
- Tauri config in `src-tauri/`.
- External processes via `tokio::process::Command` with args array.
- AI keys only in system keyring.
- Destructive actions need wizard with confirmation.
- Keep CSS classes used by smoke test.

## Subagent Creation

When creating a subagent for an issue, provide:
- Issue number and title
- Full issue body (from `gh issue view`)
- Relevant spec sections
- Acceptance criteria
- Any related issues or dependencies