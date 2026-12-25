//! Tudo o que se desenha: painéis, janelas, o modo Fast e o leitor de PDF.
//!
//! É o quarto crate, sobre os outros três; o programa, em `src/`, junta as peças e
//! decide quando cada uma aparece. `ui::styles` diz como as peças se parecem, `ui`
//! as monta, `preview` desenha o documento sem compilar e `pdf_viewer` mostra o PDF.
pub use texterm_services::*;

pub mod emoji;
pub mod pdf_viewer;
pub mod preview;
pub mod ui;
