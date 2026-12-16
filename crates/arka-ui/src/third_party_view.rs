//! F-43: lógica pura de Ajustes → Software de terceros (se prueba en nativo).

use arka_contract::{ThirdPartyToolDto, ThirdPartyToolId};

/// Estado de una herramienta para su chip: `ok`, `danger` (obligatoria y ausente) o `warn`.
pub fn status_tone(tool: &ThirdPartyToolDto) -> &'static str {
    match (tool.installed, tool.required) {
        (true, _) => "ok",
        (false, true) => "danger",
        (false, false) => "warn",
    }
}

/// Herramientas que faltan, para el resumen de la cabecera.
pub fn missing(tools: &[ThirdPartyToolDto]) -> usize {
    tools.iter().filter(|t| !t.installed).count()
}

/// Id estable para clases CSS y el modo smoke.
pub fn tool_slug(id: ThirdPartyToolId) -> &'static str {
    match id {
        ThirdPartyToolId::Git => "git",
        ThirdPartyToolId::Gh => "gh",
        ThirdPartyToolId::Engram => "engram",
    }
}

/// Se muestran los métodos de instalación solo si falta la herramienta.
pub fn shows_install(tool: &ThirdPartyToolDto) -> bool {
    !tool.installed && !tool.install_methods.is_empty()
}

#[cfg(test)]
mod tests {
    use arka_contract::InstallMethodDto;

    use super::*;

    fn tool(id: ThirdPartyToolId, required: bool, installed: bool) -> ThirdPartyToolDto {
        ThirdPartyToolDto {
            id,
            name: String::new(),
            purpose: String::new(),
            required,
            installed,
            version: None,
            path: None,
            docs_url: String::new(),
            install_methods: vec![InstallMethodDto::default()],
        }
    }

    #[test]
    fn f_43_tono_segun_estado_y_obligatoriedad() {
        assert_eq!(status_tone(&tool(ThirdPartyToolId::Git, true, true)), "ok");
        assert_eq!(
            status_tone(&tool(ThirdPartyToolId::Git, true, false)),
            "danger"
        );
        assert_eq!(
            status_tone(&tool(ThirdPartyToolId::Engram, false, false)),
            "warn"
        );
    }

    #[test]
    fn f_43_cuenta_las_que_faltan_y_solo_entonces_ofrece_instalar() {
        let list = [
            tool(ThirdPartyToolId::Git, true, true),
            tool(ThirdPartyToolId::Gh, false, false),
            tool(ThirdPartyToolId::Engram, false, false),
        ];
        assert_eq!(missing(&list), 2);
        assert!(!shows_install(&list[0]));
        assert!(shows_install(&list[1]));
        let mut sin_metodos = tool(ThirdPartyToolId::Gh, false, false);
        sin_metodos.install_methods.clear();
        assert!(!shows_install(&sin_metodos));
        assert_eq!(tool_slug(ThirdPartyToolId::Engram), "engram");
    }
}
