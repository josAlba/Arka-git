//! F-43: catálogo de software de terceros y cómo instalarlo en cada sistema.
//!
//! Dominio puro: qué herramientas necesita Arka, para qué, cómo se detecta su versión y qué
//! métodos de instalación existen por sistema operativo. La detección y la ejecución viven en
//! `arka-infra`.

use arka_contract::ThirdPartyToolId;

/// Sistema operativo para el que se calcula el catálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Linux,
    Windows,
}

/// Una forma de instalar una herramienta: programa y argumentos (nunca una línea de shell).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallMethod {
    pub id: &'static str,
    pub label: &'static str,
    pub program: &'static str,
    pub args: Vec<&'static str>,
    /// Necesita `sudo`/administrador: Arka nunca lo ejecuta, solo lo muestra.
    pub privileged: bool,
}

impl InstallMethod {
    fn new(
        id: &'static str,
        label: &'static str,
        program: &'static str,
        args: &[&'static str],
    ) -> Self {
        Self {
            id,
            label,
            program,
            args: args.to_vec(),
            privileged: false,
        }
    }

    fn privileged(mut self) -> Self {
        self.privileged = true;
        self
    }

    /// Comando legible para copiar en una terminal.
    pub fn command(&self) -> String {
        let mut parts = Vec::with_capacity(self.args.len() + 2);
        if self.privileged {
            parts.push("sudo");
        }
        parts.push(self.program);
        parts.extend(self.args.iter().copied());
        parts.join(" ")
    }
}

/// Herramienta externa conocida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSpec {
    pub id: ThirdPartyToolId,
    pub name: &'static str,
    pub purpose: &'static str,
    pub required: bool,
    /// Nombre del ejecutable.
    pub binary: &'static str,
    /// Argumentos para obtener la versión.
    pub version_args: &'static [&'static str],
    pub docs_url: &'static str,
    pub methods: Vec<InstallMethod>,
}

impl ToolSpec {
    pub fn method(&self, id: &str) -> Option<&InstallMethod> {
        self.methods.iter().find(|m| m.id == id)
    }
}

const ENGRAM_GO: &str = "github.com/Gentleman-Programming/engram/v3/cmd/engram@latest";

/// Catálogo de herramientas para `os`, en orden de presentación.
pub fn catalog(os: Os) -> Vec<ToolSpec> {
    vec![git(os), gh(os), engram(os)]
}

/// Busca una herramienta del catálogo.
pub fn find(os: Os, id: ThirdPartyToolId) -> Option<ToolSpec> {
    catalog(os).into_iter().find(|t| t.id == id)
}

