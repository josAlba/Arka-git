//! Lógica pura del chat (F-12.7/F-12.9): bloques de Markdown, comandos git y propuestas.
//!
//! Se prueba en nativo (`cargo test -p arka-ui`); la vista solo pinta el resultado.

/// Trozo de una respuesta del asistente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatSegment {
    Text(String),
    Code { lang: String, body: String },
}

/// Separa texto y bloques de código (```). Un bloque sin cerrar se conserva hasta el final.
pub fn parse_markdown(text: &str) -> Vec<ChatSegment> {
    let mut segments = Vec::new();
    let mut text_buf = String::new();
    let mut code_buf = String::new();
    let mut lang = String::new();
    let mut in_code = false;

    let push_text = |segments: &mut Vec<ChatSegment>, buf: &mut String| {
        if !buf.trim().is_empty() {
            segments.push(ChatSegment::Text(buf.trim().to_string()));
        }
        buf.clear();
    };

    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if in_code {
                segments.push(ChatSegment::Code {
                    lang: lang.clone(),
                    body: code_buf.trim_end().to_string(),
                });
                code_buf.clear();
                lang.clear();
                in_code = false;
            } else {
                push_text(&mut segments, &mut text_buf);
                lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
        } else {
            text_buf.push_str(line);
            text_buf.push('\n');
        }
    }
    if in_code {
        segments.push(ChatSegment::Code {
            lang,
            body: code_buf.trim_end().to_string(),
        });
    } else {
        push_text(&mut segments, &mut text_buf);
    }
    segments
}

/// Operación segura a la que se puede asociar un comando propuesto por la IA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandKind {
    Fetch,
    Pull { rebase: bool },
    Push { set_upstream: bool },
    Checkout { reference: String },
    Merge,
    Rebase,
    Reset { target: Option<String> },
    Stash { include_untracked: bool },
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatCommand {
    pub raw: String,
    pub kind: CommandKind,
}

impl ChatCommand {
    /// Los comandos que tienen un wizard propio se abren en él; nunca se ejecutan a ciegas.
    pub fn has_wizard(&self) -> bool {
        matches!(
            self.kind,
            CommandKind::Merge | CommandKind::Rebase | CommandKind::Reset { .. }
        )
    }

    pub fn label(&self) -> &'static str {
        match self.kind {
            CommandKind::Fetch => "Traer",
            CommandKind::Pull { .. } => "Actualizar",
            CommandKind::Push { .. } => "Publicar",
            CommandKind::Checkout { .. } => "Cambiar de rama",
            CommandKind::Merge => "Fusionar",
            CommandKind::Rebase => "Rebase",
            CommandKind::Reset { .. } => "Reset",
            CommandKind::Stash { .. } => "Stash",
            CommandKind::Other => "Revisar",
        }
    }
}

/// Extrae las líneas `git …` de un bloque de comandos.
pub fn commands_in_block(body: &str) -> Vec<ChatCommand> {
    body.lines()
        .map(str::trim)
        .map(|l| l.strip_prefix("$ ").unwrap_or(l))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| l == &"git" || l.starts_with("git "))
        .map(|raw| ChatCommand {
            raw: raw.to_string(),
            kind: classify(raw),
        })
        .collect()
}

fn has_flag(flags: &[&str], names: &[&str]) -> bool {
    flags.iter().any(|f| names.contains(f))
}

