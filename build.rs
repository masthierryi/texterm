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
