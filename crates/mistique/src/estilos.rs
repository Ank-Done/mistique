//! Motor de estilos («Tu escritorio»): cada negocio puede personalizar Mistique como un escritorio
//! Linux tuneado — paleta, tipografías, huecos de mosaico, barra de estado, decoraciones de ventana,
//! efectos (grano, scanlines, viñeta), fondos generados, sprites propios y la posición de cada ficha
//! del tablero.
//!
//! El tema es un JSON («dotfile») por organización (tabla `estilos`) más una copia opcional por
//! navegador (localStorage, la aplica `static/rice.js`). Todo JSON que entra pasa por [`sanear`]:
//! llaves en lista blanca, colores sólo `#RRGGBB`, números acotados, opciones de catálogo e imágenes
//! sólo del mismo origen o `data:image/…;base64`. El CSS que se inyecta en `base.html` lo genera
//! [`compilar`] únicamente con valores ya saneados: nunca se copia CSS del usuario.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use axum::body::Body;
use axum::extract::{Multipart, Path, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use minijinja::{Value as Mj, context};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::auth::Sesion;
use crate::state::AppState;
use crate::web::{self, AppError, Pagina};

// ── Catálogos (lista blanca) ────────────────────────────────────────────────────────────────

pub const FUENTES: &[(&str, &str, &str)] = &[
    ("sistema", "Sistema (Segoe UI)", r#""Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", Arial, sans-serif"#),
    ("sistema-display", "Sistema display (Bahnschrift)", r#""Bahnschrift", "Segoe UI Variable Display", "Segoe UI", system-ui, -apple-system, sans-serif"#),
    ("sistema-mono", "Mono del sistema (Cascadia)", r#""Cascadia Code", "SFMono-Regular", Consolas, monospace"#),
    ("jetbrains", "JetBrains Mono", r#""JetBrains Mono", "Cascadia Code", Consolas, monospace"#),
    ("plex", "IBM Plex Mono", r#""IBM Plex Mono", "Cascadia Code", Consolas, monospace"#),
    ("grotesk", "Space Grotesk", r#""Space Grotesk", "Segoe UI", system-ui, sans-serif"#),
    ("serif", "Serif de imprenta", r#"Georgia, "Times New Roman", serif"#),
    ("losa", "Losa de cartel", r#"Rockwell, "Roboto Slab", "Courier New", Georgia, serif"#),
];

/// Sprites del paquete original (`static/sprites/rice-sprites.svg`) que se pueden pegar como stickers.
pub const STICKERS: &[(&str, &str)] = &[
    ("mimi", "Mimí (masa que cambia de forma)"),
    ("onda", "Onda de voz"),
    ("gaviota", "Gaviota"),
    ("estrella", "Estrella"),
    ("corazon", "Corazón"),
    ("rayo", "Rayo"),
    ("moneda", "Moneda de peso"),
    ("qr", "QR"),
    ("nota", "Nota musical"),
    ("nota2", "Dos corcheas"),
    ("sinte", "Sol synthwave"),
    ("ola", "Ola"),
    ("timon", "Timón"),
    ("bandera", "Bandera pirata"),
    ("brujula", "Brújula"),
    ("cofre", "Cofre"),
    ("nopal", "Nopal"),
    ("chispa", "Chispa"),
    ("calavera", "Calaverita"),
];
pub const MASCOTAS: &[(&str, &str)] = &[("mimi", "Mimí, la masa"), ("onda", "Onda de voz"), ("gaviota", "Gaviota")];
pub const MODULOS_BARRA: &[(&str, &str)] = &[
    ("espacios", "Espacios (módulos)"),
    ("reloj", "Reloj"),
    ("negocio", "Negocio"),
    ("pey", "CoDi · pey"),
    ("vivo", "En vivo (SSE)"),
    ("ecualizador", "Ecualizador"),
    ("mascota", "Mini mascota"),
    ("tema", "Selector de estilo"),
];

const LADOS: &[&str] = &["izquierda", "derecha", "arriba", "abajo", "oculta"];
const BARRAS: &[&str] = &["no", "arriba", "abajo"];
const DECOS: &[&str] = &["ninguna", "titulo", "ascii", "cartel"];
const BORDES: &[&str] = &["solido", "discontinuo", "punteado", "ascii"];
const DENSIDADES: &[&str] = &["compacta", "normal", "amplia"];
const SOMBRAS: &[&str] = &["suave", "dura", "ninguna"];
const MOVIMIENTOS: &[&str] = &["normal", "reducido"];
const PATRONES: &[&str] = &["escamas", "ninguno", "puntos", "rejilla", "topo", "trama", "escenario", "mapa", "imagen"];
const TINTAS: &[&str] = &["acento", "acento2", "acento3", "texto", "tenue"];
const MASCOTA_MODOS: &[&str] = &["no", "quieta", "pasea"];
const ESQUINAS: &[&str] = &["abajo-derecha", "abajo-izquierda", "arriba-derecha", "arriba-izquierda"];
const CURSORES: &[&str] = &["sistema", "pixel", "timon"];
const ANIMS: &[&str] = &["no", "flota", "gira", "late"];
const CAPAS: &[&str] = &["pantalla", "tablero"];

/// Tamaño máximo de una imagen subida al paquete de sprites del negocio.
pub const MAX_IMAGEN: usize = 1_500_000;
const MAX_IMAGENES_ORG: i64 = 40;
const MAX_DATA_URL: usize = 900_000;

// ── El tema ─────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Colores {
    pub fondo: String,
    pub fondo2: String,
    pub panel: String,
    pub panel2: String,
    pub borde: String,
    pub campo: String,
    pub texto: String,
    pub tenue: String,
    pub acento: String,
    pub acento2: String,
    pub acento3: String,
    pub ok: String,
    pub aviso: String,
    pub mal: String,
    /// `true`: el acento lo pone el giro del negocio (la «forma»); `false`: el del tema.
    pub acento_giro: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tipografia {
    pub texto: String,
    pub titulos: String,
    pub mono: String,
    pub escala: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Forma {
    pub radio: i64,
    pub borde: i64,
    pub borde_estilo: String,
    pub sombra: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Distribucion {
    pub lateral: String,
    pub ancho_lateral: i64,
    pub barra: String,
    pub barra_izq: Vec<String>,
    pub barra_centro: Vec<String>,
    pub barra_der: Vec<String>,
    pub decoracion: String,
    pub hueco: i64,
    pub relleno: i64,
    pub densidad: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Efectos {
    pub grano: f64,
    pub lineas: f64,
    pub vineta: f64,
    pub jitter: f64,
    pub cinta: bool,
    pub opacidad: f64,
    pub desenfoque: i64,
    pub glitch: bool,
    pub niebla: bool,
    pub movimiento: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fondo {
    pub patron: String,
    pub opacidad: f64,
    pub imagen: String,
    pub tinta: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sticker {
    pub s: String,
    pub x: f64,
    pub y: f64,
    pub t: i64,
    pub r: i64,
    pub capa: String,
    pub anim: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sprites {
    pub mascota: String,
    pub figura: String,
    pub esquina: String,
    pub cursor: String,
    pub colocados: Vec<Sticker>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Ficha {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tablero {
    pub mosaico: bool,
    pub neofetch: bool,
    pub fichas: BTreeMap<String, Ficha>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tema {
    /// Versión del formato.
    pub estilo: u32,
    pub nombre: String,
    /// Preset del que parte (los valores que falten se toman de él).
    pub base: String,
    pub colores: Colores,
    pub tipografia: Tipografia,
    pub forma: Forma,
    pub distribucion: Distribucion,
    pub efectos: Efectos,
    pub fondo: Fondo,
    pub sprites: Sprites,
    pub tablero: Tablero,
}

fn s(v: &str) -> String {
    v.to_string()
}
fn lista(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| s(x)).collect()
}

/// El estilo de fábrica: la identidad «Metamorfosis» (azul, negro, carmesí y blanco). Sus valores
/// son exactamente los de `mistique.css`, así que aplicarlo no cambia nada a la vista.
pub fn mistique() -> Tema {
    Tema {
        estilo: 1,
        nombre: s("Mistique"),
        base: s("mistique"),
        colores: Colores {
            fondo: s("#04050A"),
            fondo2: s("#0A0E1C"),
            panel: s("#0E1428"),
            panel2: s("#151D3A"),
            borde: s("#26325E"),
            campo: s("#56679E"),
            texto: s("#F5F7FF"),
            tenue: s("#A6B0D4"),
            acento: s("#4D7CFF"),
            acento2: s("#D4163C"),
            acento3: s("#2346E8"),
            ok: s("#2EDB8F"),
            aviso: s("#FFC24B"),
            mal: s("#FF6A3D"),
            acento_giro: true,
        },
        tipografia: Tipografia { texto: s("sistema"), titulos: s("sistema-display"), mono: s("sistema-mono"), escala: 1.0 },
        forma: Forma { radio: 16, borde: 1, borde_estilo: s("solido"), sombra: s("suave") },
        distribucion: Distribucion {
            lateral: s("izquierda"),
            ancho_lateral: 260,
            barra: s("no"),
            barra_izq: lista(&["espacios"]),
            barra_centro: lista(&["reloj"]),
            barra_der: lista(&["negocio", "pey", "vivo", "tema"]),
            decoracion: s("ninguna"),
            hueco: 16,
            relleno: 20,
            densidad: s("normal"),
        },
        efectos: Efectos {
            grano: 0.0,
            lineas: 0.0,
            vineta: 0.0,
            jitter: 0.0,
            cinta: false,
            opacidad: 0.9,
            desenfoque: 0,
            glitch: false,
            niebla: true,
            movimiento: s("normal"),
        },
        fondo: Fondo { patron: s("escamas"), opacidad: 0.16, imagen: String::new(), tinta: s("acento") },
        sprites: Sprites { mascota: s("no"), figura: s("mimi"), esquina: s("abajo-derecha"), cursor: s("sistema"), colocados: vec![] },
        tablero: Tablero { mosaico: false, neofetch: false, fichas: BTreeMap::new() },
    }
}

// ── Presets ─────────────────────────────────────────────────────────────────────────────────

pub struct Preset {
    pub id: &'static str,
    pub nombre: &'static str,
    pub descripcion: &'static str,
    /// Ejemplo de vitrina (no es un preset «de catálogo»: muestra hasta dónde llega el motor).
    pub vitrina: bool,
    pub tema: Tema,
}

fn mezclar_json(base: &mut Value, parche: &Value) {
    match (base, parche) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                mezclar_json(b.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p.clone(),
    }
}

fn desde_parche(id: &str, parche: &Value) -> Tema {
    let mut v = serde_json::to_value(mistique()).expect("tema serializable");
    mezclar_json(&mut v, parche);
    let (mut t, _) = sanear_con(&v, &mistique());
    t.base = s(id);
    t
}

fn colores(c: [&str; 14]) -> Value {
    let k = ["fondo", "fondo2", "panel", "panel2", "borde", "campo", "texto", "tenue", "acento", "acento2", "acento3", "ok", "aviso", "mal"];
    let mut m = Map::new();
    for (k, v) in k.iter().zip(c) {
        m.insert(s(k), json!(v));
    }
    m.insert("acento_giro".into(), json!(false));
    Value::Object(m)
}

pub static PRESETS: LazyLock<Vec<Preset>> = LazyLock::new(|| {
    let p = |id: &'static str, nombre: &'static str, descripcion: &'static str, mut parche: Value| {
        mezclar_json(&mut parche, &json!({"nombre": nombre}));
        Preset { id, nombre, descripcion, vitrina: false, tema: desde_parche(id, &parche) }
    };
    let mut v = vec![
        p("mistique", "Mistique", "La identidad de fábrica: azul abismo, carmesí y el acento de cada giro.", json!({})),
        p("brasa", "Brasa", "Oscuro cálido de tonos tierra, mosaico con títulos de ventana y barra arriba.", json!({
            "colores": colores(["#282828", "#1D2021", "#32302F", "#3C3836", "#504945", "#7C6F64", "#EBDBB2", "#BDAE93", "#FABD2F", "#FB4934", "#B8BB26", "#B8BB26", "#FE8019", "#FB4934"]),
            "tipografia": {"texto": "jetbrains", "titulos": "jetbrains", "mono": "jetbrains", "escala": 0.95},
            "forma": {"radio": 3, "borde": 2, "sombra": "ninguna"},
            "distribucion": {"barra": "arriba", "decoracion": "titulo", "hueco": 10, "relleno": 16, "densidad": "compacta"},
            "efectos": {"grano": 0.12, "niebla": false, "opacidad": 1.0},
            "fondo": {"patron": "rejilla", "opacidad": 0.10, "tinta": "tenue"},
            "tablero": {"mosaico": true, "neofetch": true}
        })),
        p("fiordo", "Fiordo", "Azules árticos y escarcha; tranquilo, legible, con barra superior.", json!({
            "colores": colores(["#2E3440", "#292E39", "#3B4252", "#434C5E", "#4C566A", "#6C7A96", "#ECEFF4", "#D8DEE9", "#88C0D0", "#BF616A", "#81A1C1", "#A3BE8C", "#EBCB8B", "#D08770"]),
            "tipografia": {"texto": "sistema", "titulos": "grotesk", "mono": "plex"},
            "forma": {"radio": 8, "sombra": "suave"},
            "distribucion": {"barra": "arriba", "decoracion": "titulo", "hueco": 14},
            "efectos": {"niebla": false, "opacidad": 0.94, "desenfoque": 8},
            "fondo": {"patron": "topo", "opacidad": 0.12, "tinta": "acento"},
            "tablero": {"mosaico": true}
        })),
        p("medianoche", "Medianoche", "Noche de ciudad en neón frío; lateral a la derecha y ventanas flotantes.", json!({
            "colores": colores(["#1A1B26", "#16161E", "#1F2335", "#24283B", "#292E42", "#545C7E", "#C0CAF5", "#A9B1D6", "#7AA2F7", "#BB9AF7", "#7DCFFF", "#9ECE6A", "#E0AF68", "#F7768E"]),
            "tipografia": {"texto": "sistema", "titulos": "jetbrains", "mono": "jetbrains"},
            "forma": {"radio": 10},
            "distribucion": {"lateral": "derecha", "barra": "arriba", "decoracion": "titulo", "hueco": 18,
                "barra_izq": ["espacios"], "barra_centro": ["reloj"], "barra_der": ["vivo", "pey", "negocio", "tema"]},
            "efectos": {"vineta": 0.35, "opacidad": 0.82, "desenfoque": 14, "niebla": true},
            "fondo": {"patron": "puntos", "opacidad": 0.14, "tinta": "acento2"},
            "tablero": {"mosaico": true}
        })),
        p("malvavisco", "Malvavisco", "Pasteles sobre fondo ciruela; esquinas suaves y una mascota que pasea.", json!({
            "colores": colores(["#1E1E2E", "#181825", "#232336", "#313244", "#45475A", "#7F849C", "#CDD6F4", "#BAC2DE", "#CBA6F7", "#F5C2E7", "#89B4FA", "#A6E3A1", "#F9E2AF", "#F38BA8"]),
            "tipografia": {"texto": "grotesk", "titulos": "grotesk", "mono": "jetbrains"},
            "forma": {"radio": 18},
            "distribucion": {"barra": "abajo", "decoracion": "ninguna", "hueco": 18, "relleno": 22, "densidad": "amplia"},
            "efectos": {"niebla": true, "opacidad": 0.9},
            "fondo": {"patron": "puntos", "opacidad": 0.18, "tinta": "acento"},
            "sprites": {"mascota": "pasea", "figura": "mimi", "colocados": [
                {"s": "corazon", "x": 94, "y": 12, "t": 36, "r": 8, "capa": "pantalla", "anim": "late"},
                {"s": "chispa", "x": 3, "y": 88, "t": 28, "r": 0, "capa": "pantalla", "anim": "gira"}]}
        })),
        p("papel", "Papel", "Claro, de oficina: papel crema, tinta azul y nada que distraiga.", json!({
            "colores": colores(["#F4F1EA", "#ECE7DC", "#FFFDF8", "#F7F3EA", "#D6CFC0", "#8A8270", "#1F1D1A", "#575248", "#1F4FD1", "#C2183B", "#0F766E", "#13795B", "#8A5A00", "#B3261E"]),
            "tipografia": {"texto": "sistema", "titulos": "grotesk", "mono": "plex"},
            "forma": {"radio": 10, "sombra": "suave"},
            "efectos": {"niebla": false, "opacidad": 1.0},
            "fondo": {"patron": "puntos", "opacidad": 0.22, "tinta": "tenue"}
        })),
        p("fosforo", "Fósforo", "Terminal de fósforo verde: bordes ASCII, scanlines y destello CRT.", json!({
            "colores": colores(["#020702", "#041004", "#061206", "#0A1B0A", "#1C4A1C", "#2F7A2F", "#B4FFB4", "#6FDC6F", "#33FF66", "#B6FF3B", "#00C853", "#33FF66", "#E5FF3B", "#FF7B4F"]),
            "tipografia": {"texto": "jetbrains", "titulos": "jetbrains", "mono": "jetbrains", "escala": 0.95},
            "forma": {"radio": 0, "borde": 1, "borde_estilo": "ascii", "sombra": "ninguna"},
            "distribucion": {"barra": "abajo", "decoracion": "ascii", "hueco": 12, "relleno": 18, "densidad": "compacta",
                "barra_izq": ["espacios"], "barra_centro": ["ecualizador"], "barra_der": ["vivo", "pey", "reloj", "tema"]},
            "efectos": {"grano": 0.1, "lineas": 0.4, "vineta": 0.55, "glitch": true, "niebla": false, "opacidad": 1.0},
            "fondo": {"patron": "rejilla", "opacidad": 0.08, "tinta": "acento"},
            "sprites": {"cursor": "pixel"},
            "tablero": {"mosaico": true, "neofetch": true}
        })),
        p("neon-cdmx", "Neón CDMX", "Rosa mexicano, cian y amarillo de anuncio luminoso; trama de historieta.", json!({
            "colores": colores(["#0B0614", "#120A20", "#170D29", "#22113A", "#3B1F5E", "#7046A8", "#FFF3FB", "#D9B8E8", "#FF2E97", "#00E5FF", "#FFD400", "#39FF88", "#FFD400", "#FF6A3D"]),
            "tipografia": {"texto": "sistema", "titulos": "grotesk", "mono": "jetbrains"},
            "forma": {"radio": 6, "borde": 2, "sombra": "dura"},
            "distribucion": {"barra": "arriba", "decoracion": "titulo", "hueco": 14,
                "barra_izq": ["mascota", "espacios"], "barra_centro": ["reloj"], "barra_der": ["ecualizador", "vivo", "pey", "tema"]},
            "efectos": {"grano": 0.08, "vineta": 0.3, "glitch": true, "niebla": true, "opacidad": 0.88, "desenfoque": 6},
            "fondo": {"patron": "trama", "opacidad": 0.16, "tinta": "acento"},
            "sprites": {"colocados": [
                {"s": "calavera", "x": 95, "y": 90, "t": 48, "r": -8, "capa": "pantalla", "anim": "no"},
                {"s": "nopal", "x": 2, "y": 92, "t": 40, "r": 4, "capa": "pantalla", "anim": "no"}]}
        })),
        p("riso", "Riso", "Impresión risográfica: papel, tintas fluorescentes, cinta adhesiva y fichas chuecas.", json!({
            "colores": colores(["#F2EBDD", "#EAE1CC", "#FBF6EA", "#F3EBD8", "#2B2A6B", "#2B2A6B", "#1D1F4F", "#45467A", "#0060A0", "#E3237A", "#E0B400", "#00775B", "#8A5A00", "#C1272D"]),
            "tipografia": {"texto": "plex", "titulos": "grotesk", "mono": "plex"},
            "forma": {"radio": 2, "borde": 2, "borde_estilo": "discontinuo", "sombra": "dura"},
            "distribucion": {"barra": "arriba", "decoracion": "titulo", "hueco": 20, "relleno": 20},
            "efectos": {"grano": 0.5, "jitter": 1.2, "cinta": true, "niebla": false, "opacidad": 1.0},
            "fondo": {"patron": "trama", "opacidad": 0.2, "tinta": "acento2"},
            "sprites": {"colocados": [{"s": "estrella", "x": 96, "y": 14, "t": 40, "r": 12, "capa": "pantalla", "anim": "no"}]},
            "tablero": {"mosaico": true}
        })),
        p("contraste", "Alto contraste", "Accesible: negro puro, blanco, foco amarillo, sin efectos ni movimiento.", json!({
            "colores": colores(["#000000", "#000000", "#000000", "#111111", "#FFFFFF", "#FFFFFF", "#FFFFFF", "#E6E6E6", "#FFD400", "#00E5FF", "#FFFFFF", "#3DFF8A", "#FFD400", "#FF8A65"]),
            "tipografia": {"texto": "sistema", "titulos": "sistema-display", "mono": "sistema-mono", "escala": 1.1},
            "forma": {"radio": 6, "borde": 2, "sombra": "ninguna"},
            "efectos": {"niebla": false, "opacidad": 1.0, "movimiento": "reducido"},
            "fondo": {"patron": "ninguno", "opacidad": 0.0}
        })),
    ];
    for (id, nombre, descripcion, txt) in [
        ("diva-digital", "Diva Digital", "Vitrina: escenario de cantante virtual, turquesa y rosa, ecualizador y notas flotantes.", include_str!("../static/rice/ejemplos/diva-digital.estilo.json")),
        ("gran-travesia", "Gran Travesía", "Vitrina: aventura pirata en pergamino, mapa del tesoro y carteles de «SE BUSCA».", include_str!("../static/rice/ejemplos/gran-travesia.estilo.json")),
    ] {
        let ejemplo: Value = serde_json::from_str(txt).expect("ejemplo JSON válido");
        v.push(Preset { id, nombre, descripcion, vitrina: true, tema: desde_parche(id, &ejemplo) });
    }
    v
});

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

// ── Saneamiento ─────────────────────────────────────────────────────────────────────────────

/// `#abc` / `#AABBCC` → `#AABBCC`. Cualquier otra cosa → `None`.
pub fn color_hex(v: &str) -> Option<String> {
    let h = v.trim().strip_prefix('#')?;
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match h.len() {
        6 => Some(format!("#{}", h.to_ascii_uppercase())),
        3 => Some(format!("#{}", h.chars().flat_map(|c| [c, c]).collect::<String>().to_ascii_uppercase())),
        _ => None,
    }
}

fn es_ulid(v: &str) -> bool {
    v.len() == 26 && v.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
}

/// Imagen de fondo permitida: vacía, archivo de `/static/`, imagen subida al negocio o `data:` raster en base64.
pub fn imagen_valida(v: &str) -> bool {
    if v.is_empty() {
        return true;
    }
    if let Some(r) = v.strip_prefix("/static/") {
        let ext_ok = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg"].iter().any(|e| r.to_ascii_lowercase().ends_with(e));
        return ext_ok && !r.contains("..") && r.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b));
    }
    if let Some(r) = v.strip_prefix("/o/") {
        let p: Vec<&str> = r.split('/').collect();
        return p.len() == 4
            && !p[0].is_empty()
            && p[0].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && p[1] == "estilo"
            && p[2] == "img"
            && es_ulid(p[3]);
    }
    for mime in ["png", "jpeg", "gif", "webp"] {
        if let Some(b) = v.strip_prefix(&format!("data:image/{mime};base64,")) {
            return v.len() <= MAX_DATA_URL && !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=');
        }
    }
    false
}

fn sprite_valido(v: &str, propios: &[(&str, &str)]) -> bool {
    propios.iter().any(|(id, _)| *id == v) || v.strip_prefix("u:").is_some_and(es_ulid)
}

struct Saneador {
    avisos: Vec<String>,
}

impl Saneador {
    fn aviso(&mut self, ruta: &str, msg: &str) {
        if self.avisos.len() < 40 {
            self.avisos.push(format!("{ruta}: {msg}"));
        }
    }
    fn color(&mut self, o: Option<&Value>, k: &str, ruta: &str, def: &str) -> String {
        match o.and_then(|o| o.get(k)) {
            None => s(def),
            Some(v) => match v.as_str().and_then(color_hex) {
                Some(c) => c,
                None => {
                    self.aviso(&format!("{ruta}.{k}"), "color inválido (usa #RRGGBB); se dejó el anterior");
                    s(def)
                }
            },
        }
    }
    fn booleano(&mut self, o: Option<&Value>, k: &str, ruta: &str, def: bool) -> bool {
        match o.and_then(|o| o.get(k)) {
            None => def,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                self.aviso(&format!("{ruta}.{k}"), "se esperaba verdadero/falso");
                def
            }
        }
    }
    fn real(&mut self, o: Option<&Value>, k: &str, ruta: &str, def: f64, min: f64, max: f64) -> f64 {
        match o.and_then(|o| o.get(k)) {
            None => def,
            Some(v) => match v.as_f64().filter(|n| n.is_finite()) {
                Some(n) if (min..=max).contains(&n) => (n * 1000.0).round() / 1000.0,
                Some(n) => {
                    self.aviso(&format!("{ruta}.{k}"), &format!("fuera de rango ({min}–{max}); se ajustó"));
                    (n.clamp(min, max) * 1000.0).round() / 1000.0
                }
                None => {
                    self.aviso(&format!("{ruta}.{k}"), "se esperaba un número");
                    def
                }
            },
        }
    }
    fn entero(&mut self, o: Option<&Value>, k: &str, ruta: &str, def: i64, min: i64, max: i64) -> i64 {
        let r = self.real(o, k, ruta, def as f64, min as f64, max as f64);
        r.round() as i64
    }
    fn opcion(&mut self, o: Option<&Value>, k: &str, ruta: &str, def: &str, ops: &[&str]) -> String {
        match o.and_then(|o| o.get(k)) {
            None => s(def),
            Some(v) => match v.as_str().filter(|x| ops.contains(x)) {
                Some(x) => s(x),
                None => {
                    self.aviso(&format!("{ruta}.{k}"), &format!("opción desconocida; válidas: {}", ops.join(", ")));
                    s(def)
                }
            },
        }
    }
    fn texto(&mut self, o: Option<&Value>, k: &str, def: &str, max: usize) -> String {
        match o.and_then(|o| o.get(k)).and_then(Value::as_str) {
            None => s(def),
            Some(t) => {
                let limpio: String =
                    t.chars().filter(|c| c.is_alphanumeric() || " -_.,·'!¡¿?()#+&".contains(*c)).take(max).collect::<String>().trim().to_string();
                if limpio.is_empty() { s(def) } else { limpio }
            }
        }
    }
}

fn sub<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| x.is_object())
}

/// Sanea cualquier JSON y devuelve un tema válido más la lista de cosas que se descartaron o ajustaron.
/// Los valores ausentes se toman del preset `base` (o de Mistique).
pub fn sanear(v: &Value) -> (Tema, Vec<String>) {
    if !v.is_object() {
        return (mistique(), vec![s("estilo: no es un objeto JSON; se usó Mistique")]);
    }
    let base_id = v.get("base").and_then(Value::as_str).unwrap_or("mistique");
    match preset(base_id) {
        Some(p) => sanear_con(v, &p.tema),
        None => {
            let (t, mut avisos) = sanear_con(v, &mistique());
            avisos.insert(0, s("base: preset desconocido; se partió de Mistique"));
            (t, avisos)
        }
    }
}

/// Sanea tomando `d` como valores por omisión.
fn sanear_con(v: &Value, d: &Tema) -> (Tema, Vec<String>) {
    let mut z = Saneador { avisos: vec![] };
    let mut t = d.clone();
    t.estilo = 1;
    t.nombre = z.texto(Some(v), "nombre", &d.nombre, 40);

    let c = sub(v, "colores");
    let dc = &d.colores;
    t.colores = Colores {
        fondo: z.color(c, "fondo", "colores", &dc.fondo),
        fondo2: z.color(c, "fondo2", "colores", &dc.fondo2),
        panel: z.color(c, "panel", "colores", &dc.panel),
        panel2: z.color(c, "panel2", "colores", &dc.panel2),
        borde: z.color(c, "borde", "colores", &dc.borde),
        campo: z.color(c, "campo", "colores", &dc.campo),
        texto: z.color(c, "texto", "colores", &dc.texto),
        tenue: z.color(c, "tenue", "colores", &dc.tenue),
        acento: z.color(c, "acento", "colores", &dc.acento),
        acento2: z.color(c, "acento2", "colores", &dc.acento2),
        acento3: z.color(c, "acento3", "colores", &dc.acento3),
        ok: z.color(c, "ok", "colores", &dc.ok),
        aviso: z.color(c, "aviso", "colores", &dc.aviso),
        mal: z.color(c, "mal", "colores", &dc.mal),
        acento_giro: z.booleano(c, "acento_giro", "colores", dc.acento_giro),
    };

    let f = sub(v, "tipografia");
    let fuentes: Vec<&str> = FUENTES.iter().map(|x| x.0).collect();
    t.tipografia = Tipografia {
        texto: z.opcion(f, "texto", "tipografia", &d.tipografia.texto, &fuentes),
        titulos: z.opcion(f, "titulos", "tipografia", &d.tipografia.titulos, &fuentes),
        mono: z.opcion(f, "mono", "tipografia", &d.tipografia.mono, &fuentes),
        escala: z.real(f, "escala", "tipografia", d.tipografia.escala, 0.85, 1.25),
    };

    let fo = sub(v, "forma");
    t.forma = Forma {
        radio: z.entero(fo, "radio", "forma", d.forma.radio, 0, 28),
        borde: z.entero(fo, "borde", "forma", d.forma.borde, 0, 4),
        borde_estilo: z.opcion(fo, "borde_estilo", "forma", &d.forma.borde_estilo, BORDES),
        sombra: z.opcion(fo, "sombra", "forma", &d.forma.sombra, SOMBRAS),
    };

    let di = sub(v, "distribucion");
    let modulos: Vec<&str> = MODULOS_BARRA.iter().map(|x| x.0).collect();
    let mut usados: Vec<String> = vec![];
    let mut zona = |z: &mut Saneador, k: &str, def: &[String]| -> Vec<String> {
        let pedidos: Vec<String> = match di.and_then(|o| o.get(k)) {
            None => def.to_vec(),
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(s).collect(),
            Some(_) => {
                z.aviso(&format!("distribucion.{k}"), "se esperaba una lista");
                vec![]
            }
        };
        let mut out = vec![];
        for m in pedidos {
            if !modulos.contains(&m.as_str()) {
                z.aviso(&format!("distribucion.{k}"), "módulo de barra desconocido");
            } else if !usados.contains(&m) {
                usados.push(m.clone());
                out.push(m);
            }
        }
        out
    };
    let barra_izq = zona(&mut z, "barra_izq", &d.distribucion.barra_izq);
    let barra_centro = zona(&mut z, "barra_centro", &d.distribucion.barra_centro);
    let barra_der = zona(&mut z, "barra_der", &d.distribucion.barra_der);
    t.distribucion = Distribucion {
        lateral: z.opcion(di, "lateral", "distribucion", &d.distribucion.lateral, LADOS),
        ancho_lateral: z.entero(di, "ancho_lateral", "distribucion", d.distribucion.ancho_lateral, 200, 340),
        barra: z.opcion(di, "barra", "distribucion", &d.distribucion.barra, BARRAS),
        barra_izq,
        barra_centro,
        barra_der,
        decoracion: z.opcion(di, "decoracion", "distribucion", &d.distribucion.decoracion, DECOS),
        hueco: z.entero(di, "hueco", "distribucion", d.distribucion.hueco, 0, 40),
        relleno: z.entero(di, "relleno", "distribucion", d.distribucion.relleno, 8, 36),
        densidad: z.opcion(di, "densidad", "distribucion", &d.distribucion.densidad, DENSIDADES),
    };

    let e = sub(v, "efectos");
    let de = &d.efectos;
    t.efectos = Efectos {
        grano: z.real(e, "grano", "efectos", de.grano, 0.0, 1.0),
        lineas: z.real(e, "lineas", "efectos", de.lineas, 0.0, 1.0),
        vineta: z.real(e, "vineta", "efectos", de.vineta, 0.0, 1.0),
        jitter: z.real(e, "jitter", "efectos", de.jitter, 0.0, 3.0),
        cinta: z.booleano(e, "cinta", "efectos", de.cinta),
        opacidad: z.real(e, "opacidad", "efectos", de.opacidad, 0.3, 1.0),
        desenfoque: z.entero(e, "desenfoque", "efectos", de.desenfoque, 0, 30),
        glitch: z.booleano(e, "glitch", "efectos", de.glitch),
        niebla: z.booleano(e, "niebla", "efectos", de.niebla),
        movimiento: z.opcion(e, "movimiento", "efectos", &de.movimiento, MOVIMIENTOS),
    };

    let fd = sub(v, "fondo");
    let imagen = match fd.and_then(|o| o.get("imagen")) {
        None => d.fondo.imagen.clone(),
        Some(x) => match x.as_str().filter(|i| imagen_valida(i)) {
            Some(i) => s(i),
            None => {
                z.aviso("fondo.imagen", "sólo imágenes del mismo sitio o data:image en base64; se quitó");
                String::new()
            }
        },
    };
    t.fondo = Fondo {
        patron: z.opcion(fd, "patron", "fondo", &d.fondo.patron, PATRONES),
        opacidad: z.real(fd, "opacidad", "fondo", d.fondo.opacidad, 0.0, 1.0),
        imagen,
        tinta: z.opcion(fd, "tinta", "fondo", &d.fondo.tinta, TINTAS),
    };
    if t.fondo.patron == "imagen" && t.fondo.imagen.is_empty() {
        t.fondo.patron = s("ninguno");
    }

    let sp = sub(v, "sprites");
    let figura = match sp.and_then(|o| o.get("figura")) {
        None => d.sprites.figura.clone(),
        Some(x) => match x.as_str().filter(|f| sprite_valido(f, MASCOTAS)) {
            Some(f) => s(f),
            None => {
                z.aviso("sprites.figura", "mascota desconocida");
                d.sprites.figura.clone()
            }
        },
    };
    let colocados = match sp.and_then(|o| o.get("colocados")) {
        None => d.sprites.colocados.clone(),
        Some(Value::Array(a)) => {
            if a.len() > 30 {
                z.aviso("sprites.colocados", "máximo 30 stickers; se ignoraron los demás");
            }
            a.iter()
                .take(30)
                .filter_map(|x| {
                    let id = x.get("s").and_then(Value::as_str).filter(|i| sprite_valido(i, STICKERS));
                    let Some(id) = id else {
                        z.aviso("sprites.colocados", "sticker desconocido; se quitó");
                        return None;
                    };
                    let o = Some(x);
                    Some(Sticker {
                        s: s(id),
                        x: z.real(o, "x", "sprites.colocados", 50.0, 0.0, 100.0),
                        y: z.real(o, "y", "sprites.colocados", 50.0, 0.0, 100.0),
                        t: z.entero(o, "t", "sprites.colocados", 48, 16, 256),
                        r: z.entero(o, "r", "sprites.colocados", 0, -180, 180),
                        capa: z.opcion(o, "capa", "sprites.colocados", "pantalla", CAPAS),
                        anim: z.opcion(o, "anim", "sprites.colocados", "no", ANIMS),
                    })
                })
                .collect()
        }
        Some(_) => {
            z.aviso("sprites.colocados", "se esperaba una lista");
            vec![]
        }
    };
    t.sprites = Sprites {
        mascota: z.opcion(sp, "mascota", "sprites", &d.sprites.mascota, MASCOTA_MODOS),
        figura,
        esquina: z.opcion(sp, "esquina", "sprites", &d.sprites.esquina, ESQUINAS),
        cursor: z.opcion(sp, "cursor", "sprites", &d.sprites.cursor, CURSORES),
        colocados,
    };

    let tb = sub(v, "tablero");
    let fichas = match tb.and_then(|o| o.get("fichas")) {
        None => d.tablero.fichas.clone(),
        Some(Value::Object(m)) => m
            .iter()
            .filter(|(k, _)| !k.is_empty() && k.len() <= 24 && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
            .take(24)
            .map(|(k, f)| {
                let o = Some(f);
                let w = z.entero(o, "w", "tablero.fichas", 4, 1, 12);
                let x = z.entero(o, "x", "tablero.fichas", 0, 0, 11).min(12 - w);
                (k.clone(), Ficha { x, y: z.entero(o, "y", "tablero.fichas", 0, 0, 80), w, h: z.entero(o, "h", "tablero.fichas", 3, 1, 24) })
            })
            .collect(),
        Some(_) => {
            z.aviso("tablero.fichas", "se esperaba un objeto");
            BTreeMap::new()
        }
    };
    t.tablero = Tablero {
        mosaico: z.booleano(tb, "mosaico", "tablero", d.tablero.mosaico),
        neofetch: z.booleano(tb, "neofetch", "tablero", d.tablero.neofetch),
        fichas,
    };
    (t, z.avisos)
}

// ── Compilación a CSS ───────────────────────────────────────────────────────────────────────

fn rgb(h: &str) -> (f64, f64, f64) {
    let n = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
    (f64::from((n >> 16) & 255), f64::from((n >> 8) & 255), f64::from(n & 255))
}
/// Mezcla `a` con `b` (t = proporción de `b`).
pub fn mezcla(a: &str, b: &str, t: f64) -> String {
    let (a, b) = (rgb(a), rgb(b));
    let m = |x: f64, y: f64| (x + (y - x) * t).round().clamp(0.0, 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}
pub fn luminancia(h: &str) -> f64 {
    let (r, g, b) = rgb(h);
    let c = |v: f64| {
        let v = v / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b)
}
pub fn contraste(a: &str, b: &str) -> f64 {
    let (x, y) = (luminancia(a), luminancia(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Texto encima del acento: el candidato con mejor contraste (prefiere los colores del propio tema).
fn sobre_acento(c: &Colores) -> String {
    let oscuro = if luminancia(&c.fondo) < luminancia(&c.texto) { &c.fondo } else { &c.texto };
    if c.acento_giro {
        // Los acentos de giro son claros (luminancia ≥ .23): texto oscuro.
        return if contraste(oscuro, "#4D7CFF") >= 4.5 { oscuro.clone() } else { s("#04050A") };
    }
    let mut cands = [c.fondo.clone(), c.texto.clone(), s("#000000"), s("#FFFFFF")];
    cands.sort_by(|a, b| contraste(b, &c.acento).total_cmp(&contraste(a, &c.acento)));
    [&c.fondo, &c.texto].into_iter().find(|x| contraste(x, &c.acento) >= 4.5).cloned().unwrap_or_else(|| cands[0].clone())
}

fn pila(id: &str) -> &'static str {
    FUENTES.iter().find(|f| f.0 == id).map(|f| f.2).unwrap_or(FUENTES[0].2)
}

/// Borde «ASCII»: esquinas `+` y aristas punteadas, dibujadas en SVG con el color del borde.
fn ascii_svg(color: &str) -> String {
    let c = color.trim_start_matches('#');
    let r = |x: u8, y: u8, w: u8, h: u8| format!("%3Crect x='{x}' y='{y}' width='{w}' height='{h}'/%3E");
    let mut d = String::new();
    for (x, y) in [(4u8, 4u8), (20, 4), (4, 20), (20, 20)] {
        d += &r(x - 1, y - 4, 2, 8);
        d += &r(x - 4, y - 1, 8, 2);
    }
    d += &r(9, 3, 6, 2);
    d += &r(9, 19, 6, 2);
    d += &r(3, 9, 2, 6);
    d += &r(19, 9, 2, 6);
    format!("url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24'%3E%3Cg fill='%23{c}'%3E{d}%3C/g%3E%3C/svg%3E\")")
}

pub struct Compilado {
    /// Declaraciones para `:root{…}` (sólo valores saneados).
    pub css: String,
    /// Atributos `data-*` para `<body>`.
    pub attrs: String,
}

pub fn compilar(t: &Tema) -> Compilado {
    let c = &t.colores;
    let claro = luminancia(&c.fondo) > 0.4;
    let (oscuro, luz) = if luminancia(&c.fondo) < luminancia(&c.texto) { (&c.fondo, &c.texto) } else { (&c.texto, &c.fondo) };
    let px = |n: i64| format!("{n}px");
    let o = t.efectos.opacidad;
    let sombra = match t.forma.sombra.as_str() {
        "ninguna" => s("none"),
        "dura" => format!("{b}px {b}px 0 {}", c.borde, b = (t.forma.borde.max(1) * 3)),
        _ if claro => s("0 10px 30px rgba(40, 30, 10, .14), 0 1px 2px rgba(40, 30, 10, .08)"),
        _ => s("0 12px 40px rgba(0, 0, 0, .45), 0 0 0 1px rgba(255, 255, 255, .02) inset"),
    };
    let imagen = if t.fondo.imagen.is_empty() { s("none") } else { format!("url(\"{}\")", t.fondo.imagen) };
    let tinta = match t.fondo.tinta.as_str() {
        "acento2" => "var(--carmesi)",
        "acento3" => "var(--azul)",
        "texto" => "var(--texto)",
        "tenue" => "var(--tenue)",
        _ => "var(--acento)",
    };
    let vars: Vec<(&str, String)> = vec![
        ("--fondo", c.fondo.clone()),
        ("--fondo-2", c.fondo2.clone()),
        ("--panel", c.panel.clone()),
        ("--panel-2", c.panel2.clone()),
        ("--borde", c.borde.clone()),
        ("--borde-campo", c.campo.clone()),
        ("--texto", c.texto.clone()),
        ("--tenue", c.tenue.clone()),
        ("--azul-400", c.acento.clone()),
        ("--azul", c.acento3.clone()),
        ("--carmesi", c.acento2.clone()),
        ("--azul-200", mezcla(&c.acento, &c.texto, 0.55)),
        ("--carmesi-200", mezcla(&c.acento2, &c.texto, 0.5)),
        ("--carmesi-400", mezcla(&c.acento2, &c.texto, 0.22)),
        ("--azul-700", mezcla(&c.acento3, &c.fondo, 0.35)),
        ("--azul-900", mezcla(&c.acento3, &c.fondo, 0.75)),
        ("--carmesi-800", mezcla(&c.acento2, &c.fondo, 0.5)),
        ("--ok", c.ok.clone()),
        ("--aviso", c.aviso.clone()),
        ("--mal", c.mal.clone()),
        ("--negro", oscuro.clone()),
        ("--blanco", luz.clone()),
        ("--foco", c.texto.clone()),
        ("--rice-acento", c.acento.clone()),
        ("--sobre-acento", sobre_acento(c)),
        ("--radio", px(t.forma.radio)),
        ("--radio-chico", px((t.forma.radio as f64 * 0.625).round() as i64)),
        ("--sombra", sombra),
        ("--fuente", s(pila(&t.tipografia.texto))),
        ("--display", s(pila(&t.tipografia.titulos))),
        ("--mono", s(pila(&t.tipografia.mono))),
        ("--rice-escala", format!("{}", t.tipografia.escala)),
        ("--rice-borde", px(t.forma.borde)),
        ("--rice-hueco", px(t.distribucion.hueco)),
        ("--rice-relleno", px(t.distribucion.relleno)),
        ("--rice-ancho-lateral", px(t.distribucion.ancho_lateral)),
        ("--rice-alfa", format!("{}%", (o * 100.0).round())),
        ("--rice-alfa2", format!("{}%", (o * 100.0 - 12.0).max(0.0).round())),
        ("--rice-blur", px(t.efectos.desenfoque)),
        ("--rice-grano", format!("{}", t.efectos.grano)),
        ("--rice-lineas", format!("{}", t.efectos.lineas)),
        ("--rice-vineta", format!("{}", t.efectos.vineta)),
        ("--rice-jitter", format!("{}", t.efectos.jitter)),
        ("--rice-fondo-op", format!("{}", t.fondo.opacidad)),
        ("--rice-tinta", s(tinta)),
        ("--rice-imagen", imagen),
        ("--rice-ascii", ascii_svg(&c.borde)),
        ("color-scheme", s(if claro { "light" } else { "dark" })),
    ];
    let mut css = String::from(":root{");
    for (k, v) in vars {
        css.push_str(k);
        css.push(':');
        css.push_str(&v);
        css.push(';');
    }
    css.push('}');
    // Defensa en profundidad: con valores saneados esto nunca ocurre.
    let css = css.replace("</", "<\\/");

    let si = |b: bool| if b { "si" } else { "no" };
    let e = &t.efectos;
    let fx = [("grano", e.grano), ("lineas", e.lineas), ("vineta", e.vineta), ("jitter", e.jitter)]
        .iter()
        .filter(|(_, v)| *v > 0.0)
        .map(|(k, _)| *k)
        .collect::<Vec<_>>()
        .join(" ");
    let mut attrs = String::new();
    for (k, v) in [
        ("rice", "1"),
        ("rice-base", t.base.as_str()),
        ("lado", t.distribucion.lateral.as_str()),
        ("barra", t.distribucion.barra.as_str()),
        ("deco", t.distribucion.decoracion.as_str()),
        ("borde", t.forma.borde_estilo.as_str()),
        ("densidad", t.distribucion.densidad.as_str()),
        ("patron", t.fondo.patron.as_str()),
        ("acento", if c.acento_giro { "giro" } else { "tema" }),
        ("niebla", si(t.efectos.niebla)),
        ("cinta", si(t.efectos.cinta)),
        ("glitch", si(t.efectos.glitch)),
        ("movimiento", t.efectos.movimiento.as_str()),
        ("cursor", t.sprites.cursor.as_str()),
        ("mascota", t.sprites.mascota.as_str()),
        ("mosaico", si(t.tablero.mosaico)),
        ("esquema", if claro { "claro" } else { "oscuro" }),
        ("vidrio", si(e.desenfoque > 0)),
        ("fx", fx.as_str()),
    ] {
        attrs.push_str(&format!(" data-{k}=\"{}\"", crate::util::html(v)));
    }
    Compilado { css, attrs }
}

/// JSON para incrustar en `<script type="application/json">` sin poder cerrar la etiqueta.
pub fn json_seguro<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v)
        .unwrap_or_else(|_| "null".into())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

// ── Tema de la petición en curso (middleware + task-local) ───────────────────────────────────

tokio::task_local! {
    static ACTUAL: Arc<Tema>;
}

pub async fn cargar(db: &sqlx::SqlitePool, org: &str) -> Option<Tema> {
    let txt: Option<String> = sqlx::query_scalar("SELECT json FROM estilos WHERE org_id = ?").bind(org).fetch_optional(db).await.ok().flatten();
    let v: Value = serde_json::from_str(&txt?).ok()?;
    Some(sanear(&v).0)
}

/// Capa de axum: para rutas `/o/{org}/…` carga el estilo del negocio y lo deja disponible a
/// `web::render` durante la petición.
pub async fn capa(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let org = path.strip_prefix("/o/").and_then(|r| r.split('/').next()).filter(|o| !o.is_empty()).map(str::to_string);
    match org {
        Some(o) if !path.ends_with("/eventos") && !path.contains("/estilo/img/") => {
            let tema = cargar(&st.db, &o).await.unwrap_or_else(mistique);
            ACTUAL.scope(Arc::new(tema), next.run(req)).await
        }
        _ => next.run(req).await,
    }
}

/// Contexto `rice` para `base.html`.
/// Fuera de `/o/{org}/…` (pantalla del cliente, accesos, asistente) no hay estilo: se ve el de fábrica.
pub fn contexto() -> Mj {
    let Ok(t) = ACTUAL.try_with(Arc::clone) else {
        return Mj::from(());
    };
    let c = compilar(&t);
    context! {
        css => Mj::from_safe_string(c.css),
        attrs => Mj::from_safe_string(c.attrs),
        json => Mj::from_safe_string(json_seguro(&*t)),
        nombre => t.nombre.clone(),
        barra => t.distribucion.barra.clone(),
        izq => t.distribucion.barra_izq.clone(),
        centro => t.distribucion.barra_centro.clone(),
        der => t.distribucion.barra_der.clone(),
        modulos_barra => MODULOS_BARRA.iter().map(|m| m.0).collect::<Vec<_>>(),
    }
}

// ── Rutas ───────────────────────────────────────────────────────────────────────────────────

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/estilo", get(editor).post(guardar))
        .route("/o/{org}/estilo/restablecer", post(restablecer))
        .route("/o/{org}/estilo/exportar", get(exportar))
        .route("/o/{org}/estilo/imagenes", get(imagenes).post(subir))
        .route("/o/{org}/estilo/imagenes/{id}/borrar", post(borrar_imagen))
        .route("/o/{org}/estilo/img/{id}", get(servir_imagen))
        .route("/estilo/presets.json", get(presets_json))
        .route("/estilo/sanear", post(sanear_ruta))
}

fn error_json(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({"ok": false, "error": msg}))).into_response()
}

/// Quién puede cambiar el estilo del negocio: el mismo criterio que la configuración
/// (dueño de esa empresa, administrador y jurado, que opera los negocios demo).
fn puede_guardar(s: &Sesion, org: &str) -> bool {
    match &s.org {
        Some(mia) => mia == org,
        None => matches!(s.rol.as_str(), "admin" | "jurado"),
    }
}

#[derive(Serialize)]
struct PresetVista {
    id: &'static str,
    nombre: &'static str,
    descripcion: &'static str,
    vitrina: bool,
    tema: Tema,
    muestra: [String; 5],
}

fn presets_vista() -> Vec<PresetVista> {
    PRESETS
        .iter()
        .map(|p| {
            let c = &p.tema.colores;
            PresetVista {
                id: p.id,
                nombre: p.nombre,
                descripcion: p.descripcion,
                vitrina: p.vitrina,
                tema: p.tema.clone(),
                muestra: [c.fondo.clone(), c.panel.clone(), c.texto.clone(), c.acento.clone(), c.acento2.clone()],
            }
        })
        .collect()
}

#[derive(Serialize, sqlx::FromRow)]
struct ImagenFila {
    id: String,
    nombre: String,
    mime: String,
    tam: i64,
}

async fn lista_imagenes(st: &AppState, org: &str) -> Result<Vec<ImagenFila>, AppError> {
    Ok(sqlx::query_as::<_, ImagenFila>("SELECT id, nombre, mime, tam FROM estilo_imagenes WHERE org_id = ? ORDER BY creado, id")
        .bind(org)
        .fetch_all(&st.db)
        .await?)
}

/// `GET /o/{org}/estilo` — el editor.
pub async fn editor(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let guardado = cargar(&st.db, &o.id).await;
    let tema = guardado.clone().unwrap_or_else(mistique);
    let hoy = crate::util::hoy();
    let (cobros_hoy, n_hoy): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(monto_c), 0), COUNT(*) FROM cobros WHERE org_id = ? AND estado = 'pagado' AND substr(pagado_en,1,10) = ?",
    )
    .bind(&o.id)
    .bind(&hoy)
    .fetch_one(&st.db)
    .await?;
    let plugins: Vec<&str> = o.modulos().iter().map(|m| m.titulo).collect();
    let imagenes = lista_imagenes(&st, &o.id).await?;
    web::render(
        &st,
        &s,
        Pagina::org(&o, "estilo"),
        "estilo.html",
        context! {
            tema_org => Mj::from_safe_string(json_seguro(&tema)),
            tiene_propio => guardado.is_some(),
            presets => Mj::from_safe_string(json_seguro(&presets_vista())),
            presets_lista => PRESETS.iter().map(|p| context! { id => p.id, nombre => p.nombre, descripcion => p.descripcion, vitrina => p.vitrina,
                muestra => [p.tema.colores.fondo.clone(), p.tema.colores.panel.clone(), p.tema.colores.texto.clone(), p.tema.colores.acento.clone(), p.tema.colores.acento2.clone()] }).collect::<Vec<_>>(),
            fuentes => FUENTES.iter().map(|f| [f.0, f.1]).collect::<Vec<_>>(),
            stickers => STICKERS.iter().map(|f| context! { id => f.0, nombre => f.1 }).collect::<Vec<_>>(),
            mascotas => MASCOTAS.iter().map(|f| context! { id => f.0, nombre => f.1 }).collect::<Vec<_>>(),
            modulos_barra_cat => MODULOS_BARRA.iter().map(|f| context! { id => f.0, nombre => f.1 }).collect::<Vec<_>>(),
            imagenes => imagenes,
            puede_guardar => puede_guardar(&s, &o.id),
            neo => context! {
                usuario => s.rol.clone(),
                plugins => plugins.join(", "),
                cobros_hoy => cobros_hoy,
                pagos_hoy => n_hoy,
                tema => tema.nombre.clone(),
            },
        },
    )
}

#[derive(Deserialize)]
pub struct Guardar {
    tema: Value,
}

/// `POST /o/{org}/estilo` — aplica el estilo a todo el negocio.
pub async fn guardar(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, Json(g): Json<Guardar>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    if !puede_guardar(&s, &o.id) {
        return Ok(error_json(StatusCode::FORBIDDEN, "No puedes cambiar el estilo de este negocio"));
    }
    let (tema, avisos) = sanear(&g.tema);
    let txt = serde_json::to_string(&tema).map_err(|e| AppError::Interno(e.to_string()))?;
    sqlx::query("INSERT INTO estilos (org_id, json, actualizado) VALUES (?, ?, ?) ON CONFLICT(org_id) DO UPDATE SET json = excluded.json, actualizado = excluded.actualizado")
        .bind(&o.id)
        .bind(&txt)
        .bind(crate::util::ahora_iso())
        .execute(&st.db)
        .await?;
    st.bitacora(&o.id, "sistema", &format!("✦ Nuevo estilo para todo el negocio: {}", tema.nombre), None, None).await;
    Ok(web::json_ok(json!({"ok": true, "tema": tema, "avisos": avisos})))
}

/// `POST /o/{org}/estilo/restablecer` — vuelve al estilo de fábrica.
pub async fn restablecer(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    if !puede_guardar(&s, &o.id) {
        return Ok(error_json(StatusCode::FORBIDDEN, "No puedes cambiar el estilo de este negocio"));
    }
    sqlx::query("DELETE FROM estilos WHERE org_id = ?").bind(&o.id).execute(&st.db).await?;
    Ok(web::json_ok(json!({"ok": true, "tema": mistique()})))
}

/// `GET /o/{org}/estilo/exportar` — descarga `mistique.estilo.json`.
pub async fn exportar(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    let tema = cargar(&st.db, &o.id).await.unwrap_or_else(mistique);
    let txt = serde_json::to_string_pretty(&tema).map_err(|e| AppError::Interno(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"mistique.estilo.json\""),
        ],
        txt,
    )
        .into_response())
}

/// `POST /estilo/sanear` — valida un JSON importado (para aplicarlo sólo en este navegador).
pub async fn sanear_ruta(_s: Sesion, Json(v): Json<Value>) -> Response {
    let tema_v = v.get("tema").cloned().unwrap_or(v);
    let (tema, avisos) = sanear(&tema_v);
    web::json_ok(json!({"ok": true, "tema": tema, "avisos": avisos}))
}

/// `GET /estilo/presets.json`
pub async fn presets_json(_s: Sesion) -> Response {
    ([(header::CACHE_CONTROL, "private, max-age=300")], Json(presets_vista())).into_response()
}

// ── Paquete de sprites propio (imágenes subidas por el negocio) ──────────────────────────────

/// Tipo real del archivo por sus primeros bytes (no por la extensión ni por lo que diga el navegador).
pub fn olfatear(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    let txt = std::str::from_utf8(b).ok()?;
    let t = txt.trim_start_matches('\u{feff}').trim_start();
    let inicio_ok = t.starts_with("<svg") || t.starts_with("<?xml") || t.starts_with("<!--");
    (inicio_ok && t.contains("<svg") && svg_seguro(t)).then_some("image/svg+xml")
}

/// SVG sin scripts, manejadores de eventos, objetos incrustados ni recursos externos.
pub fn svg_seguro(t: &str) -> bool {
    let l = t.to_ascii_lowercase();
    let prohibidos = ["<script", "javascript:", "<foreignobject", "<iframe", "<embed", "<object", "<!entity", "<!doctype", "@import", "data:text", "<use", "<a ", "<a>", "<image", "<link", "<style"];
    if prohibidos.iter().any(|p| l.contains(p)) {
        return false;
    }
    if l.contains("href") || l.contains("url(") {
        return false;
    }
    // Elementos activos por nombre local: en XML un prefijo de espacio de nombres (`<svg:script>`,
    // `<x:foreignObject xmlns:x="…">`) nombra el mismo elemento y la búsqueda de texto no lo ve.
    const ACTIVOS: &[&str] = &["script", "foreignobject", "iframe", "embed", "object", "use", "a", "image", "link", "style", "handler", "listener", "meta", "base"];
    for trozo in l.split('<').skip(1) {
        let nombre: &str = trozo.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
        if nombre.contains(':') && ACTIVOS.contains(&nombre.rsplit(':').next().unwrap_or("")) {
            return false;
        }
    }
    // Atributos on*= (onload, onclick…).
    let b = l.as_bytes();
    for i in 1..b.len().saturating_sub(3) {
        if (b[i - 1].is_ascii_whitespace() || b[i - 1] == b'/' || b[i - 1] == b'"' || b[i - 1] == b'\'') && b[i] == b'o' && b[i + 1] == b'n' {
            let resto = &l[i + 2..];
            let nombre: String = resto.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
            if !nombre.is_empty() && resto[nombre.len()..].trim_start().starts_with('=') {
                return false;
            }
        }
    }
    true
}

pub async fn imagenes(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    Ok(web::json_ok(json!({"ok": true, "imagenes": lista_imagenes(&st, &o.id).await?})))
}

/// `POST /o/{org}/estilo/imagenes` (multipart, campo `archivo`).
pub async fn subir(State(st): State<AppState>, s: Sesion, Path(org): Path<String>, mut mp: Multipart) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    if !puede_guardar(&s, &o.id) {
        return Ok(error_json(StatusCode::FORBIDDEN, "No puedes subir imágenes a este negocio"));
    }
    if !st.permitir(&format!("estilo-img:{}", o.id), 30, 3600) {
        return Ok(error_json(StatusCode::TOO_MANY_REQUESTS, "Demasiadas imágenes en una hora; intenta más tarde"));
    }
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM estilo_imagenes WHERE org_id = ?").bind(&o.id).fetch_one(&st.db).await?;
    if n >= MAX_IMAGENES_ORG {
        return Ok(error_json(StatusCode::BAD_REQUEST, "Llegaste al máximo de 40 imágenes; borra alguna primero"));
    }
    while let Some(campo) = mp.next_field().await.map_err(|e| AppError::Solicitud(format!("Archivo ilegible: {e}")))? {
        if campo.name() != Some("archivo") {
            continue;
        }
        let nombre: String = campo
            .file_name()
            .unwrap_or("imagen")
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_.".contains(*c))
            .take(60)
            .collect();
        let datos = campo.bytes().await.map_err(|e| AppError::Solicitud(format!("Archivo ilegible: {e}")))?;
        if datos.len() > MAX_IMAGEN {
            return Ok(error_json(StatusCode::PAYLOAD_TOO_LARGE, "La imagen pesa más de 1.5 MB"));
        }
        let Some(mime) = olfatear(&datos) else {
            return Ok(error_json(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Sólo PNG, GIF, JPG, WebP o SVG sin scripts"));
        };
        let id = ulid::Ulid::new().to_string();
        sqlx::query("INSERT INTO estilo_imagenes (id, org_id, nombre, mime, tam, datos, creado) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(&o.id)
            .bind(if nombre.is_empty() { "imagen".to_string() } else { nombre.clone() })
            .bind(mime)
            .bind(datos.len() as i64)
            .bind(datos.to_vec())
            .bind(crate::util::ahora_iso())
            .execute(&st.db)
            .await?;
        return Ok(web::json_ok(json!({"ok": true, "id": id, "nombre": nombre, "mime": mime, "url": format!("/o/{}/estilo/img/{id}", o.id)})));
    }
    Ok(error_json(StatusCode::BAD_REQUEST, "Falta el archivo"))
}

pub async fn borrar_imagen(State(st): State<AppState>, s: Sesion, Path((org, id)): Path<(String, String)>) -> Result<Response, AppError> {
    let o = web::org(&st, &org).await?;
    if !puede_guardar(&s, &o.id) {
        return Ok(error_json(StatusCode::FORBIDDEN, "No puedes borrar imágenes de este negocio"));
    }
    sqlx::query("DELETE FROM estilo_imagenes WHERE id = ? AND org_id = ?").bind(&id).bind(&o.id).execute(&st.db).await?;
    Ok(web::json_ok(json!({"ok": true})))
}

/// `GET /o/{org}/estilo/img/{id}` — misma procedencia, con CSP que impide ejecutar nada.
pub async fn servir_imagen(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, String)>) -> Result<Response, AppError> {
    if !es_ulid(&id) {
        return Err(AppError::NoEncontrado);
    }
    let fila: Option<(String, Vec<u8>)> = sqlx::query_as("SELECT mime, datos FROM estilo_imagenes WHERE id = ? AND org_id = ?")
        .bind(&id)
        .bind(&org)
        .fetch_optional(&st.db)
        .await?;
    let (mime, datos) = fila.ok_or(AppError::NoEncontrado)?;
    let mut r = Response::new(Body::from(datos));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; sandbox"));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("inline"));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request as Req;
    use tower::ServiceExt;

    #[test]
    fn mistique_compila_igual_que_el_css_de_fabrica() {
        let c = compilar(&mistique());
        for v in ["--fondo:#04050A;", "--panel:#0E1428;", "--panel-2:#151D3A;", "--texto:#F5F7FF;", "--radio:16px;", "--rice-alfa:90%;", "--rice-alfa2:78%;"] {
            assert!(c.css.contains(v), "{v} en {}", c.css);
        }
        assert!(c.attrs.contains("data-lado=\"izquierda\"") && c.attrs.contains("data-acento=\"giro\""));
        let (t, avisos) = sanear(&serde_json::to_value(mistique()).unwrap());
        assert_eq!(t, mistique());
        assert!(avisos.is_empty(), "{avisos:?}");
    }

    #[test]
    fn rechaza_inyeccion_de_css_y_html() {
        let malo = json!({
            "nombre": "</style><script>alert(1)</script>",
            "colores": {"fondo": "#000;}</style><script>alert(1)</script>", "texto": "red", "acento": "url(javascript:alert(1))"},
            "tipografia": {"texto": "Comic Sans\"; } body { display:none"},
            "fondo": {"patron": "imagen", "imagen": "url(javascript:alert(1))"},
            "distribucion": {"lateral": "</style>"},
            "sprites": {"colocados": [{"s": "<img src=x onerror=alert(1)>", "x": 10, "y": 10}]},
            "extra": {"css": "body{display:none}"}
        });
        let (t, avisos) = sanear(&malo);
        let c = compilar(&t);
        let todo = format!("{}{}{}", c.css, c.attrs, json_seguro(&t));
        for prohibido in ["</style", "<script", "javascript:", "display:none", "Comic", "onerror", "<img"] {
            assert!(!todo.contains(prohibido), "se coló «{prohibido}»");
        }
        assert_eq!(t.colores.fondo, "#04050A");
        assert_eq!(t.colores.acento, "#4D7CFF");
        assert_eq!(t.fondo.imagen, "");
        assert_eq!(t.fondo.patron, "ninguno");
        assert_eq!(t.distribucion.lateral, "izquierda");
        assert!(t.sprites.colocados.is_empty());
        assert!(!t.nombre.contains('<') && !t.nombre.contains('/'));
        assert!(avisos.len() >= 5, "{avisos:?}");
        // data: sólo raster en base64; SVG o texto no.
        assert!(!imagen_valida("data:image/svg+xml,<svg onload=alert(1)>"));
        assert!(!imagen_valida("data:text/html;base64,PHNjcmlwdD4="));
        assert!(!imagen_valida("https://malo.example/x.png"));
        assert!(!imagen_valida("//malo.example/x.png"));
        assert!(!imagen_valida("/static/../../etc/passwd.png"));
        assert!(imagen_valida("data:image/png;base64,iVBORw0KGgo="));
        assert!(imagen_valida("/static/sprites/cursor-pixel.svg"));
        assert!(imagen_valida("/o/pulso-estudio/estilo/img/01JF0000000000000000000000"));
    }

    #[test]
    fn numeros_fuera_de_rango_se_acotan() {
        let (t, avisos) = sanear(&json!({
            "forma": {"radio": 9999, "borde": -4},
            "tipografia": {"escala": 40},
            "efectos": {"grano": 7, "jitter": -3, "opacidad": 0, "desenfoque": "mucho"},
            "distribucion": {"hueco": 1e9, "ancho_lateral": 5},
            "sprites": {"colocados": [{"s": "estrella", "x": 400, "y": -9, "t": 9000, "r": 720}]},
            "tablero": {"fichas": {"kpi-0": {"x": 11, "y": 2, "w": 12, "h": 99}, "MAL ID": {"x": 0}}}
        }));
        assert_eq!((t.forma.radio, t.forma.borde), (28, 0));
        assert_eq!(t.tipografia.escala, 1.25);
        assert_eq!((t.efectos.grano, t.efectos.jitter, t.efectos.opacidad, t.efectos.desenfoque), (1.0, 0.0, 0.3, 0));
        assert_eq!((t.distribucion.hueco, t.distribucion.ancho_lateral), (40, 200));
        let st = &t.sprites.colocados[0];
        assert_eq!((st.x, st.y, st.t, st.r), (100.0, 0.0, 256, 180));
        let f = t.tablero.fichas["kpi-0"];
        assert_eq!((f.x, f.w, f.h), (0, 12, 24), "x + w nunca pasa de 12 columnas");
        assert!(!t.tablero.fichas.contains_key("MAL ID"));
        assert!(avisos.iter().any(|a| a.contains("forma.radio")));
    }

    #[test]
    fn presets_y_vitrinas_son_validos_y_legibles() {
        assert!(PRESETS.len() >= 12);
        for p in PRESETS.iter() {
            let (t, avisos) = sanear(&serde_json::to_value(&p.tema).unwrap());
            assert_eq!(t, p.tema, "{} se conserva al re-sanear", p.id);
            assert!(avisos.is_empty(), "{}: {avisos:?}", p.id);
            let c = &p.tema.colores;
            assert!(contraste(&c.texto, &c.panel) >= 4.5, "{}: texto/panel {:.2}", p.id, contraste(&c.texto, &c.panel));
            assert!(contraste(&c.tenue, &c.panel) >= 4.5, "{}: tenue/panel {:.2}", p.id, contraste(&c.tenue, &c.panel));
            if !c.acento_giro {
                assert!(contraste(&sobre_acento(c), &c.acento) >= 4.5, "{}: botón de acento", p.id);
            }
        }
        assert!(preset("diva-digital").is_some_and(|p| p.vitrina) && preset("gran-travesia").is_some_and(|p| p.vitrina));
    }

    #[test]
    fn olfatea_imagenes_y_rechaza_svg_con_scripts() {
        assert_eq!(olfatear(b"\x89PNG\r\n\x1a\nxxxx"), Some("image/png"));
        assert_eq!(olfatear(b"GIF89a...."), Some("image/gif"));
        assert_eq!(olfatear(b"<svg xmlns='http://www.w3.org/2000/svg'><rect width='4' height='4'/></svg>"), Some("image/svg+xml"));
        assert_eq!(olfatear(b"<svg><script>alert(1)</script></svg>"), None);
        assert_eq!(olfatear(b"<svg onload=\"alert(1)\"></svg>"), None);
        assert_eq!(olfatear(b"<svg><a href=\"javascript:alert(1)\"/></svg>"), None);
        // Con prefijo de espacio de nombres siguen siendo <script> / <foreignObject> para el navegador.
        assert_eq!(olfatear(b"<svg xmlns='http://www.w3.org/2000/svg' xmlns:s='http://www.w3.org/2000/svg'><s:script>alert(1)</s:script></svg>"), None);
        assert_eq!(olfatear(b"<svg xmlns='http://www.w3.org/2000/svg' xmlns:h='http://www.w3.org/1999/xhtml'><h:script>alert(1)</h:script></svg>"), None);
        assert_eq!(olfatear(b"<svg:svg xmlns:svg='http://www.w3.org/2000/svg'><svg:foreignObject><p>x</p></svg:foreignObject></svg:svg>"), None);
        assert_eq!(olfatear(b"<svg xmlns='http://www.w3.org/2000/svg' xmlns:x='http://www.w3.org/2000/svg'><x:rect width='4' height='4'/><desc>a:script no es una etiqueta</desc></svg>"), Some("image/svg+xml"));
        assert_eq!(olfatear(b"<html><body>hola</body></html>"), None);
        assert_eq!(olfatear(b"MZ\x90\x00 ejecutable"), None);
    }

    fn cookie_dueno(st: &AppState, org: &str) -> (String, String) {
        let ahora = chrono::Utc::now().timestamp();
        let v = crate::auth::emitir_org(&st.cfg.session_secret, "dueno", Some(org), ahora);
        let s = crate::auth::leer(&st.cfg.session_secret, &v, ahora).unwrap();
        (format!("mistique_sesion={v}"), s.csrf)
    }

    async fn pedir(st: &AppState, r: Req<Body>) -> (StatusCode, String) {
        let r = crate::app(st.clone()).oneshot(r).await.unwrap();
        let s = r.status();
        let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
        (s, String::from_utf8_lossy(&b).to_string())
    }

    #[tokio::test]
    async fn editor_con_permisos_por_negocio() {
        let st = crate::pruebas::estado().await;
        let (jurado, _) = crate::pruebas::cookie(&st, "jurado");
        let (s, b) = pedir(&st, Req::get("/o/hospital-valle-alto/estilo").header("cookie", &jurado).body(Body::empty()).unwrap()).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b.contains("Colores") && b.contains("Tipografía") && b.contains("Sube solo imágenes que tengas derecho a usar."));
        assert!(b.contains("id=\"rice\""), "el estilo se inyecta en base.html");
        // Fuera de /o/{org} (p. ej. /accesos) se ve el estilo de fábrica, sin motor.
        let (admin, _) = crate::pruebas::cookie(&st, "admin");
        let (s, b) = pedir(&st, Req::get("/accesos").header("cookie", &admin).body(Body::empty()).unwrap()).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(!b.contains("id=\"rice\"") && !b.contains("rice.js"));

        // Dueño de otro negocio: 403 en el editor y al guardar.
        let (ajeno, csrf_ajeno) = cookie_dueno(&st, "colegio-aurora");
        let (s, _) = pedir(&st, Req::get("/o/hospital-valle-alto/estilo").header("cookie", &ajeno).body(Body::empty()).unwrap()).await;
        assert_eq!(s, StatusCode::FORBIDDEN);
        let cuerpo = json!({"tema": {"base": "brasa"}}).to_string();
        let (s, _) = pedir(
            &st,
            Req::post("/o/hospital-valle-alto/estilo")
                .header("cookie", &ajeno)
                .header("x-csrf", &csrf_ajeno)
                .header("content-type", "application/json")
                .body(Body::from(cuerpo.clone()))
                .unwrap(),
        )
        .await;
        assert_eq!(s, StatusCode::FORBIDDEN);

        // Dueño del negocio: guarda (saneado) y el tablero ya trae el nuevo estilo.
        let (mio, csrf) = cookie_dueno(&st, "hospital-valle-alto");
        let malo = json!({"tema": {"base": "brasa", "nombre": "Mi escritorio", "colores": {"fondo": "#111;}</style><script>x()</script>"}}}).to_string();
        let (s, b) = pedir(
            &st,
            Req::post("/o/hospital-valle-alto/estilo")
                .header("cookie", &mio)
                .header("x-csrf", &csrf)
                .header("content-type", "application/json")
                .body(Body::from(malo))
                .unwrap(),
        )
        .await;
        assert_eq!(s, StatusCode::OK, "{b}");
        assert!(b.contains("\"ok\":true") && b.contains("colores.fondo"));
        let (s, b) = pedir(&st, Req::get("/o/hospital-valle-alto").header("cookie", &mio).body(Body::empty()).unwrap()).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("--fondo:#282828;") && b.contains("data-rice-base=\"brasa\""), "tablero con el estilo guardado");
        assert!(!b.contains("<script>x()"));
        // Otro negocio no cambia.
        let (_, b) = pedir(&st, Req::get("/o/colegio-aurora").header("cookie", &jurado).body(Body::empty()).unwrap()).await;
        assert!(b.contains("--fondo:#04050A;"));
        // Exportar.
        let (s, b) = pedir(&st, Req::get("/o/hospital-valle-alto/estilo/exportar").header("cookie", &mio).body(Body::empty()).unwrap()).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("\"base\": \"brasa\""));
    }

    #[tokio::test]
    async fn imagenes_propias_se_olfatean_y_se_sirven_del_mismo_origen() {
        let st = crate::pruebas::estado().await;
        let (mio, csrf) = cookie_dueno(&st, "pulso-estudio");
        let multipart = |datos: &[u8]| {
            let mut b = b"--XX\r\nContent-Disposition: form-data; name=\"archivo\"; filename=\"mi.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
            b.extend_from_slice(datos);
            b.extend_from_slice(b"\r\n--XX--\r\n");
            Req::post("/o/pulso-estudio/estilo/imagenes")
                .header("cookie", &mio)
                .header("x-csrf", &csrf)
                .header("content-type", "multipart/form-data; boundary=XX")
                .body(Body::from(b))
                .unwrap()
        };
        let (s, _) = pedir(&st, multipart(b"<html><script>alert(1)</script></html>")).await;
        assert_eq!(s, StatusCode::UNSUPPORTED_MEDIA_TYPE, "un HTML disfrazado de PNG se rechaza");
        let (s, b) = pedir(&st, multipart(b"\x89PNG\r\n\x1a\n0000")).await;
        assert_eq!(s, StatusCode::OK, "{b}");
        let v: Value = serde_json::from_str(&b).unwrap();
        let url = v["url"].as_str().unwrap().to_string();
        let r = crate::app(st.clone()).oneshot(Req::get(&url).header("cookie", &mio).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "image/png");
        assert!(r.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap().contains("sandbox"));
        assert_eq!(r.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        // Otra empresa no la ve.
        let (ajeno, _) = cookie_dueno(&st, "colegio-aurora");
        let r = crate::app(st.clone()).oneshot(Req::get(&url).header("cookie", &ajeno).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }
}
