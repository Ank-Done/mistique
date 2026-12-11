//! Estudio de voz (sólo el dueño). Graba frases en WAV 48 kHz mono 16 bits, sin procesar, para:
//! (a) clonar su voz como narrador del video demo y (b) analizar su estilo al hablar (muletillas,
//! ritmo, pausas) y reescribir el guion para que suene a él.
//!
//! Las grabaciones viven en `{DATA_DIR}/voz/` (privadas, nunca en git) junto con `manifiesto.json`,
//! que leen los scripts de `tools/voz/`. Rutas:
//! - `GET  /voz`                         estudio (grabadora en el navegador)
//! - `POST /voz/muestras?frase=<id>`     cuerpo = WAV crudo; reemplaza la toma anterior de esa frase
//! - `GET  /voz/muestras/{id}.wav`       escuchar una toma
//! - `POST /voz/muestras/{id}/borrar`    borrar una toma
//! - `GET  /voz/manifiesto.json`         lista de tomas con su texto, tipo y duración

use std::path::{Path as RutaFs, PathBuf};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use minijinja::context;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::auth::Admin;
use crate::state::AppState;
use crate::web::{self, AppError, Pagina};

/// Tamaño máximo de una toma (≈ 3.6 min a 48 kHz mono 16 bits).
pub const MAX_BYTES: usize = 20 * 1024 * 1024;
/// Meta de grabación: ~10 min sirven para el análisis de estilo.
pub const OBJETIVO_SEG: i64 = 600;
/// Mínimo de audio limpio para clonar con XTTS-v2 / F5-TTS.
pub const MINIMO_CLON_SEG: i64 = 60;
const MIN_DURACION_MS: i64 = 500;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Sesion {
    pub id: &'static str,
    pub titulo: &'static str,
    pub descripcion: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Frase {
    pub id: &'static str,
    /// fonetica | guion | espontanea | emocion
    pub tipo: &'static str,
    pub texto: &'static str,
    /// Indicación de lectura (cómo decirlo).
    pub indicacion: &'static str,
    /// Duración sugerida en segundos.
    pub seg: u32,
}

pub const SESIONES: &[Sesion] = &[
    Sesion {
        id: "fonetica",
        titulo: "1 · Lectura fonética",
        descripcion: "Frases que cubren todos los sonidos del español de México. Léelas con tu voz normal, sin actuar.",
    },
    Sesion {
        id: "guion",
        titulo: "2 · Líneas del guion",
        descripcion: "Frases del video demo. Dilas como si ya estuvieras narrando el video.",
    },
    Sesion {
        id: "espontanea",
        titulo: "3 · Habla espontánea",
        descripcion: "Habla libre de 30 a 60 segundos. No leas: platica. Aquí salen tus muletillas y tu ritmo real.",
    },
    Sesion {
        id: "emocion",
        titulo: "4 · Emociones y energía",
        descripcion: "La misma voz con distinta energía, para que el narrador no suene plano.",
    },
];

const LEE: &str = "Léela con tu voz normal, a tu ritmo.";
const NARRA: &str = "Como narrador del video: claro, con energía, sin prisa.";
const LIBRE: &str = "Habla libre 30–60 s. No leas; si te equivocas, sigue como en una plática.";

pub const FRASES: &[Frase] = &[
    // 1 · Fonética (rr, ll/y, ñ, x = /x/ y /ks/ y /s/, tl, grupos con s, diptongos, hiatos, preguntas, exclamaciones).
    Frase { id: "f01", tipo: "fonetica", texto: "El perro de Rosa corrió por la carretera rumbo al barrio de Iztapalapa.", indicacion: LEE, seg: 5 },
    Frase { id: "f02", tipo: "fonetica", texto: "En México, Oaxaca y Xalapa la equis suena como jota, pero en taxi y examen suena como ks.", indicacion: LEE, seg: 7 },
    Frase { id: "f03", tipo: "fonetica", texto: "Yo me llamo Guillermo, y ayer llovió tanto que la calle se llenó de charcos.", indicacion: LEE, seg: 5 },
    Frase { id: "f04", tipo: "fonetica", texto: "El niño soñaba con una piñata llena de cacahuates, mandarinas y caña.", indicacion: LEE, seg: 5 },
    Frase { id: "f05", tipo: "fonetica", texto: "¿Ya pagaste la colegiatura de marzo o todavía tienes que ir al banco?", indicacion: "Pregunta de verdad, con la entonación que subes al final.", seg: 4 },
    Frase { id: "f06", tipo: "fonetica", texto: "¡Qué padre! ¡Por fin llegó la transferencia y ni tuve que hacer fila!", indicacion: "Exclamación genuina, con gusto.", seg: 4 },
    Frase { id: "f07", tipo: "fonetica", texto: "Construimos instrumentos transparentes para transportar estrellas.", indicacion: LEE, seg: 4 },
    Frase { id: "f08", tipo: "fonetica", texto: "Xochimilco, Tlalpan y Tlaxcala quedan cerca de la Ciudad de México.", indicacion: LEE, seg: 4 },
    Frase { id: "f09", tipo: "fonetica", texto: "Cuidado con el huevo: el aire de la ciudad lo puede enfriar en un ratito.", indicacion: LEE, seg: 5 },
    Frase { id: "f10", tipo: "fonetica", texto: "Mi abuela guardaba el aguacate en el baúl, junto al maíz, la miel y el país de sus recuerdos.", indicacion: LEE, seg: 6 },
    Frase { id: "f11", tipo: "fonetica", texto: "Seis jóvenes jugaban ajedrez junto a la iglesia mientras caía la tarde.", indicacion: LEE, seg: 5 },
    Frase { id: "f12", tipo: "fonetica", texto: "La gerente de la farmacia pidió siete jarabes, quince gasas y un gel antibacterial.", indicacion: LEE, seg: 5 },
    Frase { id: "f13", tipo: "fonetica", texto: "Fíjate que el viernes vamos a ver el partido del Tri en casa de Beto.", indicacion: "Como si se lo contaras a un amigo.", seg: 4 },
    Frase { id: "f14", tipo: "fonetica", texto: "Hubo un apagón en la colonia y tuvimos que cobrar en efectivo toda la noche.", indicacion: LEE, seg: 5 },
    Frase { id: "f15", tipo: "fonetica", texto: "El doctor Ramírez atiende de lunes a sábado, de nueve de la mañana a dos de la tarde.", indicacion: LEE, seg: 5 },
    Frase { id: "f16", tipo: "fonetica", texto: "Son mil doscientos cuarenta y nueve pesos con cincuenta centavos. ¿Cómo va a pagar?", indicacion: "Como cajero amable.", seg: 5 },
    Frase { id: "f17", tipo: "fonetica", texto: "El chef preparó chilaquiles, pozole y tlayudas con queso Oaxaca y epazote.", indicacion: LEE, seg: 5 },
    Frase { id: "f18", tipo: "fonetica", texto: "¿A poco no te dijeron? Mañana abren la nueva sucursal en Monterrey.", indicacion: "Sorpresa, tono de chisme.", seg: 4 },
    Frase { id: "f19", tipo: "fonetica", texto: "Tres tristes tigres tragaban trigo en un trigal.", indicacion: "Sin prisa, pronunciando bien cada tr.", seg: 4 },
    Frase { id: "f20", tipo: "fonetica", texto: "El pájaro cantó, el bebé lloró y el reloj marcó las doce en punto.", indicacion: LEE, seg: 4 },
    Frase { id: "f21", tipo: "fonetica", texto: "Ojalá que el próximo examen de admisión sea en agosto y no en julio.", indicacion: LEE, seg: 4 },
    Frase { id: "f22", tipo: "fonetica", texto: "Buenas tardes, bienvenidos. Les voy a contar cómo funciona Mistique.", indicacion: "Como si abrieras una presentación.", seg: 4 },
    Frase {
        id: "f23",
        tipo: "fonetica",
        texto: "El viento del norte y el sol porfiaban sobre cuál de ellos era el más fuerte, cuando acertó a pasar un viajero envuelto en ancha capa. Convinieron en que quien antes lograra obligar al viajero a quitarse la capa sería considerado más poderoso. El viento del norte sopló con gran furia, pero cuanto más soplaba, más se arrebujaba en su capa el viajero; por fin, el viento del norte abandonó la empresa. Entonces brilló el sol con ardor, e inmediatamente se despojó de su capa el viajero; por lo que el viento del norte hubo de reconocer la superioridad del sol.",
        indicacion: "Lectura corrida de ~30 s. Lee tranquilo, como un cuento.",
        seg: 32,
    },
    // 2 · Guion del video demo.
    Frase { id: "g01", tipo: "guion", texto: "¿Cuánto te cuesta cobrar? Para un hospital, una escuela o un restaurante, cada pago con tarjeta se lleva una comisión.", indicacion: NARRA, seg: 7 },
    Frase { id: "g02", tipo: "guion", texto: "Filas en la caja, colegiaturas atrasadas, cuentas que nadie concilia. Cobrar no debería ser tan difícil.", indicacion: NARRA, seg: 7 },
    Frase { id: "g03", tipo: "guion", texto: "Les presento Mistique: una sola plataforma de cobro con CoDi que cambia de forma según tu negocio.", indicacion: NARRA, seg: 6 },
    Frase { id: "g04", tipo: "guion", texto: "Mistique cambia de forma. Hoy es un hospital: agenda, consultorios y cobro de consultas.", indicacion: NARRA, seg: 6 },
    Frase { id: "g05", tipo: "guion", texto: "Agendo una cita, Mistique genera un cobro CoDi con pey y al paciente le llega la notificación a su celular.", indicacion: NARRA, seg: 7 },
    Frase { id: "g06", tipo: "guion", texto: "El paciente paga desde la app de su banco. pey nos manda un webhook firmado y la cita se confirma sola.", indicacion: NARRA, seg: 7 },
    Frase { id: "g07", tipo: "guion", texto: "Ahora es una escuela: colegiaturas, becas y recordatorios. Cada mamá paga con un QR, sin comisión de tarjeta.", indicacion: NARRA, seg: 7 },
    Frase { id: "g08", tipo: "guion", texto: "Y ahora es un restaurante: mesas, comandas e inventario. La cuenta se paga en la mesa escaneando el código.", indicacion: NARRA, seg: 7 },
    Frase { id: "g09", tipo: "guion", texto: "Cada pago llega directo a la cuenta CLABE del negocio, con su comprobante listo y conciliado en tiempo real.", indicacion: NARRA, seg: 7 },
    Frase { id: "g10", tipo: "guion", texto: "Mistique: un negocio, muchas formas, una sola manera de cobrar. Cobra con CoDi, cobra con pey.", indicacion: "Cierre: más lento, con aplomo.", seg: 6 },
    // 3 · Espontáneas (muletillas, ritmo, fraseo).
    Frase { id: "e01", tipo: "espontanea", texto: "Explícale a un amigo qué es CoDi, como se lo explicarías en una carne asada.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e02", tipo: "espontanea", texto: "Cuenta qué te emociona del hackatón y por qué decidiste construir Mistique.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e03", tipo: "espontanea", texto: "Narra en voz alta lo que haces al cobrar en un restaurante, paso a paso, como si estuvieras ahí.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e04", tipo: "espontanea", texto: "Platica la peor experiencia que hayas tenido haciendo fila para pagar algo.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e05", tipo: "espontanea", texto: "Explícale a tu tía, que tiene una papelería, por qué le conviene cobrar con un QR de CoDi.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e06", tipo: "espontanea", texto: "Describe tu día de ayer desde que te levantaste, sin pensarlo mucho.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e07", tipo: "espontanea", texto: "Explícale al director de una escuela el problema de cobrar colegiaturas y cómo lo resolverías.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e08", tipo: "espontanea", texto: "Recomienda tu taquería favorita y convence a alguien de ir hoy mismo.", indicacion: LIBRE, seg: 40 },
    Frase { id: "e09", tipo: "espontanea", texto: "El jurado te pregunta: «¿y esto en qué se diferencia de una terminal de tarjetas?». Contesta con tus palabras.", indicacion: LIBRE, seg: 45 },
    Frase { id: "e10", tipo: "espontanea", texto: "Cuenta una anécdota graciosa de algún proyecto que se te haya complicado.", indicacion: LIBRE, seg: 45 },
    // 4 · Emoción y energía.
    Frase { id: "m01", tipo: "emocion", texto: "¡No lo puedo creer! El pago llegó en dos segundos y la cita ya está confirmada. ¡Esto sí es magia!", indicacion: "Emocionado: mucha energía, sonríe al hablar.", seg: 6 },
    Frase { id: "m02", tipo: "emocion", texto: "Respira. Aquí no hay prisa: el paciente paga desde su celular y tú sigues atendiendo con calma.", indicacion: "Calmado: lento, voz grave y suave.", seg: 7 },
    Frase { id: "m03", tipo: "emocion", texto: "Señoras y señores del jurado: Mistique resuelve un problema real de millones de negocios mexicanos, y hoy se lo vamos a demostrar en vivo.", indicacion: "Presentando ante el jurado: seguro, pausado, proyectando la voz.", seg: 9 },
    Frase { id: "m04", tipo: "emocion", texto: "Oye, ¿y si te dijera que puedes cobrar sin terminal, sin comisión de tarjeta y sin hacer fila? ¿A poco no suena bien?", indicacion: "Cómplice, como platicando con un cliente.", seg: 7 },
];

pub fn frase(id: &str) -> Option<&'static Frase> {
    let id = id_seguro(id)?;
    FRASES.iter().find(|f| f.id == id)
}

