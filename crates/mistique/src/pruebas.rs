//! Ayudas para pruebas: estado con SQLite en memoria, datos demo y sin llave de pey
//! (ninguna prueba llama a la API real).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::config::Config;
use crate::state::AppState;

pub fn config() -> Config {
    Config {
        pey_api_key: String::new(),
        pey_webhook_secret: "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw".into(),
        pey_base_url: "http://127.0.0.1:9".into(),
        public_url: "http://localhost:8080".into(),
        data_dir: std::env::temp_dir().join(format!("mistique-test-{}", ulid::Ulid::new())),
        assets_dir: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        descargas_dir: std::env::temp_dir().join(format!("mistique-sin-descargas-{}", ulid::Ulid::new())),
        medios_dir: std::env::temp_dir().join(format!("mistique-sin-medios-{}", ulid::Ulid::new())),
        session_secret: b"0123456789abcdef0123456789abcdef".to_vec(),
        demo_usuario: "jurado".into(),
        demo_clave: "clave-jurado".into(),
        admin_clave: "clave-admin".into(),
        limite_pn_dia: 60,
        limite_cobros_hora: 1000,
        port: 0,
        cookie_secure: false,
        modo_local: false,
        spei_directo: None,
    }
}

pub async fn estado() -> AppState {
    estado_con(config()).await
}

/// Igual que `estado`, con una configuración a la medida (p. ej. el modo SPEI directo encendido).
pub async fn estado_con(cfg: Config) -> AppState {
    let db = crate::conectar("sqlite::memory:").await.expect("db");
    crate::demo::sembrar(&db).await.expect("demo");
    crate::modulos::mapa::sembrar(&db).await.expect("mapa");
    crate::demo::usuarios_demo(&db).await.expect("usuarios");
    let (tx, _) = tokio::sync::broadcast::channel(64);
    AppState {
        pey: crate::pey::Pey::new(&cfg.pey_base_url, &cfg.pey_api_key),
        tpl: Arc::new(crate::web::entorno(&cfg.assets_dir)),
        cfg: Arc::new(cfg),
        db,
        eventos: tx,
        limites: Arc::new(Mutex::new(HashMap::new())),
    }
}

/// Cookie de sesión válida para el rol dado, y su token CSRF.
pub fn cookie(st: &AppState, rol: &str) -> (String, String) {
    let v = crate::auth::emitir(&st.cfg.session_secret, rol, chrono::Utc::now().timestamp());
    let s = crate::auth::leer(&st.cfg.session_secret, &v, chrono::Utc::now().timestamp()).expect("sesión");
    (format!("mistique_sesion={v}"), s.csrf)
}

#[cfg(test)]
mod paginas {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    async fn get(st: &crate::state::AppState, url: &str, rol: &str) -> (StatusCode, String) {
        let (cookie, _) = super::cookie(st, rol);
        let r = crate::app(st.clone())
            .oneshot(Request::get(url).header("cookie", cookie).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let s = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
        (s, String::from_utf8_lossy(&b).to_string())
    }

