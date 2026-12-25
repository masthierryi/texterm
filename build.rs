//! Põe o ícone, o nome e a versão no executável do Windows.
//!
//! O Explorador e a barra de tarefas leem isso do próprio arquivo, então só dá para
//! gravar ao compilar. Nos outros sistemas não há o que fazer. Entra: o ícone de
//! `assets/logo`. Sai: um recurso ligado ao programa.

fn main() {
    println!("cargo:rerun-if-changed=assets/logo/logo.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/logo/logo.ico")
            .set("ProductName", "texterm")
            .set("FileDescription", "texterm")
            .compile()
            .expect("Failed to embed the Windows application icon");
    }
}
