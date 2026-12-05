//! Construcción de prompts y lectura de respuestas (F-12.2, F-12.5, F-12.7).

use arka_contract::{ChatRole, Language};

/// Presupuesto por defecto del diff para generar el mensaje de commit.
pub const COMMIT_DIFF_MAX_CHARS: usize = 24_000;
/// Presupuesto de cada adjunto del chat.
pub const ATTACHMENT_MAX_CHARS: usize = 20_000;
/// Mínimo por archivo aunque haya muchos.
const MIN_FILE_BUDGET: usize = 400;
const DIFF_HEADER: &str = "diff --git ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub messages: Vec<PromptMessage>,
    pub max_tokens: u32,
}

/// Contexto adjunto al chat (diff, commit, archivo…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub label: String,
    pub content: String,
}

/// Bloque exacto que se enviará para un adjunto (condensado y con presupuesto).
pub fn attachment_block(a: &Attachment) -> String {
    let condensed = condense_diff(&a.content, ATTACHMENT_MAX_CHARS).text;
    let body = if condensed.is_empty() {
        a.content.as_str()
    } else {
        condensed.as_str()
    };
    format!("### {}\n\n{body}", a.label)
}

/// Estimación estable para avisar antes de enviar: ~4 caracteres por token.
pub fn estimate_tokens(chars: usize) -> u64 {
    (chars as u64).div_ceil(4)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondensedDiff {
    pub text: String,
    pub omitted_files: Vec<String>,
}

struct DiffFile<'a> {
    path: String,
    text: &'a str,
}

/// Ruta de la cabecera `diff --git a/<x> b/<y>` (la de `b/`).
fn header_path(text: &str) -> Option<String> {
    text.split('\n').find_map(|line| {
        let rest = line.strip_prefix("diff --git a/")?;
        // `(.+?) b\/(.+)`: primer " b/" con al menos un carácter delante y otro detrás.
        rest.match_indices(" b/")
            .find(|(i, _)| *i >= 1 && rest.len() > i + 3)
            .map(|(i, _)| rest[i + 3..].to_string())
    })
}

/// Trocea el diff por archivo (cada trozo empieza en una línea `diff --git`).
fn split_diff(diff: &str) -> Vec<DiffFile<'_>> {
    let mut starts: Vec<usize> = diff
        .match_indices(DIFF_HEADER)
        .map(|(i, _)| i)
        .filter(|&i| i == 0 || diff.as_bytes()[i - 1] == b'\n')
        .collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(diff.len());
    starts
        .windows(2)
        .map(|w| &diff[w[0]..w[1]])
        .filter(|t| !t.trim().is_empty())
        .map(|text| DiffFile {
            path: header_path(text).unwrap_or_else(|| "unknown".into()),
            text,
        })
        .collect()
}

/// Posiciones donde empieza un segmento de ruta (inicio o tras `/`).
fn segment_starts(path: &str) -> impl Iterator<Item = &str> {
    std::iter::once(path).chain(path.match_indices('/').map(move |(i, _)| &path[i + 1..]))
}

fn is_sensitive(path: &str) -> bool {
    let env_file = segment_starts(path).any(|s| {
        s.strip_prefix(".env")
            .is_some_and(|r| r.is_empty() || r.starts_with('.'))
    });
    let ssh_key = segment_starts(path).any(|s| {
        ["id_rsa", "id_ed25519", "id_ecdsa"]
            .iter()
            .any(|k| s.starts_with(k))
    });
    let base = path.rsplit('/').next().unwrap_or(path);
    env_file || ssh_key || path.ends_with(".pem") || path.ends_with(".key") || base == ".npmrc"
}

fn is_noisy(path: &str) -> bool {
    const LOCKFILES: [&str; 7] = [
        "package-lock.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "Cargo.lock",
        "composer.lock",
        "poetry.lock",
        "go.sum",
    ];
    LOCKFILES.contains(&path.rsplit('/').next().unwrap_or(path))
}

fn is_binary(text: &str) -> bool {
    text.split('\n').any(|l| l.starts_with("Binary files"))
}

