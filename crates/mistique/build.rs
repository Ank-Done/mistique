//! - Con `--features embebido`: recompila si cambia cualquier archivo de `templates/` o `static/`
//!   (los incrusta `src/activos.rs`), incluidos archivos nuevos.
//! - Para Windows: si hay `windres` (mingw-w64), agrega al .exe la versión y, si
//!   `MISTIQUE_ICONO` apunta a un .ico, el ícono. Sin `windres` simplemente se omite.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_EMBEBIDO").is_some() {
        println!("cargo:rerun-if-changed=templates");
        println!("cargo:rerun-if-changed=static");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        recurso_windows();
    }
}

fn recurso_windows() {
    println!("cargo:rerun-if-env-changed=MISTIQUE_ICONO");
    println!("cargo:rerun-if-env-changed=WINDRES");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".into());
    let mut n: Vec<u32> = version.split(['.', '-']).filter_map(|p| p.parse().ok()).take(3).collect();
    n.resize(4, 0);
    let coma = n.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let icono = std::env::var("MISTIQUE_ICONO").ok().map(PathBuf::from).filter(|p| p.is_file());
    let mut rc = String::new();
    if let Some(i) = &icono {
        println!("cargo:rerun-if-changed={}", i.display());
        rc.push_str(&format!("1 ICON \"{}\"\n", i.display().to_string().replace('\\', "/")));
    }
    rc.push_str(&format!(
        r#"1 VERSIONINFO
FILEVERSION {coma}
PRODUCTVERSION {coma}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "080A04B0"
    BEGIN
      VALUE "CompanyName", "Mistique"
      VALUE "FileDescription", "Mistique - cobro CoDi (modo local)"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "mistique"
      VALUE "OriginalFilename", "mistique.exe"
      VALUE "ProductName", "Mistique"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x080A, 1200
  END
END
"#
    ));
    let rc_ruta = out.join("mistique.rc");
    let obj = out.join("mistique-recurso.o");
    if std::fs::write(&rc_ruta, rc).is_err() {
        return;
    }
    let candidatos = [std::env::var("WINDRES").unwrap_or_default(), "x86_64-w64-mingw32-windres".into(), "windres".into()];
    for w in candidatos.iter().filter(|w| !w.is_empty()) {
        let ok = std::process::Command::new(w)
            .args(["--input-format=rc", "--output-format=coff", "-i"])
            .arg(&rc_ruta)
            .arg("-o")
            .arg(&obj)
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
            return;
        }
    }
    println!("cargo:warning=sin windres: el .exe queda sin ícono ni datos de versión");
}
