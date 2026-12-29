//! Puts the icon, the name and the version in the Windows executable.
//!
//! Explorer and the taskbar read this from the file itself, so it can only be written
//! while compiling. On the other systems there is nothing to do. In: the icon of
//! `assets/logo`. Out: a resource linked to the program.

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