/// Identificador de frase seguro para usarse en nombres de archivo: `[a-z0-9_-]{1,40}`.
pub fn id_seguro(id: &str) -> Option<&str> {
    let ok = !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    ok.then_some(id)
}

/// Nombre de archivo plano dentro de `voz/` (sin separadores ni `..`), terminado en `.wav`.
pub fn archivo_seguro(nombre: &str) -> Option<&str> {
    let base = nombre.strip_suffix(".wav")?;
    let ok = !base.is_empty()
        && base.len() <= 80
        && !base.starts_with(['.', '-'])
        && base.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(nombre)
}

fn dir_voz(st: &AppState) -> PathBuf {
    st.cfg.data_dir.join("voz")
}

fn ruta_archivo(dir: &RutaFs, nombre: &str) -> Option<PathBuf> {
    archivo_seguro(nombre).map(|n| dir.join(n))
}

// ---------------------------------------------------------------------------------------------
// WAV
// ---------------------------------------------------------------------------------------------

/// Datos de un WAV ya validado y sus métricas de nivel (canal 1).
#[derive(Debug, Clone, PartialEq)]
pub struct InfoWav {
    /// 1 = PCM entero, 3 = flotante.
    pub formato: u16,
    pub canales: u16,
    pub frecuencia: u32,
    pub bits: u16,
    pub cuadros: u64,
    pub duracion_ms: i64,
    pub pico_dbfs: f64,
    pub rms_dbfs: f64,
    /// Muestras saturadas (|x| ≥ 0.999).
    pub recortes: i64,
}

