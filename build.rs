fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "texterm")
            .set("FileDescription", "texterm")
            .compile()
            .expect("Failed to embed the Windows application icon");
    }
}
