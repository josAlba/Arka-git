//! Biblioteca de prompts guardados con variables (F-12.8).

use arka_contract::ChatPromptDto;
use serde::{Deserialize, Serialize};

/// Variables que entiende la biblioteca. El resto se conserva tal cual.
pub const TEMPLATE_VARIABLES: [&str; 3] = ["diff", "branch", "commits"];

pub const BUILTIN_REVIEW_DIFF: &str = "builtin.review-diff";
pub const BUILTIN_WRITE_TESTS: &str = "builtin.write-tests";
pub const BUILTIN_SUMMARY: &str = "builtin.summarize-branch";

/// Prompt persistido: sin datos sensibles más allá del texto que escribe el usuario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPrompt {
    pub id: String,
    pub name: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptLibrary {
    pub prompts: Vec<SavedPrompt>,
}

fn builtin(id: &str, name: &str, body: &str) -> SavedPrompt {
    SavedPrompt {
        id: id.into(),
        name: name.into(),
        body: body.into(),
    }
}

impl Default for PromptLibrary {
    fn default() -> Self {
        Self {
            prompts: vec![
                builtin(
                    BUILTIN_REVIEW_DIFF,
                    "Revisa este diff",
                    "Revisa este diff y señala errores, riesgos y mejoras concretas. Si algo está bien, dilo brevemente.\n\n{{diff}}",
                ),
                builtin(
                    BUILTIN_WRITE_TESTS,
                    "Escribe tests para…",
                    "Escribe tests que cubran los cambios de este diff. Indica el archivo de test y el caso que prueba cada uno.\n\n{{diff}}",
                ),
                builtin(
                    BUILTIN_SUMMARY,
                    "Resume la rama",
                    "Resume en lenguaje llano los cambios de la rama {{branch}}. Destaca el objetivo, los riesgos y lo que falta por probar.\n\n{{commits}}",
                ),
            ],
        }
    }
}

impl PromptLibrary {
    pub fn empty() -> Self {
        Self {
            prompts: Vec::new(),
        }
    }

    pub fn find(&self, id: &str) -> Option<&SavedPrompt> {
        self.prompts.iter().find(|p| p.id == id)
    }

    /// Inserta o reemplaza un prompt. Devuelve el resultado guardado.
    pub fn upsert(&mut self, prompt: SavedPrompt) -> SavedPrompt {
        match self.prompts.iter_mut().find(|p| p.id == prompt.id) {
            Some(existing) => *existing = prompt.clone(),
            None => self.prompts.push(prompt.clone()),
        }
        prompt
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.prompts.len();
        self.prompts.retain(|p| p.id != id);
        self.prompts.len() != before
    }

    pub fn dtos(&self) -> Vec<ChatPromptDto> {
        self.prompts
            .iter()
            .map(|p| ChatPromptDto {
                id: p.id.clone(),
                name: p.name.clone(),
                body: p.body.clone(),
                builtin: is_builtin(&p.id),
            })
            .collect()
    }
}

pub fn is_builtin(id: &str) -> bool {
    matches!(
        id,
        BUILTIN_REVIEW_DIFF | BUILTIN_WRITE_TESTS | BUILTIN_SUMMARY
    )
}

/// Valida nombre/cuerpo y devuelve un error de dominio accionable.
pub fn validate_prompt(name: &str, body: &str) -> Result<(), (&'static str, &'static str)> {
    if name.trim().is_empty() {
        return Err(("prompt.name-required", "Ponle un nombre al prompt"));
    }
    if name.trim().chars().count() > 80 {
        return Err((
            "prompt.name-too-long",
            "El nombre no puede superar 80 caracteres",
        ));
    }
    if body.trim().is_empty() {
        return Err(("prompt.body-required", "El prompt no puede estar vacío"));
    }
    if body.chars().count() > 20_000 {
        return Err((
            "prompt.body-too-long",
            "El prompt es demasiado largo (máximo 20 000 caracteres)",
        ));
    }
    Ok(())
}

/// Sustituye `{{diff}}`, `{{branch}}` y `{{commits}}`; deja intactas las variables desconocidas.
pub fn render_template(body: &str, variables: &[(&str, &str)]) -> String {
    let mut out = body.to_string();
    for (name, value) in variables {
        out = out.replace(&format!("{{{{{name}}}}}"), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_12_8_incluye_tres_prompts_de_serie_editables() {
        let library = PromptLibrary::default();
        let dtos = library.dtos();
        assert_eq!(dtos.len(), 3);
        assert!(dtos.iter().all(|p| p.builtin));
        assert_eq!(dtos[0].name, "Revisa este diff");
        assert!(dtos[1].name.starts_with("Escribe tests"));
        assert!(dtos[2].name == "Resume la rama");
        assert!(dtos[2].body.contains("{{branch}}") && dtos[2].body.contains("{{commits}}"));
    }

    #[test]
    fn f_12_8_crear_editar_y_borrar() {
        let mut library = PromptLibrary::default();
        let created = library.upsert(SavedPrompt {
            id: "mio".into(),
            name: "Mi prompt".into(),
            body: "Hola {{diff}}".into(),
        });
        assert_eq!(library.prompts.len(), 4);
        assert!(!library.dtos()[3].builtin);
        let edited = library.upsert(SavedPrompt {
            id: "mio".into(),
            name: "Editado".into(),
            ..created
        });
        assert_eq!(edited.name, "Editado");
        assert_eq!(library.prompts.len(), 4);
        assert!(library.delete("mio"));
        assert!(!library.delete("mio"));
        assert_eq!(library.prompts.len(), 3);
        assert!(library.delete(BUILTIN_REVIEW_DIFF));
        assert!(!library.dtos().iter().any(|p| p.id == BUILTIN_REVIEW_DIFF));
    }

    #[test]
    fn f_12_8_valida_nombre_y_cuerpo() {
        assert_eq!(
            validate_prompt(" ", "x").unwrap_err().0,
            "prompt.name-required"
        );
        assert_eq!(
            validate_prompt("x", " ").unwrap_err().0,
            "prompt.body-required"
        );
        assert_eq!(
            validate_prompt(&"a".repeat(81), "x").unwrap_err().0,
            "prompt.name-too-long"
        );
        assert_eq!(
            validate_prompt("x", &"a".repeat(20_001)).unwrap_err().0,
            "prompt.body-too-long"
        );
        assert!(validate_prompt("Tests", "prueba {{diff}}").is_ok());
    }

    #[test]
    fn f_12_8_sustituye_solo_las_variables_conocidas() {
        let rendered = render_template(
            "{{branch}}:\n{{diff}}\n{{commits}}\n{{otra}}",
            &[
                ("diff", "+nuevo"),
                ("branch", "feature/x"),
                ("commits", "- feat: uno"),
            ],
        );
        assert_eq!(rendered, "feature/x:\n+nuevo\n- feat: uno\n{{otra}}");
    }
}