/// Clasificación conservadora: solo se ofrece un wizard cuando no hay ambigüedad.
pub fn classify(raw: &str) -> CommandKind {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.first() != Some(&"git") || tokens.len() < 2 || tokens[1].starts_with('-') {
        return CommandKind::Other;
    }
    let sub = tokens[1];
    let rest = &tokens[2..];
    let flags: Vec<&str> = rest
        .iter()
        .copied()
        .filter(|t| t.starts_with('-'))
        .collect();
    let args: Vec<&str> = rest
        .iter()
        .copied()
        .filter(|t| !t.starts_with('-'))
        .collect();
    match sub {
        // Solo se ejecuta si el comando es exactamente el que entiende el handler.
        "fetch" if rest.is_empty() => CommandKind::Fetch,
        "pull" if args.is_empty() && flags.iter().all(|f| matches!(*f, "--rebase" | "-r")) => {
            CommandKind::Pull {
                rebase: has_flag(&flags, &["--rebase", "-r"]),
            }
        }
        "push"
            if args.is_empty() && flags.iter().all(|f| matches!(*f, "-u" | "--set-upstream")) =>
        {
            CommandKind::Push {
                set_upstream: has_flag(&flags, &["-u", "--set-upstream"]),
            }
        }
        "checkout" | "switch" if flags.is_empty() && args.len() == 1 => CommandKind::Checkout {
            reference: args[0].to_string(),
        },
        "merge" if flags.is_empty() && args.len() == 1 => CommandKind::Merge,
        "rebase"
            if args.len() <= 1 && flags.iter().all(|f| matches!(*f, "-i" | "--interactive")) =>
        {
            CommandKind::Rebase
        }
        "reset" => CommandKind::Reset {
            target: args.first().map(|s| (*s).to_string()),
        },
        "stash"
            if (args.is_empty() || (args.len() == 1 && matches!(args[0], "push" | "save")))
                && flags
                    .iter()
                    .all(|f| matches!(*f, "-u" | "--include-untracked")) =>
        {
            CommandKind::Stash {
                include_untracked: has_flag(&flags, &["-u", "--include-untracked"]),
            }
        }
        _ => CommandKind::Other,
    }
}

/// Mensaje de commit propuesto: primera línea = resumen, resto = cuerpo.
pub fn commit_proposal(body: &str) -> (String, String) {
    let mut lines = body
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .map(|l| l.trim_end());
    let title = lines
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\'' | '`'))
        .trim()
        .to_string();
    let rest = lines.collect::<Vec<_>>().join("\n");
    (title, rest.trim().to_string())
}

/// Título y cuerpo propuestos para una PR.
pub fn pull_request_proposal(body: &str) -> (String, String) {
    let mut lines = body
        .lines()
        .skip_while(|l| l.trim().is_empty())
        .map(|l| l.trim_end());
    let mut title = lines.next().unwrap_or_default().trim().to_string();
    for prefix in ["title:", "título:", "titulo:"] {
        if title.to_lowercase().starts_with(prefix) {
            title = title[prefix.len()..].trim().to_string();
        }
    }
    title = title
        .trim_matches(|c| matches!(c, '"' | '\'' | '`'))
        .trim()
        .to_string();
    let rest = lines.collect::<Vec<_>>().join("\n");
    (title, rest.trim().to_string())
}

/// Ventana de contexto aproximada para el indicador circular del chat.
///
/// Es una estimación local por familia de modelo; si el proveedor no expone la ventana
/// real, 128k es un valor conservador y visible en el tooltip.
pub fn context_limit_for_model(model: &str) -> u64 {
    let model = model.to_ascii_lowercase();
    if model.contains("claude")
        || model.contains("o1")
        || model.contains("o3")
        || model.contains("o4")
    {
        200_000
    } else if model.contains("gemini") || model.contains("gpt-4.1") || model.contains("gpt-5") {
        1_000_000
    } else {
        128_000
    }
}

/// Estimación de tokens usada solo para el indicador visual (≈ 4 caracteres por token).
pub fn estimate_tokens(text: &str) -> u64 {
    (text.chars().count() as u64).div_ceil(4).max(1)
}

