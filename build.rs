fn main() {
    println!("cargo:rerun-if-changed=assets/sonvyr.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        if let Some(rc) = std::env::var_os("RC")
            && let Some(parent) = std::path::Path::new(&rc).parent()
        {
            resource.set_toolkit_path(&parent.to_string_lossy());
        }
        resource.set_icon("assets/sonvyr.ico");
        resource.set("ProductName", "Sonvyr");
        resource.set("FileDescription", "Sonvyr Music Desktop");
        resource.compile().expect("Windows application resources");
    }
}