fn brew(args: &[&'static str]) -> InstallMethod {
    InstallMethod::new("brew", "Homebrew", "brew", args)
}

fn winget(package: &'static str) -> InstallMethod {
    InstallMethod::new(
        "winget",
        "winget",
        "winget",
        &["install", "--id", package, "-e", "--source", "winget"],
    )
}

fn git(os: Os) -> ToolSpec {
    let methods = match os {
        Os::MacOs => vec![
            InstallMethod::new(
                "xcode",
                "Xcode Command Line Tools",
                "xcode-select",
                &["--install"],
            ),
            brew(&["install", "git"]),
        ],
        Os::Linux => vec![
            InstallMethod::new("apt", "APT (Debian/Ubuntu)", "apt", &["install", "git"])
                .privileged(),
            InstallMethod::new("dnf", "DNF (Fedora)", "dnf", &["install", "git"]).privileged(),
            brew(&["install", "git"]),
        ],
        Os::Windows => vec![winget("Git.Git")],
    };
    ToolSpec {
        id: ThirdPartyToolId::Git,
        name: "Git",
        purpose: "Motor de todas las operaciones de control de versiones.",
        required: true,
        binary: "git",
        version_args: &["--version"],
        docs_url: "https://git-scm.com/downloads",
        methods,
    }
}

fn gh(os: Os) -> ToolSpec {
    let methods = match os {
        Os::MacOs => vec![brew(&["install", "gh"])],
        Os::Linux => vec![
            brew(&["install", "gh"]),
            InstallMethod::new("dnf", "DNF (Fedora)", "dnf", &["install", "gh"]).privileged(),
            InstallMethod::new("apt", "APT (Debian/Ubuntu)", "apt", &["install", "gh"])
                .privileged(),
        ],
        Os::Windows => vec![winget("GitHub.cli")],
    };
    ToolSpec {
        id: ThirdPartyToolId::Gh,
        name: "GitHub CLI (gh)",
        purpose: "Pull requests, issues, Actions y repositorios de GitHub.",
        required: false,
        binary: "gh",
        version_args: &["--version"],
        docs_url: "https://cli.github.com",
        methods,
    }
}

fn engram(os: Os) -> ToolSpec {
    let go = InstallMethod::new("go", "Go (go install)", "go", &["install", ENGRAM_GO]);
    let methods = match os {
        Os::MacOs | Os::Linux => vec![brew(&["install", "gentleman-programming/tap/engram"]), go],
        Os::Windows => vec![go],
    };
    ToolSpec {
        id: ThirdPartyToolId::Engram,
        name: "Engram",
        purpose: "Memoria persistente para agentes de IA: la vista Herramientas → Engram y las \
                  herramientas mem_* del MCP de Arka.",
        required: false,
        binary: "engram",
        version_args: &["version"],
        docs_url: "https://github.com/Gentleman-Programming/engram/blob/main/docs/INSTALLATION.md",
        methods,
    }
}

/// Extrae la versión de la salida de `--version` (`git version 2.43.0` → `2.43.0`,
/// `gh version 2.45.0 (2024-03-04)` → `2.45.0`, `engram v3.7.2` → `3.7.2`).
pub fn parse_version(output: &str) -> Option<String> {
    output
        .lines()
        .next()?
        .split_whitespace()
        .map(|token| token.trim_start_matches('v'))
        .find(|token| token.starts_with(|c: char| c.is_ascii_digit()) && token.contains('.'))
        .map(|token| token.trim_end_matches([',', ';']).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_43_el_catalogo_tiene_git_gh_y_engram_en_todos_los_sistemas() {
        for os in [Os::MacOs, Os::Linux, Os::Windows] {
            let ids: Vec<_> = catalog(os).iter().map(|t| t.id).collect();
            assert_eq!(
                ids,
                [
                    ThirdPartyToolId::Git,
                    ThirdPartyToolId::Gh,
                    ThirdPartyToolId::Engram
                ]
            );
            for tool in catalog(os) {
                assert!(
                    !tool.methods.is_empty(),
                    "{:?} sin métodos en {os:?}",
                    tool.id
                );
                assert!(tool.docs_url.starts_with("https://"));
            }
        }
        assert!(find(Os::Linux, ThirdPartyToolId::Git).unwrap().required);
        assert!(!find(Os::Linux, ThirdPartyToolId::Engram).unwrap().required);
    }

    #[test]
    fn f_43_engram_se_instala_con_el_tap_de_homebrew_o_go_install() {
        let mac = find(Os::MacOs, ThirdPartyToolId::Engram).unwrap();
        assert_eq!(
            mac.method("brew").unwrap().command(),
            "brew install gentleman-programming/tap/engram"
        );
        assert_eq!(
            mac.method("go").unwrap().command(),
            "go install github.com/Gentleman-Programming/engram/v3/cmd/engram@latest"
        );
        let windows = find(Os::Windows, ThirdPartyToolId::Engram).unwrap();
        assert!(windows.method("brew").is_none());
        assert!(windows.method("go").is_some());
    }

    #[test]
    fn f_43_los_metodos_con_privilegios_muestran_sudo() {
        let linux = find(Os::Linux, ThirdPartyToolId::Gh).unwrap();
        let apt = linux.method("apt").unwrap();
        assert!(apt.privileged);
        assert_eq!(apt.command(), "sudo apt install gh");
        assert!(!linux.method("brew").unwrap().privileged);
        let windows = find(Os::Windows, ThirdPartyToolId::Gh).unwrap();
        assert_eq!(
            windows.method("winget").unwrap().command(),
            "winget install --id GitHub.cli -e --source winget"
        );
    }

    #[test]
    fn f_43_extrae_la_version_de_salidas_reales() {
        assert_eq!(
            parse_version("git version 2.43.0\n").as_deref(),
            Some("2.43.0")
        );
        assert_eq!(
            parse_version("git version 2.39.3 (Apple Git-146)").as_deref(),
            Some("2.39.3")
        );
        assert_eq!(
            parse_version(
                "gh version 2.45.0 (2024-03-04)\nhttps://github.com/cli/cli/releases/tag/v2.45.0"
            )
            .as_deref(),
            Some("2.45.0")
        );
        assert_eq!(parse_version("engram 3.7.2").as_deref(), Some("3.7.2"));
        assert_eq!(parse_version("engram v3.7.2").as_deref(), Some("3.7.2"));
        assert_eq!(
            parse_version("git version 2.47.1.windows.2").as_deref(),
            Some("2.47.1.windows.2")
        );
        assert_eq!(parse_version("engram dev"), None);
        assert_eq!(parse_version(""), None);
    }
}