fn u16_le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn a_dbfs(v: f64) -> f64 {
    if v <= 1e-6 { -120.0 } else { (20.0 * v.log10() * 10.0).round() / 10.0 }
}

fn muestra(x: &[u8], formato: u16, bits: u16) -> f64 {
    match (formato, bits, x) {
        (1, 16, [a, b, ..]) => f64::from(i16::from_le_bytes([*a, *b])) / 32768.0,
        (1, 24, [a, b, c, ..]) => f64::from(i32::from_le_bytes([0, *a, *b, *c]) >> 8) / 8_388_608.0,
        (1, 32, [a, b, c, d, ..]) => f64::from(i32::from_le_bytes([*a, *b, *c, *d])) / 2_147_483_648.0,
        (3, 32, [a, b, c, d, ..]) => f64::from(f32::from_le_bytes([*a, *b, *c, *d])),
        _ => 0.0,
    }
}

/// Valida la cabecera RIFF/WAVE (PCM 16/24/32 bits o flotante 32), calcula duración y niveles.
pub fn analizar_wav(b: &[u8]) -> Result<InfoWav, String> {
    const NO_WAV: &str = "El archivo no es un WAV válido";
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(NO_WAV.into());
    }
    let mut fmt: Option<(u16, u16, u32, u16, u16)> = None;
    let mut datos: Option<&[u8]> = None;
    let mut i = 12usize;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let tam = u32_le(b, i + 4).ok_or(NO_WAV)? as usize;
        let ini = i + 8;
        // Grabadoras en vivo a veces dejan el tamaño de `data` en 0xFFFFFFFF: se recorta a lo que hay.
        let fin = ini.saturating_add(tam).min(b.len());
        match id {
            b"fmt " => {
                if fin - ini < 16 {
                    return Err(NO_WAV.into());
                }
                let mut formato = u16_le(b, ini).ok_or(NO_WAV)?;
                let canales = u16_le(b, ini + 2).ok_or(NO_WAV)?;
                let frecuencia = u32_le(b, ini + 4).ok_or(NO_WAV)?;
                let alineacion = u16_le(b, ini + 12).ok_or(NO_WAV)?;
                let bits = u16_le(b, ini + 14).ok_or(NO_WAV)?;
                if formato == 0xFFFE {
                    // WAVE_FORMAT_EXTENSIBLE: el subformato son los 2 primeros bytes del GUID.
                    formato = u16_le(b, ini + 24).ok_or(NO_WAV)?;
                }
                fmt = Some((formato, canales, frecuencia, alineacion, bits));
            }
            b"data" => {
                datos = Some(&b[ini..fin]);
                break;
            }
            _ => {}
        }
        i = ini.saturating_add(tam).saturating_add(tam & 1);
    }
    let (formato, canales, frecuencia, alineacion, bits) = fmt.ok_or("Al WAV le falta el bloque «fmt »")?;
    let datos = datos.ok_or("Al WAV le falta el bloque de audio («data»)")?;
    if !matches!((formato, bits), (1, 16) | (1, 24) | (1, 32) | (3, 32)) {
        return Err("Formato no soportado: usa PCM de 16 bits (o 24/32 bits)".into());
    }
    if !(1..=2).contains(&canales) {
        return Err("El WAV debe ser mono o estéreo".into());
    }
    if !(8_000..=192_000).contains(&frecuencia) {
        return Err("Frecuencia de muestreo fuera de rango".into());
    }
    let bytes_muestra = usize::from(bits / 8);
    if usize::from(alineacion) != bytes_muestra * usize::from(canales) {
        return Err(NO_WAV.into());
    }
    let mut pico = 0f64;
    let mut suma = 0f64;
    let mut recortes = 0i64;
    let mut cuadros = 0u64;
    for c in datos.chunks_exact(usize::from(alineacion)) {
        let x = muestra(&c[..bytes_muestra], formato, bits).abs();
        pico = pico.max(x);
        suma += x * x;
        if x >= 0.999 {
            recortes += 1;
        }
        cuadros += 1;
    }
    let rms = if cuadros > 0 { (suma / cuadros as f64).sqrt() } else { 0.0 };
    Ok(InfoWav {
        formato,
        canales,
        frecuencia,
        bits,
        cuadros,
        duracion_ms: (cuadros * 1000 / u64::from(frecuencia)) as i64,
        pico_dbfs: a_dbfs(pico),
        rms_dbfs: a_dbfs(rms),
        recortes,
    })
}