/// Recorta un archivo a `budget` caracteres por líneas completas, indicando cuántas se omiten.
fn truncate_file(text: &str, budget: usize) -> String {
    if text.chars().count() <= budget {
        return text.to_string();
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut size = 0;
    let kept: Vec<&str> = lines
        .iter()
        .copied()
        .take_while(|l| {
            let len = l.chars().count() + 1;
            let fits = size + len <= budget;
            if fits {
                size += len;
            }
            fits
        })
        .collect();
    format!(
        "{}\n[… {} lines omitted]",
        kept.join("\n"),
        lines.len() - kept.len()
    )
}

/// Reduce el diff a `max_chars` repartido entre archivos, marcando lo omitido.
/// Excluye secretos, lockfiles y binarios (se listan en `omitted_files`).
pub fn condense_diff(diff: &str, max_chars: usize) -> CondensedDiff {
    let mut omitted_files = Vec::new();
    let mut kept = Vec::new();
    for f in split_diff(diff) {
        if is_sensitive(&f.path) || is_noisy(&f.path) || is_binary(f.text) {
            omitted_files.push(f.path);
        } else {
            kept.push(f);
        }
    }
    let budget = MIN_FILE_BUDGET.max(max_chars / kept.len().max(1));
    let text = kept
        .iter()
        .map(|f| truncate_file(f.text, budget))
        .collect::<Vec<_>>()
        .join("\n");
    CondensedDiff {
        text,
        omitted_files,
    }
}

fn language_name(language: Language) -> &'static str {
    match language {
        Language::Es => "español",
        Language::En => "English",
    }
}

/// Datos de un conflicto para construir el prompt (F-07.3).
#[derive(Debug, Clone, Copy)]
pub struct ConflictPrompt<'a> {
    pub path: &'a str,
    pub ours: &'a str,
    pub theirs: &'a str,
    pub base: Option<&'a str>,
    pub ours_label: &'a str,
    pub theirs_label: &'a str,
    pub commit_messages: &'a [String],
    pub whole_file: bool,
}

pub struct PromptBuilder;

impl PromptBuilder {
    /// F-12.2: título y descripción del commit a partir del diff staged.
    pub fn commit_message(
        diff: &str,
        language: Language,
        conventional: bool,
        max_chars: Option<usize>,
    ) -> Prompt {
        let condensed = condense_diff(diff, max_chars.unwrap_or(COMMIT_DIFF_MAX_CHARS));
        let first_line = if conventional {
            "The first line MUST follow Conventional Commits: type(optional scope): description (types: feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert)."
        } else {
            "The first line is a concise imperative summary."
        };
        let system = [
            "You are an expert software engineer who writes excellent git commit messages.".to_string(),
            format!("Write the commit message in {}.", language_name(language)),
            first_line.to_string(),
            "First line: at most 72 characters, no trailing period.".to_string(),
            "Then a blank line and a short body explaining what changed and why, as \"- \" bullet points (omit the body for trivial changes).".to_string(),
            "Output ONLY the commit message: no code fences, no quotes, no preamble.".to_string(),
        ]
        .join("\n");
        let omitted = if condensed.omitted_files.is_empty() {
            String::new()
        } else {
            format!(
                "\n\nOmitted files: {} (sensitive, lockfile or binary).",
                condensed.omitted_files.join(", ")
            )
        };
        Prompt {
            system,
            messages: vec![PromptMessage {
                role: ChatRole::User,
                content: format!("Staged diff:\n\n{}{omitted}", condensed.text),
            }],
            max_tokens: 1024,
        }
    }

    /// F-12.7: chat sobre el repo; el contexto adjunto se antepone al último mensaje del usuario.
    pub fn chat(
        repo_name: Option<&str>,
        mut messages: Vec<PromptMessage>,
        attachments: &[Attachment],
    ) -> Prompt {
        let mut system = vec![
            "You are Arka, a friendly git expert assistant inside a visual git client.".to_string(),
        ];
        if let Some(name) = repo_name.filter(|n| !n.is_empty()) {
            system.push(format!("The user is working in the repository \"{name}\"."));
        }
        system.push("Answer in the language the user writes in. Be concise and practical.".into());
        system.push(
            "When you suggest git commands, put them in ```bash blocks; the app will offer to run them through a guided wizard.".into(),
        );
        system.push(
            "When you propose a commit message, put it in a ```commit block. When you propose a pull request, put its title on the first line and the body after, inside a ```pr block.".into(),
        );
        if let Some(last) = messages
            .last_mut()
            .filter(|m| m.role == ChatRole::User && !attachments.is_empty())
        {
            let context = attachments
                .iter()
                .map(attachment_block)
                .collect::<Vec<_>>()
                .join("\n\n");
            last.content = format!("{context}\n\n---\n\n{}", last.content);
        }
        Prompt {
            system: system.join("\n"),
            messages,
            max_tokens: 8192,
        }
    }

