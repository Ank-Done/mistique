//! Activos de la interfaz: plantillas (`templates/`) y archivos estáticos (`static/`).
//!
//! - Servidor / desarrollo (sin la característica `embebido`): se leen del disco, de
//!   `ASSETS_DIR`, y se recargan al vuelo.
//! - Escritorio (`--features embebido`): TODO lo que haya en `templates/` y `static/` al compilar
//!   queda dentro del binario (un solo archivo que se descarga y se ejecuta). Si además se define
//!   `ASSETS_DIR`, manda el disco: sirve para personalizar plantillas sin recompilar.
//!
//! `build.rs` le avisa a cargo que vuelva a compilar si cambia cualquier archivo de esas carpetas,
//! así las plantillas o estáticos nuevos que otros módulos agreguen entran solos.

use std::borrow::Cow;
use std::path::Path;

use axum::Router;
use minijinja::Environment;
use tower_http::services::ServeDir;

#[cfg(feature = "embebido")]
mod incrustados {
    use include_dir::{Dir, include_dir};
    pub static PLANTILLAS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/templates");
    pub static ESTATICOS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/static");
}

/// `true` si las plantillas y estáticos salen del propio binario.
#[cfg_attr(not(feature = "embebido"), allow(dead_code))]
pub fn embebidos() -> bool {
    cfg!(feature = "embebido") && std::env::var_os("ASSETS_DIR").is_none_or(|v| v.is_empty())
}

/// Instala el cargador de plantillas (disco o binario) en el entorno de minijinja.
pub fn cargar_plantillas(env: &mut Environment<'static>, assets: &Path) {
    #[cfg(feature = "embebido")]
    if embebidos() {
        env.set_loader(|nombre: &str| Ok(incrustados::PLANTILLAS.get_file(nombre).and_then(|f| f.contents_utf8()).map(str::to_string)));
        return;
    }
    env.set_loader(minijinja::path_loader(assets.join("templates")));
}

/// Servicio para `/static`: `ServeDir` sobre el disco o los archivos incrustados.
pub fn estaticos(assets: &Path) -> Router {
    #[cfg(feature = "embebido")]
    if embebidos() {
        return Router::new().route("/{*ruta}", axum::routing::get(incrustado));
    }
    Router::new().fallback_service(ServeDir::new(assets.join("static")))
}

/// Lee un archivo de `static/` (p. ej. `sw.js` o `manifest.webmanifest` para servirlo en la raíz)
/// de donde corresponda: binario o disco.
#[allow(dead_code)]
pub fn leer_estatico(assets: &Path, ruta: &str) -> Option<Cow<'static, [u8]>> {
    let ruta = ruta.trim_start_matches('/');
    if ruta.split(['/', '\\']).any(|p| p == "..") {
        return None;
    }
    #[cfg(feature = "embebido")]
    if embebidos() {
        return incrustados::ESTATICOS.get_file(ruta).map(|f| Cow::Borrowed(f.contents()));
    }
    std::fs::read(assets.join("static").join(ruta)).ok().map(Cow::Owned)
}

#[cfg(feature = "embebido")]
async fn incrustado(axum::extract::Path(ruta): axum::extract::Path<String>) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;
    match incrustados::ESTATICOS.get_file(&ruta) {
        Some(f) => {
            let tipo = mime_guess::from_path(&ruta).first_or_octet_stream();
            ([(header::CONTENT_TYPE, tipo.as_ref().to_string()), (header::CACHE_CONTROL, "public, max-age=3600".to_string())], f.contents()).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(all(test, feature = "embebido"))]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    #[test]
    fn todo_templates_y_static_quedan_incrustados() {
        // Cada archivo en disco al compilar debe estar en el binario (las carpetas las llenan varios módulos).
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        fn recorrer(base: &std::path::Path, dir: &std::path::Path, dentro: &include_dir::Dir<'static>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    recorrer(base, &p, dentro);
                } else {
                    let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                    let f = dentro.get_file(&rel).unwrap_or_else(|| panic!("falta incrustado: {rel}"));
                    assert_eq!(f.contents(), std::fs::read(&p).unwrap().as_slice(), "{rel} difiere");
                }
            }
        }
        recorrer(&raiz.join("templates"), &raiz.join("templates"), &super::incrustados::PLANTILLAS);
        recorrer(&raiz.join("static"), &raiz.join("static"), &super::incrustados::ESTATICOS);
    }

    #[tokio::test]
    async fn plantillas_y_estaticos_salen_del_binario() {
        assert!(super::embebidos());
        // El entorno de plantillas no necesita ninguna carpeta en disco.
        let env = crate::web::entorno(std::path::Path::new("/no/existe"));
        assert!(env.get_template("entrar.html").is_ok());
        assert!(env.get_template("no-existe.html").is_err());

        let app = super::estaticos(std::path::Path::new("/no/existe"));
        let r = app.clone().oneshot(Request::get("/mistique.css").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert!(r.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/css"));
        let r = app.clone().oneshot(Request::get("/favicon.svg").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.headers()[header::CONTENT_TYPE], "image/svg+xml");
        for malo in ["/nada.css", "/../templates/base.html", "/vendor/../../Cargo.toml"] {
            let r = app.clone().oneshot(Request::get(malo).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(r.status(), StatusCode::NOT_FOUND, "{malo}");
        }
        assert!(super::leer_estatico(std::path::Path::new("/no/existe"), "favicon.svg").is_some());
        assert!(super::leer_estatico(std::path::Path::new("/no/existe"), "../Cargo.toml").is_none());
    }
}
