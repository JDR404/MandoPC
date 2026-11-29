fn main() {
    slint_build::compile("ui/app.slint").expect("la interfaz no compila");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set("ProductName", "MandoPC");
        resource.set("FileDescription", "MandoPC - control del PC desde el movil");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=sin datos de version en el exe: {error}");
        }
    }
}