    /// F-12.5/F-07.3: propuesta de resolución de un bloque o de un archivo completo.
    pub fn resolve_conflict(input: ConflictPrompt<'_>) -> Prompt {
        let base = input
            .base
            .map(|b| format!("\n\nBASE:\n{b}"))
            .unwrap_or_default();
        let commits = if input.commit_messages.is_empty() {
            String::new()
        } else {
            let list = input
                .commit_messages
                .iter()
                .map(|m| format!("- {}", m.trim()))
                .collect::<Vec<_>>()
                .join("\n");
            format!("\n\nCOMMITS INVOLVED:\n{list}")
        };
        let target = if input.whole_file {
            "the whole merged file"
        } else {
            "the merged code for the conflicting block"
        };
        Prompt {
            system: format!(
                "You resolve git merge conflicts. Return ONLY {target} (no markers, no fences), \
                 then a line \"---EXPLANATION---\" and one or two sentences explaining the choice, \
                 in the language of the code comments or Spanish by default."
            ),
            messages: vec![PromptMessage {
                role: ChatRole::User,
                content: format!(
                    "File: {}{commits}\n\nOURS ({}):\n{}\n\nTHEIRS ({}):\n{}{base}",
                    input.path, input.ours_label, input.ours, input.theirs_label, input.theirs
                ),
            }],
            max_tokens: 4096,
        }
    }
}

/// Quita las vallas de código (```` ```lang ````).
fn strip_fences(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find("```") {
        out.push_str(&rest[..i]);
        rest = rest[i + 3..].trim_start_matches(|c: char| c.is_ascii_alphabetic());
        rest = rest.strip_prefix('\n').unwrap_or(rest);
    }
    out.push_str(rest);
    out
}

fn strip_quotes(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, '"' | '\'' | '`'))
}

/// Quita prefijos como `Commit message:` o `Mensaje de commit:` (sin distinguir mayúsculas).
fn strip_label(s: &str) -> &str {
    for label in ["commit message", "mensaje de commit"] {
        if s.get(..label.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(label))
            && let Some(after) = s[label.len()..].trim_start().strip_prefix(':')
        {
            return after.trim_start();
        }
    }
    s
}

/// Convierte la salida del modelo en `(resumen, cuerpo)`.
pub fn parse_commit_suggestion(raw: &str) -> (String, String) {
    let text = strip_fences(raw);
    let mut lines = text.trim().split('\n').skip_while(|l| l.trim().is_empty());
    let summary = strip_quotes(strip_label(lines.next().unwrap_or_default().trim()))
        .trim()
        .to_string();
    let rest = lines.collect::<Vec<_>>().join("\n");
    let body = strip_quotes(rest.trim()).trim().to_string();
    (summary, body)
}