// ---------------------------------------------------------------------------------------------
// Base de datos y manifiesto
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Muestra {
    pub id: i64,
    pub frase_id: String,
    pub archivo: String,
    pub duracion_ms: i64,
    pub pico_dbfs: f64,
    pub rms_dbfs: f64,
    pub recortes: i64,
    pub creado: String,
}

const COLUMNAS: &str = "id, frase_id, archivo, duracion_ms, pico_dbfs, rms_dbfs, recortes, creado";

async fn listar(st: &AppState) -> Result<Vec<Muestra>, AppError> {
    Ok(sqlx::query_as::<_, Muestra>(&format!("SELECT {COLUMNAS} FROM voz_muestras ORDER BY frase_id, id")).fetch_all(&st.db).await?)
}

async fn una(st: &AppState, id: i64) -> Result<Muestra, AppError> {
    sqlx::query_as::<_, Muestra>(&format!("SELECT {COLUMNAS} FROM voz_muestras WHERE id = ?"))
        .bind(id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)
}

fn total_ms(m: &[Muestra]) -> i64 {
    m.iter().map(|x| x.duracion_ms).sum()
}

/// Manifiesto para `tools/voz/`: cada toma con su frase, tipo, archivo y métricas.
pub async fn manifiesto_json(st: &AppState) -> Result<serde_json::Value, AppError> {
    let muestras = listar(st).await?;
    let items: Vec<serde_json::Value> = muestras
        .iter()
        .map(|m| {
            let f = FRASES.iter().find(|f| f.id == m.frase_id);
            serde_json::json!({
                "id": m.id,
                "frase_id": m.frase_id,
                "tipo": f.map_or("otro", |f| f.tipo),
                "texto": f.map_or("", |f| f.texto),
                "indicacion": f.map_or("", |f| f.indicacion),
                "archivo": m.archivo,
                "duracion_s": m.duracion_ms as f64 / 1000.0,
                "pico_dbfs": m.pico_dbfs,
                "rms_dbfs": m.rms_dbfs,
                "recortes": m.recortes,
                "creado": m.creado,
            })
        })
        .collect();
    Ok(serde_json::json!({
        "version": 1,
        "generado": crate::util::ahora_iso(),
        "formato": "WAV PCM 16 bits, 48000 Hz, mono",
        "total_s": total_ms(&muestras) as f64 / 1000.0,
        "objetivo_s": OBJETIVO_SEG,
        "minimo_clon_s": MINIMO_CLON_SEG,
        "muestras": items,
        "frases": FRASES,
    }))
}