    #[tokio::test]
    async fn paginas_nucleo_en_todas_las_formas() {
        let st = super::estado().await;
        let (s, b) = get(&st, "/", "jurado").await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b.contains("Hospital Valle Alto") && b.contains("La Frontera Cocina"));
        for org in ["hospital-valle-alto", "colegio-aurora", "la-frontera-cocina", "pulso-estudio"] {
            for p in ["", "/caja", "/facturas", "/config"] {
                let (s, b) = get(&st, &format!("/o/{org}{p}"), "jurado").await;
                assert_eq!(s, StatusCode::OK, "/o/{org}{p}: {b}");
            }
        }
        let (s, _) = get(&st, "/o/la-frontera-cocina/clientes", "jurado").await;
        assert_eq!(s, StatusCode::NOT_FOUND, "el restaurante no tiene directorio");
        let (s, b) = get(&st, "/o/colegio-aurora/clientes", "jurado").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("Ximena Rojas") && b.contains("25%"));
    }

    #[tokio::test]
    async fn sin_sesion_redirige_y_login_publico() {
        let st = super::estado().await;
        let r = crate::app(st.clone()).oneshot(Request::get("/o/colegio-aurora").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        let r = crate::app(st).oneshot(Request::get("/entrar").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn aviso_de_privacidad_publico() {
        let st = super::estado().await;
        let r = crate::app(st.clone()).oneshot(Request::get("/privacidad").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
        let html = String::from_utf8_lossy(&b).replace("&#x2f;", "/");
        assert!(html.contains("ARCO") && html.contains("Aviso de privacidad integral") && html.contains("github.com/Ank-Done/mistique/issues"));
        // Las páginas públicas enlazan el aviso.
        for url in ["/", "/entrar", "/crear", "/descargas"] {
            let r = crate::app(st.clone()).oneshot(Request::get(url).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(r.status(), StatusCode::OK, "{url}");
            let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
            assert!(String::from_utf8_lossy(&b).replace("&#x2f;", "/").contains("href=\"/privacidad\""), "{url} enlaza el aviso");
        }
    }

    #[tokio::test]
    async fn celular_de_cliente_se_edita_desde_el_directorio() {
        let st = super::estado().await;
        let (cookie, csrf) = super::cookie(&st, "jurado");
        let id: i64 = sqlx::query_scalar("SELECT id FROM clientes WHERE org_id = 'colegio-aurora' ORDER BY id LIMIT 1").fetch_one(&st.db).await.unwrap();
        let post = |url: String, cuerpo: &'static str, token: Option<String>| {
            let (st, cookie) = (st.clone(), cookie.clone());
            async move {
                let url = match token {
                    Some(t) => format!("{url}?csrf={t}"),
                    None => url,
                };
                let r = Request::post(url).header("cookie", cookie).header("content-type", "application/x-www-form-urlencoded").body(Body::from(cuerpo)).unwrap();
                crate::app(st).oneshot(r).await.unwrap().status()
            }
        };
        let tel = || async { sqlx::query_scalar::<_, String>("SELECT telefono FROM clientes WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap() };
        let url = format!("/o/colegio-aurora/clientes/{id}/telefono");
        // Sin token CSRF se rechaza; con un número inválido no se guarda nada.
        assert_eq!(post(url.clone(), "telefono=5512345678", None).await, StatusCode::FORBIDDEN);
        assert_eq!(post(url.clone(), "telefono=55-12", Some(csrf.clone())).await, StatusCode::BAD_REQUEST);
        assert_eq!(tel().await, "");
        // Válido: se normaliza a 10 dígitos y aparece en el directorio.
        assert_eq!(post(url.clone(), "telefono=%2B52+55+1234+5678", Some(csrf.clone())).await, StatusCode::SEE_OTHER);
        assert_eq!(tel().await, "5512345678");
        let (s, b) = get(&st, "/o/colegio-aurora/clientes", "jurado").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("5512345678") && b.contains(&format!("/clientes/{id}/telefono")));
        // El cliente de otro negocio no se toca desde esta organización.
        assert_eq!(post(format!("/o/pulso-estudio/clientes/{id}/telefono"), "telefono=5587654321", Some(csrf.clone())).await, StatusCode::NOT_FOUND);
        assert_eq!(tel().await, "5512345678");
        // Vacío lo quita.
        assert_eq!(post(url, "telefono=", Some(csrf)).await, StatusCode::SEE_OTHER);
        assert_eq!(tel().await, "");
    }

    #[tokio::test]
    async fn cobro_vencido_se_ve_cerrado_y_ofrece_cobrar_de_nuevo() {
        let st = super::estado().await;
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, qr_string, origen_tipo, expira_seg, estado, creado) VALUES ('CVP', 'pulso-estudio', 'qr', 69000, 69000, 'Membresía mensual', 'IDCVP', '{}', 'caja', 600, 'vencido', '2026-12-10 10:00:00')")
            .execute(&st.db).await.unwrap();
        let (s, b) = get(&st, "/o/pulso-estudio/cobros/CVP", "jurado").await;
        assert_eq!(s, StatusCode::OK);
        for esperado in ["es-vencido", "Venció sin pago", "chip-vencido", "/o/pulso-estudio/caja?canal=qr&amp;monto_c=69000&amp;concepto=Membres", "Consultar a pey ahora"] {
            assert!(b.contains(esperado), "falta «{esperado}» en el cobro vencido");
        }
        for ausente in ["Mostrar al cliente", "Esperando el pago", "rechaz"] {
            assert!(!b.contains(ausente), "sobra «{ausente}» en el cobro vencido");
        }
        // Pantalla del cliente: avisa que el código venció.
        let (s, b) = get(&st, "/pantalla/CVP", "jurado").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("kiosco cb es-vencido") && b.contains("Este código ya venció"), "pantalla del cliente");
        // El estado en vivo lo reporta y ya no cuenta como cobro en espera.
        let (_, b) = get(&st, "/o/pulso-estudio/cobros/CVP/estado", "jurado").await;
        assert!(b.contains(r#""estado":"vencido""#), "{b}");
        let (_, b) = get(&st, "/o/pulso-estudio/caja", "jurado").await;
        assert!(b.contains(r#"<span class="chip chip-vencido">vencido</span>"#), "lista de la caja");
        let espera: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cobros WHERE org_id = 'pulso-estudio' AND estado = 'pendiente'").fetch_one(&st.db).await.unwrap();
        assert_eq!(espera, 0);
    }

    #[tokio::test]
    async fn cobro_con_error_se_ve_y_webhook_sin_firma_se_rechaza() {
        let st = super::estado().await;
        let (cookie, csrf) = super::cookie(&st, "jurado");
        let r = crate::app(st.clone())
            .oneshot(
                Request::post("/o/pulso-estudio/caja")
                    .header("cookie", &cookie)
                    .header("x-csrf", &csrf)
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("canal=qr&monto=690&concepto=Membres%C3%ADa"))
                    .unwrap(),
            )
            .await
            .unwrap();
        // Sin llave de pey: error claro al usuario, sin pánico.
        assert_eq!(r.status(), StatusCode::BAD_REQUEST);
        let r = crate::app(st.clone())
            .oneshot(Request::post("/webhooks/pey").header("content-type", "application/json").body(Body::from("{}")).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
        // CSRF: POST sin token se rechaza.
        let r = crate::app(st)
            .oneshot(Request::post("/o/pulso-estudio/caja").header("cookie", &cookie).body(Body::from("canal=qr&monto=1")).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn webhook_firmado_marca_pagado_y_emite_pdf() {
        let st = super::estado().await;
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, creado) VALUES ('CX', 'pulso-estudio', 'qr', 69000, 1, 'Membresía', 'IDCX', '2026-12-10 09:00:00')")
            .execute(&st.db).await.unwrap();
        let cuerpo = r#"{"type":"codi.qr.payment_received","amount":0.01,"codiQrId":"IDCX","transactionId":"TX1","datePaid":1790000000}"#;
        let ts = chrono::Utc::now().timestamp();
        let firma = crate::webhook::firmar(&st.cfg.pey_webhook_secret, "wh_test", ts, cuerpo.as_bytes());
        let r = crate::app(st.clone())
            .oneshot(
                Request::post("/webhooks/pey")
                    .header("webhook-id", "wh_test")
                    .header("webhook-timestamp", ts.to_string())
                    .header("webhook-signature", firma)
                    .body(Body::from(cuerpo))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let estado: String = sqlx::query_scalar("SELECT estado FROM cobros WHERE id = 'CX'").fetch_one(&st.db).await.unwrap();
        assert_eq!(estado, "pagado");
        let folio: String = sqlx::query_scalar("SELECT folio FROM facturas WHERE cobro_id = 'CX'").fetch_one(&st.db).await.unwrap();
        let (s, b) = get(&st, &format!("/o/pulso-estudio/facturas/{folio}.pdf"), "jurado").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.starts_with("%PDF"));
        let (s, b) = get(&st, "/o/pulso-estudio/cobros/CX", "jurado").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("PAGADO") && b.contains(&folio));
        let (s, b) = get(&st, "/o/pulso-estudio", "jurado").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("$690.00"), "el tablero suma el concepto cobrado");
    }

    #[tokio::test]
    async fn usuario_de_empresa_solo_ve_la_suya() {
        let st = super::estado().await;
        let clave: String = sqlx::query_scalar("SELECT clave_demo FROM usuarios WHERE usuario = 'colegio'").fetch_one(&st.db).await.unwrap();
        let r = crate::app(st.clone())
            .oneshot(
                Request::post("/entrar")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(format!("usuario=colegio&clave={clave}")))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.headers().get("location").unwrap(), "/o/colegio-aurora");
        let cookie = r.headers().get("set-cookie").unwrap().to_str().unwrap().split(';').next().unwrap().to_string();
        let ver = |url: &'static str| {
            let st = st.clone();
            let cookie = cookie.clone();
            async move { crate::app(st).oneshot(Request::get(url).header("cookie", cookie).body(Body::empty()).unwrap()).await.unwrap().status() }
        };
        assert_eq!(ver("/o/colegio-aurora/cargos").await, StatusCode::OK);
        assert_eq!(ver("/o/hospital-valle-alto").await, StatusCode::FORBIDDEN);
        assert_eq!(ver("/accesos").await, StatusCode::FORBIDDEN);
        assert_eq!(ver("/").await, StatusCode::SEE_OTHER);
        let (s, b) = get(&st, "/accesos", "admin").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains(&clave) && b.contains("frontera"));
    }
}