/// Separa una propuesta de conflicto en `(código, explicación)` (F-07.3).
pub fn parse_conflict_suggestion(raw: &str) -> (String, String) {
    let text = strip_fences(raw);
    match text.split_once("---EXPLANATION---") {
        Some((proposal, explanation)) => (
            proposal
                .trim_end_matches(['\n', ' ', '\t', '\r'])
                .to_string(),
            explanation.trim().to_string(),
        ),
        None => (
            text.trim_end_matches(['\n', ' ', '\t', '\r']).to_string(),
            String::new(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(file: &str, lines: usize) -> String {
        let body: Vec<String> = (0..lines).map(|i| format!("+línea {i}")).collect();
        format!(
            "diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n@@ -1 +1 @@\n{}",
            body.join("\n")
        )
    }

    fn user(content: &str) -> PromptMessage {
        PromptMessage {
            role: ChatRole::User,
            content: content.into(),
        }
    }

    fn pair(s: &str, b: &str) -> (String, String) {
        (s.to_string(), b.to_string())
    }

    #[test]
    fn f_12_2_incluye_el_diff_y_pide_formato_estricto() {
        let p = PromptBuilder::commit_message(&diff("a.ts", 3), Language::Es, true, None);
        assert!(p.system.contains("Conventional Commits"));
        assert!(p.system.contains("español"));
        assert!(p.messages[0].content.contains("+línea 2"));
        assert!(p.messages[0].content.starts_with("Staged diff:\n\n"));
        assert_eq!((p.messages[0].role, p.max_tokens), (ChatRole::User, 1024));
        let en = PromptBuilder::commit_message(&diff("a.ts", 1), Language::En, false, None);
        assert!(en.system.contains("English") && en.system.contains("concise imperative summary"));
    }

    #[test]
    fn f_12_2_excluye_archivos_sensibles_y_lockfiles_indicandolo() {
        let d = format!(
            "{}\n{}\n{}",
            diff(".env", 2),
            diff("package-lock.json", 2),
            diff("src/a.ts", 1)
        );
        let p = PromptBuilder::commit_message(&d, Language::En, false, None);
        let content = &p.messages[0].content;
        assert!(!content.contains("a/.env"));
        assert!(content.contains("Omitted files: .env, package-lock.json"));
        assert!(content.contains("src/a.ts"));
    }

    #[test]
    fn f_12_2_omite_secretos_binarios_y_lockfiles_de_cualquier_ecosistema() {
        let files = [
            "config/.env.local",
            "certs/server.pem",
            "k.key",
            ".ssh/id_ed25519",
            ".npmrc",
            "Cargo.lock",
            "go.sum",
        ];
        let mut d: Vec<String> = files.iter().map(|f| diff(f, 1)).collect();
        d.push(
            "diff --git a/img.png b/img.png\nBinary files a/img.png and b/img.png differ".into(),
        );
        d.push(diff("src/env.ts", 1));
        let c = condense_diff(&d.join("\n"), 24_000);
        let mut expected: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        expected.push("img.png".into());
        assert_eq!(c.omitted_files, expected);
        assert!(c.text.contains("src/env.ts"));
    }

    #[test]
    fn f_12_2_nunca_trunca_en_silencio_marca_las_lineas_omitidas() {
        let p =
            PromptBuilder::commit_message(&diff("big.ts", 5000), Language::Es, true, Some(2000));
        let content = &p.messages[0].content;
        assert!(content.chars().count() < 4000);
        let marker = content.rsplit("[… ").next().unwrap();
        assert!(marker.ends_with(" lines omitted]"));
        assert!(
            marker
                .trim_end_matches(" lines omitted]")
                .parse::<usize>()
                .unwrap()
                > 4000
        );
    }

    #[test]
    fn f_12_2_un_texto_sin_cabecera_de_diff_se_conserva() {
        let c = condense_diff("contenido plano", 100);
        assert_eq!(c.text, "contenido plano");
        assert!(c.omitted_files.is_empty());
        assert_eq!(condense_diff("   ", 100).text, "");
    }

    #[test]
    fn f_12_2_parse_separa_titulo_y_descripcion() {
        assert_eq!(
            parse_commit_suggestion("feat(auth): añade login\n\n- Botón\n- Callback"),
            pair("feat(auth): añade login", "- Botón\n- Callback")
        );
    }

    #[test]
    fn f_12_2_parse_limpia_vallas_de_codigo_comillas_y_prefijos() {
        assert_eq!(
            parse_commit_suggestion("```\n\"fix: arregla x\"\n```"),
            pair("fix: arregla x", "")
        );
        assert_eq!(
            parse_commit_suggestion("```text\nfix: z\n```"),
            pair("fix: z", "")
        );
        assert_eq!(
            parse_commit_suggestion("Commit message: fix: y"),
            pair("fix: y", "")
        );
        assert_eq!(
            parse_commit_suggestion("MENSAJE DE COMMIT : fix: w"),
            pair("fix: w", "")
        );
    }

    #[test]
    fn f_12_2_parse_ignora_lineas_vacias_iniciales() {
        assert_eq!(
            parse_commit_suggestion("\n\n  chore: z  \n"),
            pair("chore: z", "")
        );
        assert_eq!(parse_commit_suggestion("   "), pair("", ""));
    }

    #[test]
    fn f_12_7_chat_antepone_el_contexto_adjunto_al_ultimo_mensaje_del_usuario() {
        let attachments = [Attachment {
            label: "Cambios staged".into(),
            content: "+x".into(),
        }];
        let p = PromptBuilder::chat(
            Some("arka"),
            vec![user("¿Qué hace este cambio?")],
            &attachments,
        );
        assert!(p.system.contains("\"arka\""));
        let last = &p.messages.last().unwrap().content;
        assert!(last.starts_with("### Cambios staged\n\n+x\n\n---\n\n"));
        assert!(last.ends_with("¿Qué hace este cambio?"));
        assert_eq!(p.max_tokens, 8192);
    }

    #[test]
    fn f_12_7_chat_sin_repo_ni_adjuntos_no_toca_los_mensajes() {
        let p = PromptBuilder::chat(None, vec![user("hola")], &[]);
        assert!(!p.system.contains("repository"));
        assert_eq!(p.messages, vec![user("hola")]);
    }

    #[test]
    fn f_12_5_resolver_conflicto_incluye_ambos_lados_base_y_commits() {
        let commits = ["feat: uno".to_string(), "fix: dos".to_string()];
        let p = PromptBuilder::resolve_conflict(ConflictPrompt {
            path: "a.ts",
            ours: "uno",
            theirs: "dos",
            base: Some("cero"),
            ours_label: "main",
            theirs_label: "feature",
            commit_messages: &commits,
            whole_file: false,
        });
        let c = &p.messages[0].content;
        assert!(c.starts_with("File: a.ts\n\nCOMMITS INVOLVED:\n- feat: uno\n- fix: dos"));
        assert!(c.contains("\n\nOURS (main):\nuno\n\nTHEIRS (feature):\ndos"));
        assert!(c.ends_with("\n\nBASE:\ncero"));
        assert!(p.system.contains("---EXPLANATION---"));
        assert!(p.system.contains("conflicting block"));
        assert!(
            !PromptBuilder::resolve_conflict(ConflictPrompt {
                path: "a",
                ours: "1",
                theirs: "2",
                base: None,
                ours_label: "o",
                theirs_label: "t",
                commit_messages: &[],
                whole_file: false,
            })
            .messages[0]
                .content
                .contains("BASE")
        );
        let whole = PromptBuilder::resolve_conflict(ConflictPrompt {
            path: "a",
            ours: "1",
            theirs: "2",
            base: None,
            ours_label: "o",
            theirs_label: "t",
            commit_messages: &[],
            whole_file: true,
        });
        assert!(whole.system.contains("whole merged file"));
        assert!(!whole.messages[0].content.contains("COMMITS INVOLVED"));
    }

    #[test]
    fn f_12_7_el_bloque_de_adjunto_es_reutilizable_para_la_vista_previa() {
        let a = Attachment {
            label: "Cambios staged".into(),
            content: diff("a.ts", 2),
        };
        let block = attachment_block(&a);
        assert!(block.starts_with("### Cambios staged\n\n"));
        assert!(block.contains("+línea 1"));
        assert_eq!(estimate_tokens(0), 0);
        assert_eq!(estimate_tokens(1), 1);
        assert_eq!(estimate_tokens(4), 1);
        assert_eq!(estimate_tokens(5), 2);
    }

    #[test]
    fn f_12_9_el_sistema_pide_bloques_de_commit_y_pr_detectables() {
        let p = PromptBuilder::chat(Some("arka"), vec![user("propón")], &[]);
        assert!(p.system.contains("```commit"));
        assert!(p.system.contains("```pr"));
        assert!(p.system.contains("guided wizard"));
    }

    #[test]
    fn f_07_3_parsea_propuesta_y_explicacion() {
        let (proposal, explanation) = parse_conflict_suggestion(
            "```rust\nlet x = 1;\n```\n---EXPLANATION---\nSe conserva el valor de main.",
        );
        assert_eq!(proposal, "let x = 1;");
        assert_eq!(explanation, "Se conserva el valor de main.");
        assert_eq!(
            parse_conflict_suggestion("sin separador\n"),
            ("sin separador".to_string(), String::new())
        );
        assert_eq!(
            parse_conflict_suggestion("  \n"),
            (String::new(), String::new())
        );
    }
}