/// Copia del manifiesto junto a las grabaciones (lo leen los scripts sin pasar por la web).
async fn escribir_manifiesto(st: &AppState) {
    let r = async {
        let v = manifiesto_json(st).await.map_err(|e| format!("{e:?}"))?;
        let texto = serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?;
        let dir = dir_voz(st);
        tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
        let tmp = dir.join("manifiesto.json.tmp");
        tokio::fs::write(&tmp, texto).await.map_err(|e| e.to_string())?;
        tokio::fs::rename(&tmp, dir.join("manifiesto.json")).await.map_err(|e| e.to_string())
    }
    .await;
    if let Err(e) = r {
        tracing::warn!("voz: no se pudo escribir manifiesto.json: {e}");
    }
}

async fn borrar_archivo(dir: &RutaFs, nombre: &str) {
    let Some(p) = ruta_archivo(dir, nombre) else { return };
    match tokio::fs::remove_file(&p).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => tracing::warn!("voz: no se pudo borrar {}: {e}", p.display()),
        _ => {}
    }
}

fn error_json(code: StatusCode, msg: &str) -> Response {
    (code, axum::Json(serde_json::json!({ "ok": false, "error": msg }))).into_response()
}

fn io(e: std::io::Error) -> AppError {
    AppError::Interno(format!("voz: {e}"))
}

// ---------------------------------------------------------------------------------------------
// Rutas
// ---------------------------------------------------------------------------------------------

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/voz", get(estudio))
        .route("/voz/manifiesto.json", get(manifiesto))
        .route("/voz/muestras", post(subir))
        .route("/voz/muestras/{id}", get(escuchar))
        .route("/voz/muestras/{id}/borrar", post(borrar))
}

async fn estudio(State(st): State<AppState>, Admin(s): Admin) -> Result<Response, AppError> {
    let muestras = listar(&st).await?;
    let total = total_ms(&muestras);
    let datos = serde_json::json!({
        "frases": FRASES,
        "sesiones": SESIONES,
        "muestras": muestras,
        "objetivo_s": OBJETIVO_SEG,
        "minimo_clon_s": MINIMO_CLON_SEG,
        "max_bytes": MAX_BYTES,
    });
    web::render(
        &st,
        &s,
        Pagina::global("voz"),
        "voz.html",
        context! {
            datos => datos,
            total_txt => format!("{}:{:02}", total / 60_000, (total / 1000) % 60),
            grabadas => muestras.len(),
            total_frases => FRASES.len(),
            objetivo_min => OBJETIVO_SEG / 60,
        },
    )
}

async fn manifiesto(State(st): State<AppState>, Admin(_): Admin) -> Result<Response, AppError> {
    let v = manifiesto_json(&st).await?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], axum::Json(v)).into_response())
}

#[derive(Deserialize)]
struct QFrase {
    #[serde(default)]
    frase: String,
}

