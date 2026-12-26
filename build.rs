//! Rassemble les sons de `assets/voix` et, sous Windows, inscrit l'icône et la
//! version dans l'exécutable.

use std::path::Path;
use std::{env, fs};

/// Écrit la table des sons embarqués, triée par nom.
fn voices() {
    println!("cargo:rerun-if-changed=assets/voix");
    let root = env::var("CARGO_MANIFEST_DIR").expect("dossier du projet");
    let dir = Path::new(&root).join("assets/voix");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("assets/voix")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| Some(n.strip_suffix(".ogg")?.to_owned()))
        .collect();
    names.sort();
    let mut code = String::from("static CLIPS: &[(&str, &[u8])] = &[\n");
    for n in names {
        let path = dir.join(format!("{n}.ogg"));
        code += &format!("    ({n:?}, include_bytes!({path:?})),\n");
    }
    code += "];\n";
    let out = env::var("OUT_DIR").expect("dossier de sortie");
    fs::write(Path::new(&out).join("voix.rs"), code).expect("table des sons");
}

fn main() {
    voices();
    println!("cargo:rerun-if-changed=packaging/windows/schola-sumeriana.ico");
    // La cible compte, et non la machine qui compile : on peut compiler depuis Linux.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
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
