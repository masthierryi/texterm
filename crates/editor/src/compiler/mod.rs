//! Do documento salvo ao PDF: escolher o motor, rodar, ler os erros, achar o lugar.
//!
//! `detect` decide com que programas, `runner` os roda, `build_state` publica o par
//! PDF e mapa sem que um substitua o outro pela metade, `diagnostics` traduz o
//! registro, e `synctex` e `remap` ligam cada ponto da página à linha do código.
pub mod alignment;
pub mod build_state;
pub mod detect;
pub mod diagnostics;
pub mod remap;
pub mod runner;
pub mod synctex;