async fn subir(State(st): State<AppState>, Admin(_): Admin, Query(q): Query<QFrase>, cuerpo: Bytes) -> Result<Response, AppError> {
    let Some(f) = frase(&q.frase) else {
        return Ok(error_json(StatusCode::BAD_REQUEST, "Frase desconocida"));
    };
    if cuerpo.len() > MAX_BYTES {
        return Ok(error_json(StatusCode::PAYLOAD_TOO_LARGE, "La grabación pesa más de 20 MB: grábala más corta"));
    }
    let info = match analizar_wav(&cuerpo) {
        Ok(i) => i,
        Err(e) => return Ok(error_json(StatusCode::BAD_REQUEST, &e)),
    };
    if info.duracion_ms < MIN_DURACION_MS {
        return Ok(error_json(StatusCode::BAD_REQUEST, "La grabación es demasiado corta"));
    }
    let dir = dir_voz(&st);
    tokio::fs::create_dir_all(&dir).await.map_err(io)?;
    let archivo = format!("{}-{}.wav", f.id, chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f"));
    let ruta = ruta_archivo(&dir, &archivo).ok_or_else(|| AppError::Interno("voz: nombre inválido".into()))?;
    tokio::fs::write(&ruta, &cuerpo).await.map_err(io)?;

    // Reemplaza la toma anterior de esta frase (fila y archivo).
    let r: Result<(i64, Vec<String>), sqlx::Error> = async {
        let mut tx = st.db.begin().await?;
        let viejos: Vec<String> =
            sqlx::query_scalar("SELECT archivo FROM voz_muestras WHERE frase_id = ?").bind(f.id).fetch_all(&mut *tx).await?;
        // Inserta antes de borrar para que la toma nueva tenga un id nuevo (SQLite reutiliza el último).
        let id = sqlx::query(
            "INSERT INTO voz_muestras (frase_id, archivo, duracion_ms, pico_dbfs, rms_dbfs, recortes, creado) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(f.id)
        .bind(&archivo)
        .bind(info.duracion_ms)
        .bind(info.pico_dbfs)
        .bind(info.rms_dbfs)
        .bind(info.recortes)
        .bind(crate::util::ahora_iso())
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
        sqlx::query("DELETE FROM voz_muestras WHERE frase_id = ? AND id <> ?").bind(f.id).bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok((id, viejos))
    }
    .await;
    let (id, viejos) = match r {
        Ok(v) => v,
        Err(e) => {
            borrar_archivo(&dir, &archivo).await;
            return Err(e.into());
        }
    };
    for v in viejos.iter().filter(|v| **v != archivo) {
        borrar_archivo(&dir, v).await;
    }
    escribir_manifiesto(&st).await;
    let m = una(&st, id).await?;
    let total = total_ms(&listar(&st).await?);
    let mut avisos = vec![];
    if info.frecuencia != 48_000 || info.canales != 1 || info.bits != 16 {
        avisos.push(format!("Se guardó como {} Hz, {} canal(es), {} bits (lo ideal es 48000 Hz mono 16 bits).", info.frecuencia, info.canales, info.bits));
    }
    Ok(web::json_ok(serde_json::json!({ "ok": true, "muestra": m, "total_ms": total, "avisos": avisos })))
}

/// Rango de bytes simple (`bytes=a-b`, `bytes=a-`, `bytes=-n`) para poder adelantar el audio.
fn rango(h: &HeaderMap, largo: usize) -> Option<(usize, usize)> {
    let v = h.get(header::RANGE)?.to_str().ok()?.strip_prefix("bytes=")?;
    if v.contains(',') || largo == 0 {
        return None;
    }
    let (a, b) = v.split_once('-')?;
    let (ini, fin) = if a.is_empty() {
        let n: usize = b.parse().ok()?;
        (largo.saturating_sub(n), largo - 1)
    } else {
        let ini: usize = a.parse().ok()?;
        let fin = if b.is_empty() { largo - 1 } else { b.parse::<usize>().ok()?.min(largo - 1) };
        (ini, fin)
    };
    (ini <= fin && fin < largo).then_some((ini, fin))
}

async fn escuchar(State(st): State<AppState>, Admin(_): Admin, Path(id): Path<String>, h: HeaderMap) -> Result<Response, AppError> {
    let id: i64 = id.strip_suffix(".wav").and_then(|n| n.parse().ok()).ok_or(AppError::NoEncontrado)?;
    let m = una(&st, id).await?;
    let ruta = ruta_archivo(&dir_voz(&st), &m.archivo).ok_or(AppError::NoEncontrado)?;
    let bytes = tokio::fs::read(&ruta).await.map_err(|_| AppError::NoEncontrado)?;
    let comunes = [
        (header::CONTENT_TYPE, "audio/wav".to_string()),
        (header::CACHE_CONTROL, "private, no-store".to_string()),
        (header::ACCEPT_RANGES, "bytes".to_string()),
        (header::CONTENT_DISPOSITION, format!("inline; filename=\"{}\"", m.archivo)),
    ];
    if let Some((ini, fin)) = rango(&h, bytes.len()) {
        let rango_h = format!("bytes {ini}-{fin}/{}", bytes.len());
        let parte = bytes[ini..=fin].to_vec();
        return Ok((StatusCode::PARTIAL_CONTENT, comunes, [(header::CONTENT_RANGE, rango_h)], parte).into_response());
    }
    Ok((comunes, bytes).into_response())
}

async fn borrar(State(st): State<AppState>, Admin(_): Admin, Path(id): Path<i64>) -> Result<Response, AppError> {
    let m = una(&st, id).await?;
    sqlx::query("DELETE FROM voz_muestras WHERE id = ?").bind(id).execute(&st.db).await?;
    borrar_archivo(&dir_voz(&st), &m.archivo).await;
    escribir_manifiesto(&st).await;
    let total = total_ms(&listar(&st).await?);
    Ok(web::json_ok(serde_json::json!({ "ok": true, "frase_id": m.frase_id, "total_ms": total })))
}

// ---------------------------------------------------------------------------------------------
// Pruebas
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    /// WAV PCM 16 bits con las muestras dadas (intercaladas si hay 2 canales).
    fn wav16(frecuencia: u32, canales: u16, muestras: &[i16]) -> Vec<u8> {
        let datos: Vec<u8> = muestras.iter().flat_map(|m| m.to_le_bytes()).collect();
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + datos.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&canales.to_le_bytes());
        b.extend_from_slice(&frecuencia.to_le_bytes());
        b.extend_from_slice(&(frecuencia * u32::from(canales) * 2).to_le_bytes());
        b.extend_from_slice(&(canales * 2).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(datos.len() as u32).to_le_bytes());
        b.extend_from_slice(&datos);
        b
    }

    fn tono(segundos: f64) -> Vec<i16> {
        let n = (48_000.0 * segundos) as usize;
        (0..n).map(|i| ((i as f64 * 440.0 * std::f64::consts::TAU / 48_000.0).sin() * 16_000.0) as i16).collect()
    }

    #[test]
    fn wav_valido_y_duracion() {
        let w = wav16(48_000, 1, &tono(1.5));
        let i = analizar_wav(&w).expect("válido");
        assert_eq!((i.formato, i.canales, i.frecuencia, i.bits), (1, 1, 48_000, 16));
        assert_eq!(i.cuadros, 72_000);
        assert_eq!(i.duracion_ms, 1500);
        assert_eq!(i.recortes, 0);
        assert!((i.pico_dbfs - -6.2).abs() < 0.3, "pico {}", i.pico_dbfs);
        assert!((i.rms_dbfs - -9.2).abs() < 0.4, "rms {}", i.rms_dbfs);

        // Estéreo: la duración cuenta cuadros, no muestras.
        let w = wav16(44_100, 2, &vec![0; 44_100 * 2]);
        assert_eq!(analizar_wav(&w).unwrap().duracion_ms, 1000);

        // Saturación.
        let mut s = tono(0.5);
        s[10] = i16::MAX;
        s[11] = i16::MIN;
        assert_eq!(analizar_wav(&wav16(48_000, 1, &s)).unwrap().recortes, 2);

        // Bloques extra antes de `data` y tamaño de `data` "infinito" (grabación en vivo).
        let mut w = wav16(48_000, 1, &tono(1.0));
        let lista = [b"LIST".as_slice(), &3u32.to_le_bytes(), b"abc\0"].concat();
        w.splice(36..36, lista);
        let pos = w.windows(4).position(|x| x == b"data").unwrap();
        w[pos + 4..pos + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(analizar_wav(&w).unwrap().duracion_ms, 1000);
    }

    #[test]
    fn wav_invalido() {
        assert!(analizar_wav(b"hola").is_err());
        assert!(analizar_wav(&[0u8; 100]).is_err());
        let mut w = wav16(48_000, 1, &tono(0.1));
        w[0..4].copy_from_slice(b"RIFX");
        assert!(analizar_wav(&w).is_err());
        // 8 bits no se acepta.
        let mut w = wav16(48_000, 1, &tono(0.1));
        w[34..36].copy_from_slice(&8u16.to_le_bytes());
        assert!(analizar_wav(&w).is_err());
        // Formato comprimido (no PCM).
        let mut w = wav16(48_000, 1, &tono(0.1));
        w[20..22].copy_from_slice(&0x55u16.to_le_bytes());
        assert!(analizar_wav(&w).is_err());
        // Sin bloque data.
        let w = wav16(48_000, 1, &tono(0.1));
        assert!(analizar_wav(&w[..36]).is_err());
        // 6 canales.
        let mut w = wav16(48_000, 1, &tono(0.1));
        w[22..24].copy_from_slice(&6u16.to_le_bytes());
        assert!(analizar_wav(&w).is_err());
    }

    #[test]
    fn nombres_seguros() {
        assert_eq!(id_seguro("f01"), Some("f01"));
        assert_eq!(id_seguro("mi_frase-2"), Some("mi_frase-2"));
        for malo in ["", "../etc", "a/b", "a\\b", "F01", "f01.wav", "f 01", "ñ", &"x".repeat(41)] {
            assert_eq!(id_seguro(malo), None, "{malo}");
        }
        assert!(frase("f01").is_some());
        assert!(frase("zz9").is_none());
        assert!(frase("../f01").is_none());
        assert_eq!(archivo_seguro("f01-20261210-101010-123.wav"), Some("f01-20261210-101010-123.wav"));
        for malo in ["../x.wav", "a/b.wav", "a\\b.wav", ".wav", "..wav", "x.mp3", "x.wav.exe", "-x.wav", "x y.wav"] {
            assert_eq!(archivo_seguro(malo), None, "{malo}");
        }
        let dir = std::path::Path::new("/datos/voz");
        assert_eq!(ruta_archivo(dir, "f01-1.wav").unwrap(), dir.join("f01-1.wav"));
        assert!(ruta_archivo(dir, "../../mistique.db").is_none());
    }

    #[test]
    fn frases_completas() {
        let mut ids: Vec<&str> = FRASES.iter().map(|f| f.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), FRASES.len(), "ids repetidos");
        for t in ["fonetica", "guion", "espontanea", "emocion"] {
            assert!(SESIONES.iter().any(|s| s.id == t));
            assert!(FRASES.iter().any(|f| f.tipo == t));
        }
        assert!(FRASES.iter().all(|f| id_seguro(f.id).is_some() && SESIONES.iter().any(|s| s.id == f.tipo)));
        assert!(FRASES.len() >= 40);
    }

    #[test]
    fn rango_bytes() {
        let mut h = HeaderMap::new();
        assert_eq!(rango(&h, 100), None);
        h.insert(header::RANGE, "bytes=0-9".parse().unwrap());
        assert_eq!(rango(&h, 100), Some((0, 9)));
        h.insert(header::RANGE, "bytes=90-".parse().unwrap());
        assert_eq!(rango(&h, 100), Some((90, 99)));
        h.insert(header::RANGE, "bytes=-10".parse().unwrap());
        assert_eq!(rango(&h, 100), Some((90, 99)));
        h.insert(header::RANGE, "bytes=100-".parse().unwrap());
        assert_eq!(rango(&h, 100), None);
    }

    fn peticion(metodo: &str, uri: &str, cookie: &str, csrf: Option<&str>, cuerpo: Vec<u8>) -> Request<Body> {
        let mut r = Request::builder().method(metodo).uri(uri).header("cookie", cookie);
        if let Some(c) = csrf {
            r = r.header("x-csrf", c).header("content-type", "audio/wav");
        }
        r.body(Body::from(cuerpo)).unwrap()
    }

    async fn cuerpo(r: Response) -> Vec<u8> {
        axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()
    }

    #[tokio::test]
    async fn solo_admin() {
        let st = crate::pruebas::estado().await;
        let (cj, csrf_j) = crate::pruebas::cookie(&st, "jurado");
        let w = wav16(48_000, 1, &tono(1.0));
        for (m, uri, body) in [
            ("GET", "/voz", vec![]),
            ("GET", "/voz/manifiesto.json", vec![]),
            ("POST", "/voz/muestras?frase=f01", w.clone()),
            ("GET", "/voz/muestras/1.wav", vec![]),
            ("POST", "/voz/muestras/1/borrar", vec![]),
        ] {
            let r = crate::app(st.clone()).oneshot(peticion(m, uri, &cj, Some(&csrf_j), body)).await.unwrap();
            assert_eq!(r.status(), StatusCode::FORBIDDEN, "{m} {uri}");
        }
        // Sin sesión: a la página de entrada.
        let r = crate::app(st.clone()).oneshot(Request::get("/voz").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::SEE_OTHER);
        // Admin sin token CSRF no puede subir.
        let (ca, _) = crate::pruebas::cookie(&st, "admin");
        let r = crate::app(st.clone()).oneshot(peticion("POST", "/voz/muestras?frase=f01", &ca, None, w)).await.unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn grabar_escuchar_reemplazar_borrar() {
        let st = crate::pruebas::estado().await;
        let (ca, csrf) = crate::pruebas::cookie(&st, "admin");
        let app = || crate::app(st.clone());
        let dir = st.cfg.data_dir.join("voz");

        // La página carga con las frases.
        let r = app().oneshot(peticion("GET", "/voz", &ca, None, vec![])).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let html = String::from_utf8(cuerpo(r).await).unwrap();
        assert!(html.contains("Estudio de voz") && html.contains("e01") && html.contains("/static/voz.js"));

        // Errores claros.
        for (uri, body, code) in [
            ("/voz/muestras?frase=..%2F..%2Fx", wav16(48_000, 1, &tono(1.0)), StatusCode::BAD_REQUEST),
            ("/voz/muestras?frase=f01", b"no soy un wav".to_vec(), StatusCode::BAD_REQUEST),
            ("/voz/muestras?frase=f01", wav16(48_000, 1, &tono(0.2)), StatusCode::BAD_REQUEST),
        ] {
            let r = app().oneshot(peticion("POST", uri, &ca, Some(&csrf), body)).await.unwrap();
            assert_eq!(r.status(), code, "{uri}");
            let v: serde_json::Value = serde_json::from_slice(&cuerpo(r).await).unwrap();
            assert_eq!(v["ok"], false);
        }

        // Primera toma.
        let w1 = wav16(48_000, 1, &tono(1.25));
        let r = app().oneshot(peticion("POST", "/voz/muestras?frase=f01", &ca, Some(&csrf), w1.clone())).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let v: serde_json::Value = serde_json::from_slice(&cuerpo(r).await).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["muestra"]["duracion_ms"], 1250);
        let id1 = v["muestra"]["id"].as_i64().unwrap();
        let archivo1 = v["muestra"]["archivo"].as_str().unwrap().to_string();
        assert!(archivo1.starts_with("f01-") && archivo1.ends_with(".wav"));
        assert!(dir.join(&archivo1).exists());
        assert!(dir.join("manifiesto.json").exists());

        // Escuchar (completo y por rango).
        let r = app().oneshot(peticion("GET", &format!("/voz/muestras/{id1}.wav"), &ca, None, vec![])).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "audio/wav");
        assert_eq!(cuerpo(r).await, w1);
        let mut req = peticion("GET", &format!("/voz/muestras/{id1}.wav"), &ca, None, vec![]);
        req.headers_mut().insert(header::RANGE, "bytes=0-3".parse().unwrap());
        let r = app().oneshot(req).await.unwrap();
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(cuerpo(r).await, b"RIFF");

        // Segunda toma de la misma frase: reemplaza la anterior y borra su archivo.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let r = app().oneshot(peticion("POST", "/voz/muestras?frase=f01", &ca, Some(&csrf), wav16(48_000, 1, &tono(2.0)))).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&cuerpo(r).await).unwrap();
        assert_eq!(v["total_ms"], 2000);
        let id2 = v["muestra"]["id"].as_i64().unwrap();
        assert_ne!(id1, id2);
        assert!(!dir.join(&archivo1).exists(), "la toma vieja se borra");
        let r = app().oneshot(peticion("GET", &format!("/voz/muestras/{id1}.wav"), &ca, None, vec![])).await.unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);

        // Otra frase y manifiesto.
        let r = app().oneshot(peticion("POST", "/voz/muestras?frase=e01", &ca, Some(&csrf), wav16(48_000, 1, &tono(3.0)))).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let r = app().oneshot(peticion("GET", "/voz/manifiesto.json", &ca, None, vec![])).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&cuerpo(r).await).unwrap();
        assert_eq!(v["muestras"].as_array().unwrap().len(), 2);
        assert_eq!(v["total_s"], 5.0);
        let e01 = v["muestras"].as_array().unwrap().iter().find(|m| m["frase_id"] == "e01").unwrap();
        assert_eq!(e01["tipo"], "espontanea");
        assert!(e01["texto"].as_str().unwrap().contains("CoDi"));
        let en_disco: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("manifiesto.json")).unwrap()).unwrap();
        assert_eq!(en_disco["muestras"].as_array().unwrap().len(), 2);

        // Borrar.
        let r = app().oneshot(peticion("POST", &format!("/voz/muestras/{id2}/borrar"), &ca, Some(&csrf), vec![])).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let v: serde_json::Value = serde_json::from_slice(&cuerpo(r).await).unwrap();
        assert_eq!(v["total_ms"], 3000);
        assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "wav")).count(), 1);
        let r = app().oneshot(peticion("POST", &format!("/voz/muestras/{id2}/borrar"), &ca, Some(&csrf), vec![])).await.unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(&st.cfg.data_dir);
    }
}
