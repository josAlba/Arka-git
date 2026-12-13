//! #361: pasos del flujo «Añadir repositorio» (botón + de las pestañas, `Ctrl/Cmd+T`, paleta e Inicio).

/// Qué muestra el flujo global: el menú de opciones o el wizard elegido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddRepoStep {
    /// Modal con las opciones (abrir, clonar, crear, escanear, SSH y recientes).
    Menu,
    /// Wizard de clonar (F-01.4).
    Clone,
    /// Wizard de inicializar (F-01.2); la carpeta inicial va aparte en el store.
    Init,
    /// Escanear una carpeta con repositorios (F-19).
    Scan,
}
