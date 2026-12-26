//! Sous Windows, inscrit l'icône et la version dans l'exécutable.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/schola-sumeriana.ico");
    // La cible compte, et non la machine qui compile : on peut compiler depuis Linux.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("packaging/windows/schola-sumeriana.ico")
        .set("ProductName", "Schola Sumeriana")
        .set("FileDescription", "Schola Sumeriana")
        .set_language(0x040C);
    if let Err(e) = resource.compile() {
        // Sans compilateur de ressources, le programme marche quand même.
        println!("cargo:warning=icône Windows non intégrée : {e}");
    }
}