/// Nombre y email con los que se dibuja el avatar del usuario en el chat (componente `Avatar`, como en el
/// historial): la identidad git efectiva del repositorio (`user.name`/`user.email`). Sin nombre se usa la parte
/// local del email; sin identidad, `fallback` (p. ej. «Tú»).
pub fn chat_user(
    name: Option<&str>,
    email: Option<&str>,
    fallback: &str,
) -> (String, Option<String>) {
    let clean = |s: Option<&str>| {
        s.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let email = clean(email);
    let name = clean(name)
        .or_else(|| {
            email
                .as_deref()
                .and_then(|e| e.split('@').next())
                .filter(|l| !l.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| fallback.to_string());
    (name, email)
}

/// Tecla pulsada en el cuadro de mensaje del chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComposerKey<'a> {
    pub key: &'a str,
    pub shift: bool,
    /// Composición de un IME en curso (`KeyboardEvent.isComposing`): Enter confirma el carácter.
    pub composing: bool,
}

/// ¿Esta tecla envía el mensaje? Enter envía; Shift+Enter inserta un salto de línea; nunca durante una
/// composición IME ni con una petición en curso (`can_send` = hay texto y no se está generando).
pub fn composer_sends(k: ComposerKey<'_>, can_send: bool) -> bool {
    k.key == "Enter" && !k.shift && !k.composing && can_send
}

/// Qué debe hacer la vista tras recibir un fragmento del streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlushPlan {
    /// Repintar ya (`flush`).
    Now,
    /// Programar un repintado dentro de estos milisegundos.
    After(u64),
    /// Ya hay un repintado programado.
    Wait,
}

/// #335: acumula el texto del streaming sin reactividad y limita los repintados (y con ellos el
/// parseo de Markdown y las copias del texto) a uno cada `interval_ms` como mucho.
#[derive(Debug, Default)]
pub struct StreamThrottle {
    text: String,
    interval_ms: u64,
    last_flush: Option<u64>,
    dirty: bool,
    timer_pending: bool,
}

impl StreamThrottle {
    pub fn new(interval_ms: u64) -> Self {
        Self {
            interval_ms,
            ..Self::default()
        }
    }

    /// Añade un fragmento y dice si hay que repintar ahora, más tarde o nada.
    pub fn push(&mut self, chunk: &str, now_ms: u64) -> FlushPlan {
        self.text.push_str(chunk);
        self.dirty = true;
        let elapsed = self.last_flush.map(|t| now_ms.saturating_sub(t));
        match elapsed {
            None => FlushPlan::Now,
            Some(e) if e >= self.interval_ms => FlushPlan::Now,
            Some(_) if self.timer_pending => FlushPlan::Wait,
            Some(e) => {
                self.timer_pending = true;
                FlushPlan::After(self.interval_ms - e)
            }
        }
    }

    /// Copia del texto para pintarlo, solo si cambió desde el último repintado.
    pub fn flush(&mut self, now_ms: u64) -> Option<String> {
        self.timer_pending = false;
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        self.last_flush = Some(now_ms);
        Some(self.text.clone())
    }

    /// Texto completo al terminar el stream; deja el acumulador vacío.
    pub fn finish(&mut self) -> String {
        let interval_ms = self.interval_ms;
        std::mem::replace(self, Self::new(interval_ms)).text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simula la vista: repinta (y parsea) al flush inmediato, al vencer el temporizador o al terminar.
    struct FakeView {
        throttle: StreamThrottle,
        timer_at: Option<u64>,
        renders: usize,
        copied: usize,
        shown: String,
    }

    impl FakeView {
        fn new() -> Self {
            Self {
                throttle: StreamThrottle::new(50),
                timer_at: None,
                renders: 0,
                copied: 0,
                shown: String::new(),
            }
        }

        fn render(&mut self, now: u64) {
            if let Some(text) = self.throttle.flush(now) {
                self.renders += 1;
                self.copied += text.len();
                let _ = parse_markdown(&text);
                self.shown = text;
            }
        }

        fn chunk(&mut self, chunk: &str, now: u64) {
            if self.timer_at.is_some_and(|at| now >= at) {
                self.timer_at = None;
                self.render(now);
            }
            match self.throttle.push(chunk, now) {
                FlushPlan::Now => self.render(now),
                FlushPlan::After(ms) => self.timer_at = Some(now + ms),
                FlushPlan::Wait => {}
            }
        }
    }

    #[test]
    fn f_12_7_streaming_de_500_chunks_no_repinta_por_chunk() {
        let mut view = FakeView::new();
        let chunk = "palabra ";
        for i in 0..500u64 {
            view.chunk(chunk, i * 2);
        }
        let full = view.throttle.finish();

        // 1000 ms a 50 ms por repintado: ~20 parseos, no 500.
        assert!(view.renders <= 22, "repintados: {}", view.renders);
        // Copias acotadas por repintados × tamaño, no cuadráticas en el número de chunks.
        let naive: usize = (1..=500).map(|k| k * chunk.len()).sum();
        assert!(
            view.copied * 10 < naive,
            "copiado {} vs {naive}",
            view.copied
        );
        assert_eq!(full, chunk.repeat(500));
    }

    #[test]
    fn f_12_7_el_primer_chunk_se_pinta_y_los_siguientes_esperan_al_temporizador() {
        let mut t = StreamThrottle::new(50);
        assert_eq!(t.push("a", 1000), FlushPlan::Now);
        assert_eq!(t.flush(1000).as_deref(), Some("a"));
        assert_eq!(t.push("b", 1010), FlushPlan::After(40));
        assert_eq!(t.push("c", 1020), FlushPlan::Wait);
        assert_eq!(t.flush(1050).as_deref(), Some("abc"));
        assert_eq!(t.flush(1060), None, "sin cambios no se repinta");
        assert_eq!(t.push("d", 1200), FlushPlan::Now);
    }

    #[test]
    fn f_12_7_terminar_devuelve_todo_el_texto_aunque_no_se_haya_pintado() {
        let mut t = StreamThrottle::new(50);
        t.push("hola ", 0);
        t.flush(0);
        t.push("mundo", 10);
        assert_eq!(t.finish(), "hola mundo");
        assert_eq!(t.flush(100), None);
    }

    fn key(key: &str, shift: bool, composing: bool) -> ComposerKey<'_> {
        ComposerKey {
            key,
            shift,
            composing,
        }
    }

    #[test]
    fn avatar_del_usuario_con_la_identidad_git() {
        use crate::format::initials;
        let (name, email) = chat_user(Some("Ana Pruebas"), Some("ana@e2e.test"), "Tú");
        assert_eq!(
            (name.as_str(), email.as_deref()),
            ("Ana Pruebas", Some("ana@e2e.test"))
        );
        assert_eq!(initials(&name), "AP", "no la «T» de «Tú»");
        let (name, _) = chat_user(Some("  "), Some("ana@e2e.test"), "Tú");
        assert_eq!(name, "ana");
        assert_eq!(chat_user(None, Some(" "), "Tú"), ("Tú".into(), None));
    }

    #[test]
    fn enter_envia_y_shift_enter_hace_salto_de_linea() {
        assert!(composer_sends(key("Enter", false, false), true));
        assert!(!composer_sends(key("Enter", true, false), true));
        assert!(!composer_sends(key("a", false, false), true));
    }

    #[test]
    fn enter_no_envia_durante_ime_ni_con_peticion_en_curso() {
        assert!(!composer_sends(key("Enter", false, true), true));
        assert!(
            !composer_sends(key("Enter", false, false), false),
            "vacío o generando"
        );
    }

    #[test]
    fn separa_texto_y_bloques_de_codigo() {
        let text = "Mira:\n\n```bash\ngit fetch\n```\n\nY el mensaje:\n\n```commit\nfeat: algo\n\n- detalle\n```\n";
        let segments = parse_markdown(text);
        assert_eq!(segments.len(), 4);
        assert_eq!(segments[0], ChatSegment::Text("Mira:".into()));
        assert_eq!(
            segments[1],
            ChatSegment::Code {
                lang: "bash".into(),
                body: "git fetch".into()
            }
        );
        assert_eq!(segments[2], ChatSegment::Text("Y el mensaje:".into()));
        assert_eq!(
            segments[3],
            ChatSegment::Code {
                lang: "commit".into(),
                body: "feat: algo\n\n- detalle".into()
            }
        );
    }

    #[test]
    fn conserva_un_bloque_sin_cerrar_y_el_lenguaje_en_minusculas() {
        let segments = parse_markdown("```BASH\ngit pull\n");
        assert_eq!(
            segments,
            vec![ChatSegment::Code {
                lang: "bash".into(),
                body: "git pull".into()
            }]
        );
        assert!(parse_markdown("   ").is_empty());
    }

    #[test]
    fn extrae_solo_comandos_git_y_suaviza_el_prompt() {
        let commands = commands_in_block(
            "$ git fetch\n# ignora esto\necho hola\ngit switch feature/x\n  git log\n",
        );
        assert_eq!(commands.len(), 3);
        assert_eq!(commands[0].raw, "git fetch");
        assert_eq!(commands[0].kind, CommandKind::Fetch);
        assert_eq!(
            commands[1].kind,
            CommandKind::Checkout {
                reference: "feature/x".into()
            }
        );
        assert_eq!(commands[2].kind, CommandKind::Other);
        assert!(commands.iter().all(|c| !c.has_wizard()));
    }

    #[test]
    fn clasifica_de_forma_conservadora_las_operaciones_seguras() {
        assert_eq!(
            classify("git pull --rebase"),
            CommandKind::Pull { rebase: true }
        );
        assert_eq!(
            classify("git push -u"),
            CommandKind::Push { set_upstream: true }
        );
        assert_eq!(classify("git merge feature/x"), CommandKind::Merge);
        assert!(
            ChatCommand {
                raw: "git merge feature/x".into(),
                kind: classify("git merge feature/x")
            }
            .has_wizard()
        );
        assert_eq!(classify("git rebase -i HEAD~3"), CommandKind::Rebase);
        assert_eq!(
            classify("git reset --hard HEAD~1"),
            CommandKind::Reset {
                target: Some("HEAD~1".into())
            }
        );
        assert_eq!(
            classify("git stash push -u"),
            CommandKind::Stash {
                include_untracked: true
            }
        );
        for bad in [
            "git checkout -b nueva",
            "git checkout -- archivo",
            "git merge --no-ff feature/x",
            "git switch -c nueva",
            "git stash pop",
            "git fetch --all",
            "git pull origin main",
            "git push --force",
            "git stash push -m hola",
            "gh pr create",
            "git",
            "git -C /r fetch",
            "git rebase --abort",
        ] {
            assert_eq!(classify(bad), CommandKind::Other, "{bad}");
        }
    }

    #[test]
    fn f_130_estima_la_ventana_de_contexto_para_el_indicador() {
        assert_eq!(context_limit_for_model("claude-sonnet-4"), 200_000);
        assert_eq!(context_limit_for_model("gemini-2.5-pro"), 1_000_000);
        assert_eq!(context_limit_for_model("gpt-4o"), 128_000);
        assert_eq!(context_limit_for_model("modelo-desconocido"), 128_000);
        assert_eq!(estimate_tokens("12345678"), 2);
        assert_eq!(estimate_tokens(""), 1);
    }

    #[test]
    fn detecta_mensajes_de_commit_y_pr() {
        assert_eq!(
            commit_proposal("\n\"feat(ui): añade panel\"\n\n- Detalle\n"),
            ("feat(ui): añade panel".into(), "- Detalle".into())
        );
        assert_eq!(
            pull_request_proposal("Título: Añade login\n\nCuerpo de la PR\n"),
            ("Añade login".into(), "Cuerpo de la PR".into())
        );
        assert_eq!(commit_proposal("   "), (String::new(), String::new()));
    }
}
