fn main() {
    slint_build::compile("ui/app.slint").expect("la interfaz no compila");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Las DLL del arranque se buscan solo en System32 (0x800), nunca junto al programa: en
        // Descargas alguien podria haber dejado una falsa.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
            // advapi32 reenvia una funcion a cryptbase.dll, que se buscaria junto al programa antes
            // de llegar a main: se aplaza hasta despues de SetDefaultDllDirectories.
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:advapi32.dll");
            println!("cargo:rustc-link-arg-bins=delayimp.lib");
        }
        let mut resource = winresource::WindowsResource::new();
        resource.set("ProductName", "MandoPC");
        resource.set("FileDescription", "MandoPC - control del PC desde el movil");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=sin datos de version en el exe: {error}");
        }
    }
}
