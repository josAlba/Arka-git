//! F-19 «Traer todos»: reparto de repositorios entre las tareas de fetch y resumen final.
//!
//! A6 (#412): el progreso vive fuera de las señales del componente para que las tareas sigan
//! y el resumen se avise aunque la pantalla de proyectos se desmonte durante el fetch.

/// Progreso compartido por las tareas de «Traer todos».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchAllRun {
    total: usize,
    next: usize,
    done: usize,
    ok: usize,
    errors: Vec<(String, String)>,
    summarized: bool,
}

/// Resultado de «Traer todos», que se avisa una sola vez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchAllSummary {
    pub ok: usize,
    /// `(nombre del repositorio, mensaje de error)`.
    pub errors: Vec<(String, String)>,
}

impl FetchAllRun {
    pub fn new(total: usize) -> Self {
        Self {
            total,
            next: 0,
            done: 0,
            ok: 0,
            errors: Vec::new(),
            summarized: false,
        }
    }

    /// Índice del siguiente repositorio a traer, o `None` si ya están todos repartidos.
    pub fn take_next(&mut self) -> Option<usize> {
        (self.next < self.total).then(|| {
            self.next += 1;
            self.next - 1
        })
    }

    /// Anota el resultado de un fetch; devuelve cuántos han terminado.
    pub fn record(&mut self, name: &str, result: Result<(), String>) -> usize {
        match result {
            Ok(()) => self.ok += 1,
            Err(message) => self.errors.push((name.to_string(), message)),
        }
        self.done += 1;
        self.done
    }

    /// Resumen cuando han terminado todos; solo la primera tarea que lo pide lo recibe.
    pub fn summary(&mut self) -> Option<FetchAllSummary> {
        if self.done < self.total || self.summarized {
            return None;
        }
        self.summarized = true;
        Some(FetchAllSummary {
            ok: self.ok,
            errors: self.errors.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_a6_reparte_cada_repositorio_una_sola_vez() {
        let mut run = FetchAllRun::new(2);
        assert_eq!(run.take_next(), Some(0));
        assert_eq!(run.take_next(), Some(1));
        assert_eq!(run.take_next(), None);
    }

    #[test]
    fn audit_a6_el_resumen_llega_una_vez_y_al_final() {
        let mut run = FetchAllRun::new(2);
        assert_eq!(run.record("a", Ok(())), 1);
        assert_eq!(run.summary(), None);
        assert_eq!(run.record("b", Err("sin red".into())), 2);
        assert_eq!(
            run.summary(),
            Some(FetchAllSummary {
                ok: 1,
                errors: vec![("b".into(), "sin red".into())],
            })
        );
        assert_eq!(run.summary(), None);
    }
}
