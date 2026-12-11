//! Plugin `conectores` (siempre encendido): catálogo honesto de rieles y herramientas de pago en
//! México, con su fuente oficial, y herramientas que funcionan dentro de Mistique:
//!
//! - Generador/validador de referencias con dígito verificador (Luhn / ISO 7064 MOD 97-10, ISO 11649).
//! - Validador de CLABE (reusa `egresos::clabe_valida`) con banco según el catálogo de Banxico.
//! - Borrador XML del Complemento para recepción de pagos (CFDI 4.0 + Pagos 2.0) de un cobro CoDi pagado.
//! - Guía para verificar una transferencia en el CEP de Banxico (sin raspar el sitio de Banxico).
//! - Comparador de costos por riel con tarifas publicadas y citadas.
//!
//! Lo único que cobra dinero en Mistique es CoDi vía pey. Todo lo demás se rotula como
//! "Requiere cuenta del negocio" o "Informativo": nunca se finge una integración.

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use minijinja::context;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use super::egresos::clabe_valida;
use crate::auth::Sesion;
use crate::config::parse_centavos;
use crate::state::AppState;
use crate::util;
use crate::web::{self, AppError, Org, Pagina};

pub fn rutas() -> Router<AppState> {
    Router::new()
        .route("/o/{org}/conectores", get(catalogo))
        .route("/o/{org}/conectores/h/{herramienta}", get(herramienta))
        .route("/o/{org}/conectores/rep/{archivo}", get(rep_descarga))
        .route("/o/{org}/conectores/api/referencia", post(api_referencia))
        .route("/o/{org}/conectores/api/clabe", post(api_clabe))
        .route("/o/{org}/conectores/api/cep", post(api_cep))
        .route("/o/{org}/conectores/api/costos", post(api_costos))
        .route("/o/{org}/conectores/interes/{id}", post(interes))
}

// =============================================================================================
// Catálogo
// =============================================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// Funciona hoy en Mistique (sólo CoDi vía pey).
    Activo,
    /// Herramienta que corre dentro de Mistique (no mueve dinero).
    Incluida,
    /// Necesita contrato o llave propia del negocio con ese proveedor.
    Cuenta,
    /// Contexto útil; Mistique no se conecta.
    Info,
}

impl Estado {
    pub fn clave(self) -> &'static str {
        match self {
            Estado::Activo => "activo",
            Estado::Incluida => "incluida",
            Estado::Cuenta => "cuenta",
            Estado::Info => "info",
        }
    }
    pub fn texto(self) -> &'static str {
        match self {
            Estado::Activo => "Activo",
            Estado::Incluida => "Herramienta incluida",
            Estado::Cuenta => "Requiere cuenta del negocio",
            Estado::Info => "Informativo",
        }
    }
    fn chip(self) -> &'static str {
        match self {
            Estado::Activo => "chip-pagado",
            Estado::Incluida => "chip-acento",
            Estado::Cuenta => "chip-pendiente",
            Estado::Info => "",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Conector {
    pub id: &'static str,
    pub nombre: &'static str,
    pub categoria: &'static str,
    pub estado: Estado,
    pub que_es: &'static str,
    pub para_que: &'static str,
    /// Variante de "para qué le sirve" por giro (`hospital`, `escuela`, ...).
    pub por_giro: &'static [(&'static str, &'static str)],
    /// Qué necesita el negocio (para "Requiere cuenta") o la advertencia honesta.
    pub requiere: &'static str,
    /// (texto, URL oficial).
    pub fuentes: &'static [(&'static str, &'static str)],
    /// Ruta relativa a `/o/{org}/` de la herramienta o módulo que lo usa.
    pub enlace: &'static str,
}

const CAT_CODI: &str = "CoDi en Mistique";
const CAT_BANXICO: &str = "Transferencias Banxico";
const CAT_REF: &str = "Referencias y conciliación";
const CAT_SAT: &str = "Facturación SAT";
const CAT_EFECTIVO: &str = "Efectivo, QR y terminales";
const CAT_RECURRENTE: &str = "Cobro recurrente y datos";
const CAT_PLAZOS: &str = "Pago a plazos (informativo)";

const F_BANXICO_CODI: (&str, &str) = ("Banxico · CoDi®", "https://www.banxico.org.mx/sistemas-de-pago/codi-cobro-digital-banco-me.html");
const F_PEY: (&str, &str) = ("Documentación de pey", "https://docs.pey.mx");
const F_CEP: (&str, &str) = ("Banxico · CEP", "https://www.banxico.org.mx/cep/");
const F_INSTITUCIONES: (&str, &str) = ("Banxico · claves de instituciones (CEP)", "https://www.banxico.org.mx/cep-scl/listaInstituciones.do");
const F_SAT_REP: (&str, &str) = ("SAT · Complemento Recepción de pagos", "https://www.sat.gob.mx/portal/public/tramites/complemento-recepcion-de-pagos");
const F_STRIPE: (&str, &str) = ("Stripe México · precios", "https://stripe.com/es-mx/pricing");

pub const CATALOGO: &[Conector] = &[
    // ---- CoDi (lo único que cobra dinero en Mistique) ----
    Conector {
        id: "codi-qr",
        nombre: "CoDi® con código QR",
        categoria: CAT_CODI,
        estado: Estado::Activo,
        que_es: "Plataforma de Banco de México para cobrar con transferencias desde el celular: el cliente escanea el QR con la app de su banco y autoriza; el dinero llega a la cuenta del negocio en segundos, 24/7.",
        para_que: "Cobra en mostrador sin terminal: Mistique genera el QR con la API de pey y el cobro se marca pagado solo cuando llega la confirmación.",
        por_giro: &[
            ("hospital", "QR en recepción para consultas, estudios y abonos a cuentas de hospitalización."),
            ("escuela", "QR en caja para inscripciones, uniformes y colegiaturas atrasadas."),
            ("restaurante", "Cada mesa cobra con su propio QR; la mesa se libera al confirmarse el pago."),
            ("gimnasio", "QR en recepción para visitas de un día y productos."),
        ],
        requiere: "",
        fuentes: &[F_BANXICO_CODI, ("pey · crear QR", "https://docs.pey.mx/docs/api/create-qr/")],
        enlace: "caja",
    },
    Conector {
        id: "codi-notificacion",
        nombre: "CoDi® por notificación al celular",
        categoria: CAT_CODI,
        estado: Estado::Activo,
        que_es: "Mensaje de cobro que llega a la app bancaria del cliente usando su número celular; el cliente sólo revisa y autoriza. Es el cobro CoDi a distancia (el QR es el presencial).",
        para_que: "Cobra anticipos y mensualidades sin que el cliente esté frente a ti.",
        por_giro: &[
            ("hospital", "Anticipo de cita al celular del paciente: la cita se confirma sola al pagar."),
            ("escuela", "Colegiatura al celular del tutor, una solicitud por alumno."),
            ("gimnasio", "Membresía mensual al celular del socio el día de corte."),
        ],
        requiere: "",
        fuentes: &[F_BANXICO_CODI, ("pey · notificación de cobro", "https://docs.pey.mx/docs/api/create-push-notification/")],
        enlace: "caja",
    },
    Conector {
        id: "codi-enlace",
        nombre: "Enlace de pago (pey)",
        categoria: CAT_CODI,
        estado: Estado::Activo,
        que_es: "Página de pago hospedada por pey que se comparte por WhatsApp, correo o redes; al pagarse, pey avisa a Mistique.",
        para_que: "Cobra a distancia cuando no tienes el celular del cliente a la mano.",
        por_giro: &[],
        requiere: "",
        fuentes: &[("pey · enlace de pago", "https://docs.pey.mx/docs/api/create-payment-link/")],
        enlace: "caja",
    },
    Conector {
        id: "webhooks",
        nombre: "Webhooks firmados (Standard Webhooks)",
        categoria: CAT_CODI,
        estado: Estado::Activo,
        que_es: "pey notifica cada pago recibido con un mensaje firmado; Mistique verifica la firma antes de marcar el cobro como pagado y, si un aviso tarda, consulta a pey.",
        para_que: "Conciliación automática: la cita, la colegiatura o la mesa cambian de estado sin que nadie revise el estado de cuenta.",
        por_giro: &[],
        requiere: "",
        fuentes: &[("pey · webhooks", "https://docs.pey.mx/docs/category/webhooks/"), ("Standard Webhooks", "https://www.standardwebhooks.com/")],
        enlace: "caja",
    },
    // ---- Transferencias Banxico ----
    Conector {
        id: "spei",
        nombre: "SPEI",
        categoria: CAT_BANXICO,
        estado: Estado::Info,
        que_es: "Sistema de Pagos Electrónicos Interbancarios operado por Banco de México: el riel de las transferencias entre bancos en el país. CoDi y Dimo usan esta infraestructura.",
        para_que: "Es el riel por el que llegan tus cobros CoDi; cada transferencia tiene clave de rastreo y puede consultarse en el CEP.",
        por_giro: &[],
        requiere: "",
        fuentes: &[("Banxico · SPEI", "https://www.banxico.org.mx/servicios/spei_-informacion-banco-mex.html")],
        enlace: "",
    },
    Conector {
        id: "dimo",
        nombre: "Dimo® (Dinero Móvil)",
        categoria: CAT_BANXICO,
        estado: Estado::Info,
        que_es: "Esquema de Banco de México para transferir usando el número celular de 10 dígitos vinculado a una cuenta, en lugar de la CLABE. La app muestra el nombre del destinatario antes de autorizar.",
        para_que: "Tus clientes pueden transferirte a tu número celular si tu banco participa; el pago llega como SPEI y se verifica igual en el CEP.",
        por_giro: &[],
        requiere: "Vincular el celular del negocio a su cuenta desde la app de un banco participante (lista en dimo.org.mx). Mistique no envía ni recibe transferencias Dimo.",
        fuentes: &[("Dimo® · Banco de México", "https://www.dimo.org.mx/"), ("Banxico · comunicado Dimo (2024)", "https://www.banxico.org.mx/publicaciones-y-prensa/miscelaneos/%7B92D9A86E-CC23-D5E1-5405-F7190EDFD145%7D.pdf")],
        enlace: "",
    },
    Conector {
        id: "cep",
        nombre: "CEP · Comprobante Electrónico de Pago",
        categoria: CAT_BANXICO,
        estado: Estado::Incluida,
        que_es: "Constancia que Banxico emite de una transferencia SPEI. Se consulta en banxico.org.mx/cep con la fecha, la clave de rastreo (o la referencia numérica), los bancos emisor y receptor, la cuenta beneficiaria y el monto.",
        para_que: "Comprueba que una transferencia realmente llegó antes de entregar: nada de capturas de pantalla falsas. Mistique te arma los datos exactos para la consulta.",
        por_giro: &[],
        requiere: "",
        fuentes: &[F_CEP],
        enlace: "conectores/h/cep",
    },
    Conector {
        id: "clave-rastreo",
        nombre: "Clave de rastreo y referencia numérica",
        categoria: CAT_BANXICO,
        estado: Estado::Info,
        que_es: "Toda transferencia SPEI lleva una clave de rastreo de hasta 30 caracteres alfanuméricos y puede llevar una referencia numérica de hasta 7 dígitos.",
        para_que: "Con la clave de rastreo concilias y consultas el CEP; pey la entrega en el aviso de pago y Mistique la usa como número de operación del complemento de pago.",
        por_giro: &[],
        requiere: "",
        fuentes: &[F_CEP, ("pey · aviso de pago QR", "https://docs.pey.mx/docs/webhooks/codi/qr/")],
        enlace: "conectores/h/cep",
    },
    Conector {
        id: "clabe",
        nombre: "Validador de CLABE",
        categoria: CAT_BANXICO,
        estado: Estado::Incluida,
        que_es: "La CLABE tiene 18 dígitos: banco (3), plaza (3), cuenta (11) y dígito de control (1), que se calcula con pesos 3-7-1 módulo 10.",
        para_que: "Evita transferencias rechazadas: valida la CLABE de proveedores y personal y ve a qué institución pertenece antes de mandarla al banco.",
        por_giro: &[
            ("hospital", "Valida las CLABE de médicos, laboratorios e imagenología subrogada antes de la dispersión."),
            ("escuela", "Valida las CLABE de docentes antes de dispersar la nómina."),
            ("restaurante", "Valida la CLABE de tus proveedores de insumos antes de pagarles."),
        ],
        requiere: "",
        fuentes: &[("Banxico · preguntas frecuentes (CLABE)", "https://www.banxico.org.mx/footer-es/preguntas-frecuentes-dudas-ba.html"), F_INSTITUCIONES, ("Wikipedia · CLABE (dígito de control)", "https://en.wikipedia.org/wiki/CLABE")],
        enlace: "conectores/h/clabe",
    },
    // ---- Referencias y conciliación ----
    Conector {
        id: "referencias",
        nombre: "Referencias de pago con dígito verificador",
        categoria: CAT_REF,
        estado: Estado::Incluida,
        que_es: "Una referencia con dígito verificador detecta errores de captura. Mistique implementa dos estándares públicos: Luhn (módulo 10, ISO/IEC 7812-1) y la referencia «RF» de ISO 11649 (MOD 97-10 de ISO/IEC 7064).",
        para_que: "Da a cada cuenta por cobrar una referencia que el cliente captura al transferir y que puedes validar al conciliar.",
        por_giro: &[
            ("escuela", "Una referencia por alumno: cada colegiatura transferida se identifica sola."),
            ("hospital", "Una referencia por cuenta de paciente para abonos por transferencia."),
            ("gimnasio", "Una referencia por socio para membresías pagadas por transferencia."),
        ],
        requiere: "",
        fuentes: &[("Wikipedia · algoritmo de Luhn (ISO/IEC 7812-1)", "https://en.wikipedia.org/wiki/Luhn_algorithm"), ("Wikipedia · Creditor Reference (ISO 11649)", "https://en.wikipedia.org/wiki/Creditor_Reference")],
        enlace: "conectores/h/referencias",
    },
    Conector {
        id: "convenio-cie",
        nombre: "Depósitos referenciados del banco (p. ej. CIE de BBVA)",
        categoria: CAT_REF,
        estado: Estado::Cuenta,
        que_es: "Convenio de cobranza del banco: el cliente paga a tu número de convenio con una referencia y el banco la valida y te reporta cada pago. CIE significa «Concentración Inmediata Empresarial».",
        para_que: "Cobranza masiva identificada por referencia y conciliada por el banco.",
        por_giro: &[("escuela", "Muy usado para colegiaturas: cada familia paga con la referencia de su alumno.")],
        requiere: "Contratar el convenio con tu banco y pedir su anexo técnico: cada banco define su propio algoritmo de referencia y Mistique no lo adivina.",
        fuentes: &[("BBVA · Depósitos con referencia (CIE)", "https://www.bbva.mx/empresas/productos/cobros-y-pagos/depositos-con-referencia-cie.html")],
        enlace: "",
    },
    Conector {
        id: "layout-spei",
        nombre: "Layout de dispersión SPEI",
        categoria: CAT_REF,
        estado: Estado::Incluida,
        que_es: "CSV con beneficiario, CLABE, monto, concepto y referencia numérica de los egresos programados del mes, para cargarlo en la banca empresarial.",
        para_que: "Paga nómina y proveedores en un solo lote desde tu banco y luego registra la clave de rastreo de cada pago.",
        por_giro: &[],
        requiere: "",
        fuentes: &[("Banxico · SPEI", "https://www.banxico.org.mx/servicios/spei_-informacion-banco-mex.html")],
        enlace: "egresos",
    },
    // ---- Facturación SAT ----
    Conector {
        id: "rep",
        nombre: "Complemento para recepción de pagos (REP 2.0)",
        categoria: CAT_SAT,
        estado: Estado::Incluida,
        que_es: "CFDI tipo «P» que se emite cuando una factura se expidió como pago en parcialidades o diferido (PPD) y después se recibe el pago; debe emitirse a más tardar el quinto día natural del mes siguiente al pago.",
        para_que: "Mistique arma un borrador XML (CFDI 4.0 + Pagos 2.0) de cada pago CoDi recibido, con la clave de rastreo como número de operación; tu PAC lo sella y timbra.",
        por_giro: &[
            ("hospital", "Cuentas de hospitalización facturadas antes de pagarse: cada abono CoDi tiene su borrador de REP."),
            ("escuela", "Colegiaturas facturadas antes del pago: cada pago CoDi tiene su borrador de REP."),
        ],
        requiere: "",
        fuentes: &[F_SAT_REP, ("SAT · esquema Pagos20.xsd", "http://www.sat.gob.mx/sitio_internet/cfd/Pagos/Pagos20.xsd")],
        enlace: "conectores/h/rep",
    },
    Conector {
        id: "pue-ppd",
        nombre: "Método de pago PUE vs. PPD",
        categoria: CAT_SAT,
        estado: Estado::Info,
        que_es: "En el CFDI, PUE es «pago en una sola exhibición» y PPD es «pago en parcialidades o diferido». Sólo las facturas PPD llevan complemento de pago por cada pago recibido.",
        para_que: "Si facturas cuando el cobro CoDi ya se pagó completo, el método es PUE y no necesitas REP; si facturas antes de cobrar, es PPD y cada pago lleva su REP.",
        por_giro: &[],
        requiere: "",
        fuentes: &[F_SAT_REP],
        enlace: "facturas",
    },
    Conector {
        id: "pac",
        nombre: "Timbrado con un PAC",
        categoria: CAT_SAT,
        estado: Estado::Cuenta,
        que_es: "Un CFDI es válido cuando un Proveedor Autorizado de Certificación (PAC) lo valida y lo devuelve con folio fiscal y el sello digital del SAT.",
        para_que: "Convierte los comprobantes CFDI-ready y los borradores de REP de Mistique en CFDI timbrados.",
        por_giro: &[],
        requiere: "Contrato con un PAC de la lista del SAT, tu certificado de sello digital (CSD), régimen fiscal y código postal. Mistique no timbra.",
        fuentes: &[("SAT · lista de PAC autorizados", "https://www.sat.gob.mx/portal/public/tramites/lista-de-proveedores-autorizados-de-certificacion-de-cfdi"), ("SAT · obligaciones de los PAC", "https://www.sat.gob.mx/minisitio/Factura/proveedores_obligaciones.htm")],
        enlace: "",
    },
    // ---- Efectivo, QR y terminales ----
    Conector {
        id: "paynet",
        nombre: "Paynet (Openpay)",
        categoria: CAT_EFECTIVO,
        estado: Estado::Cuenta,
        que_es: "Red de pago en efectivo: el cliente recibe una referencia y paga en una tienda afiliada; Openpay reporta más de 32,000 puntos de pago en México.",
        para_que: "Cobra a clientes que no tienen cuenta bancaria ni tarjeta.",
        por_giro: &[],
        requiere: "Cuenta de comercio en Openpay y sus llaves de API; la comisión depende de tu contrato.",
        fuentes: &[("Openpay · Paynet", "https://www.openpay.mx/paynet"), ("Openpay · pagos en tiendas (API)", "https://documents.openpay.mx/docs/charge-store.html")],
        enlace: "",
    },
    Conector {
        id: "paycash",
        nombre: "PayCash",
        categoria: CAT_EFECTIVO,
        estado: Estado::Cuenta,
        que_es: "Plataforma de pagos con referencia que se paga en efectivo en puntos físicos o por banca digital; reporta más de 31 mil puntos de pago en México.",
        para_que: "Una referencia que tu cliente paga en la tienda de la esquina o desde su banco.",
        por_giro: &[],
        requiere: "Contrato y API de PayCash; la comisión depende de tu contrato.",
        fuentes: &[("PayCash", "https://www.paycashglobal.com/")],
        enlace: "",
    },
    Conector {
        id: "oxxo-stripe",
        nombre: "Pago en OXXO (vía Stripe)",
        categoria: CAT_EFECTIVO,
        estado: Estado::Cuenta,
        que_es: "El cliente recibe un voucher con referencia y paga en efectivo en OXXO; Stripe México publica una tarifa de 4 % + MXN 3.00 por pago (sin IVA).",
        para_que: "Ventas en línea a clientes que prefieren pagar en efectivo.",
        por_giro: &[],
        requiere: "Cuenta de Stripe México con OXXO habilitado.",
        fuentes: &[F_STRIPE],
        enlace: "",
    },
    Conector {
        id: "mercado-pago-qr",
        nombre: "QR de Mercado Pago",
        categoria: CAT_EFECTIVO,
        estado: Estado::Cuenta,
        que_es: "QR del agregador Mercado Pago: el cliente paga desde esa app con saldo, débito o crédito. Comisión publicada: 0.99 % (saldo), 1.69 % (débito) y 2.99 % (crédito).",
        para_que: "Alternativa para clientes que quieren pagar con tarjeta de crédito o saldo de Mercado Pago.",
        por_giro: &[],
        requiere: "Cuenta de Mercado Pago del negocio.",
        fuentes: &[("Mercado Pago · costo de cobrar con QR", "https://www.mercadopago.com.mx/ayuda/cuanto-cuesta-recibir-pagos-con-codigo-QR_3605")],
        enlace: "",
    },
    Conector {
        id: "clip",
        nombre: "Terminal Clip",
        categoria: CAT_EFECTIVO,
        estado: Estado::Cuenta,
        que_es: "Terminal y agregador para cobrar con tarjeta; Clip publica 3.6 % + IVA por pago en una sola exhibición.",
        para_que: "Aceptar tarjetas presenciales cuando el cliente no puede pagar con CoDi.",
        por_giro: &[],
        requiere: "Cuenta Clip y lector.",
        fuentes: &[("Clip · ficha oficial en App Store", "https://apps.apple.com/mx/app/clip/id771245360")],
        enlace: "",
    },
    // ---- Cobro recurrente y datos ----
    Conector {
        id: "domiciliacion",
        nombre: "Domiciliación",
        categoria: CAT_RECURRENTE,
        estado: Estado::Cuenta,
        que_es: "Cargos recurrentes que el banco del cliente aplica a su cuenta con su autorización previa por escrito; las reglas (formatos de alta, cancelación y objeción) las fija Banxico.",
        para_que: "Mensualidades que se cobran solas, sin que el cliente autorice cada mes.",
        por_giro: &[
            ("gimnasio", "Membresías que se cobran solas cada mes."),
            ("escuela", "Colegiaturas mensuales sin recordatorios."),
        ],
        requiere: "Contrato de cobranza domiciliada con tu banco o un proveedor autorizado y la autorización de cada cliente. Mistique no hace cargos automáticos: con CoDi el cliente autoriza cada pago.",
        fuentes: &[("Banxico · domiciliación", "https://www.banxico.org.mx/sistemas-de-pago/domiciliacion-recibos-pagos-b.html"), ("Banxico · Circular 23/2009", "https://www.banxico.org.mx/marco-normativo/normativa-emitida-por-el-banco-de-mexico/circular-23-2009/reglas-domiciliacion-disposic.html")],
        enlace: "",
    },
    Conector {
        id: "belvo",
        nombre: "Open Finance con Belvo",
        categoria: CAT_RECURRENTE,
        estado: Estado::Cuenta,
        que_es: "API de open finance: con permiso del usuario conecta sus cuentas bancarias para leer movimientos y saldos, y ofrece domiciliación en México.",
        para_que: "Verificar ingresos de un cliente o automatizar cobros recurrentes con su consentimiento.",
        por_giro: &[],
        requiere: "Cuenta y llaves de API de Belvo.",
        fuentes: &[("Belvo · documentación de la API", "https://developers.belvo.com/apis/belvoopenapispec"), ("Belvo · domiciliación con Banco Plata", "https://belvo.com/blog/belvo-plata-bank-employment-data-bank-direct-debit-mexico/")],
        enlace: "",
    },
    Conector {
        id: "banxico-sie",
        nombre: "API SIE de Banxico (tipo de cambio FIX)",
        categoria: CAT_RECURRENTE,
        estado: Estado::Cuenta,
        que_es: "API pública de series económicas de Banco de México; la serie SF43718 es el tipo de cambio FIX pesos por dólar.",
        para_que: "Tomar el tipo de cambio oficial cuando cotizas o facturas algo en dólares.",
        por_giro: &[],
        requiere: "Token gratuito de Banxico (cabecera Bmx-Token). Mistique todavía no lo consulta.",
        fuentes: &[("Banxico · SIE API", "https://www.banxico.org.mx/SieAPIRest/service/v1/")],
        enlace: "",
    },
    // ---- Pago a plazos ----
    Conector {
        id: "aplazo",
        nombre: "Aplazo",
        categoria: CAT_PLAZOS,
        estado: Estado::Info,
        que_es: "«Compra ahora, paga después» mexicano: el comprador paga en quincenas sin tarjeta de crédito, en línea o en tienda. El crédito lo otorga Aplazo.",
        para_que: "Tickets altos que el cliente quiere diferir; el comercio recibe el pago según su contrato con Aplazo.",
        por_giro: &[],
        requiere: "Contrato de comercio con Aplazo. Mistique no otorga ni intermedia crédito.",
        fuentes: &[("Aplazo · comercios", "https://aplazo.mx/comercios")],
        enlace: "",
    },
    Conector {
        id: "kueski-pay",
        nombre: "Kueski Pay",
        categoria: CAT_PLAZOS,
        estado: Estado::Info,
        que_es: "«Compra ahora, paga después» en quincenas sin tarjeta, en comercios físicos o en línea. El crédito lo otorga Kueski.",
        para_que: "Igual que Aplazo: diferir compras grandes sin que el negocio dé crédito.",
        por_giro: &[],
        requiere: "Contrato de comercio con Kueski Pay. Mistique no otorga ni intermedia crédito.",
        fuentes: &[("Kueski Pay", "https://kueskipay.com/")],
        enlace: "",
    },
    Conector {
        id: "comparador",
        nombre: "Comparador de costos por riel",
        categoria: CAT_CODI,
        estado: Estado::Incluida,
        que_es: "Calcula cuánto te queda de un cobro según el riel, sólo con tarifas publicadas y citadas; donde no hay tarifa pública dice «varía según contrato».",
        para_que: "Ver en pesos lo que ahorras cobrando con CoDi frente a tarjeta, efectivo en tienda o pago a plazos.",
        por_giro: &[],
        requiere: "",
        fuentes: &[F_PEY, F_STRIPE],
        enlace: "conectores/h/costos",
    },
];

pub fn conector(id: &str) -> Option<&'static Conector> {
    CATALOGO.iter().find(|c| c.id == id)
}

#[derive(Debug, Serialize)]
struct Fuente {
    texto: &'static str,
    url: &'static str,
}

#[derive(Debug, Serialize)]
struct Tarjeta {
    id: &'static str,
    nombre: &'static str,
    categoria: &'static str,
    estado: &'static str,
    estado_txt: &'static str,
    chip: &'static str,
    que_es: &'static str,
    para_que: &'static str,
    requiere: &'static str,
    fuentes: Vec<Fuente>,
    enlace: String,
    enlace_txt: &'static str,
    interes: bool,
}

fn tarjeta(o: &Org, c: &'static Conector, interes: bool) -> Tarjeta {
    let mut estado = c.estado;
    let mut requiere = c.requiere;
    let mut enlace = c.enlace;
    // El layout SPEI vive en el módulo de egresos: si el negocio no lo tiene, es sólo informativo.
    if c.id == "layout-spei" && !o.tiene("egresos") {
        estado = Estado::Info;
        requiere = "Disponible cuando el negocio tiene encendido el módulo de egresos (nómina y pagos).";
        enlace = "";
    }
    let para_que = c.por_giro.iter().find(|(g, _)| *g == o.giro).map(|(_, t)| *t).unwrap_or(c.para_que);
    let enlace_txt = match enlace {
        "" => "",
        "caja" => "Abrir caja CoDi",
        "egresos" => "Ir a egresos y descargar el layout",
        "facturas" => "Ver comprobantes",
        _ => "Abrir herramienta",
    };
    Tarjeta {
        id: c.id,
        nombre: c.nombre,
        categoria: c.categoria,
        estado: estado.clave(),
        estado_txt: estado.texto(),
        chip: estado.chip(),
        que_es: c.que_es,
        para_que,
        requiere,
        fuentes: c.fuentes.iter().map(|(t, u)| Fuente { texto: t, url: u }).collect(),
        enlace: if enlace.is_empty() { String::new() } else { format!("/o/{}/{}", o.id, enlace) },
        enlace_txt,
        interes,
    }
}

/// `GET /o/{org}/conectores`
async fn catalogo(State(st): State<AppState>, s: Sesion, Path(org): Path<String>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "conectores").await?;
    let marcados: Vec<String> = sqlx::query_scalar("SELECT conector FROM conectores_interes WHERE org_id = ?").bind(&o.id).fetch_all(&st.db).await?;
    let mut tarjetas: Vec<Tarjeta> = CATALOGO.iter().map(|c| tarjeta(&o, c, marcados.iter().any(|m| m == c.id))).collect();
    // Los marcados con "me interesa" van primero (orden estable dentro de cada grupo).
    tarjetas.sort_by_key(|t| !t.interes);
    let mut categorias: Vec<&str> = vec![];
    for c in CATALOGO {
        if !categorias.contains(&c.categoria) {
            categorias.push(c.categoria);
        }
    }
    let cuenta = |e: &str| tarjetas.iter().filter(|t| t.estado == e).count();
    let conteo = context! { activo => cuenta("activo"), incluida => cuenta("incluida"), cuenta => cuenta("cuenta"), info => cuenta("info") };
    let estados = [Estado::Activo, Estado::Incluida, Estado::Cuenta, Estado::Info].map(|e| context! { clave => e.clave(), texto => e.texto() });
    web::render(&st, &s, Pagina::org(&o, "conectores"), "conectores.html", context! { tarjetas, categorias, conteo, estados, total => CATALOGO.len(), tiene_egresos => o.tiene("egresos") })
}

/// `POST /o/{org}/conectores/interes/{id}` — alterna "me interesa" (fija el conector arriba).
async fn interes(State(st): State<AppState>, _s: Sesion, Path((org, id)): Path<(String, String)>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "conectores").await?;
    let c = conector(&id).ok_or(AppError::NoEncontrado)?;
    let quitado = sqlx::query("DELETE FROM conectores_interes WHERE org_id = ? AND conector = ?").bind(&o.id).bind(c.id).execute(&st.db).await?.rows_affected();
    if quitado == 0 {
        sqlx::query("INSERT INTO conectores_interes (org_id, conector, creado) VALUES (?, ?, ?)")
            .bind(&o.id)
            .bind(c.id)
            .bind(util::ahora_iso())
            .execute(&st.db)
            .await?;
    }
    Ok(web::json_ok(json!({ "ok": true, "interes": quitado == 0 })))
}

// =============================================================================================
// Algoritmos de dígito verificador
// =============================================================================================

/// Dígito Luhn ("módulo 10", ISO/IEC 7812-1 anexo B) para una base numérica: desde la derecha se
/// duplica uno sí y uno no (empezando por el dígito junto al verificador), se suman las cifras y el
/// dígito es `(10 − suma mod 10) mod 10`.
pub fn luhn_digito(base: &str) -> Option<u8> {
    if base.is_empty() || !base.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let suma: u32 = base
        .bytes()
        .rev()
        .enumerate()
        .map(|(i, b)| {
            let d = u32::from(b - b'0');
            if i % 2 == 0 {
                let x = d * 2;
                if x > 9 { x - 9 } else { x }
            } else {
                d
            }
        })
        .sum();
    Some(((10 - suma % 10) % 10) as u8)
}

/// Número completo (base + verificador) válido según Luhn.
pub fn luhn_valida(n: &str) -> bool {
    n.len() >= 2 && n.is_char_boundary(n.len() - 1) && luhn_digito(&n[..n.len() - 1]).is_some_and(|d| n.ends_with(char::from(b'0' + d)))
}

/// Resto módulo 97 de una cadena alfanumérica con letras convertidas A=10 … Z=35 (ISO/IEC 7064).
fn mod97(s: &str) -> Option<u32> {
    let mut r: u32 = 0;
    for ch in s.chars() {
        let v = ch.to_digit(36)?;
        r = if v < 10 { (r * 10 + v) % 97 } else { (r * 100 + v) % 97 };
    }
    Some(r)
}

/// Base válida para ISO 11649: 1 a 21 caracteres alfanuméricos (sólo A-Z y 0-9).
fn rf_base_valida(base: &str) -> bool {
    (1..=21).contains(&base.len()) && base.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
}

/// Referencia ISO 11649 ("RF" + 2 dígitos + base): los dígitos son `98 − (base‖"RF00" mod 97)`.
pub fn rf_generar(base: &str) -> Option<String> {
    let base = base.to_ascii_uppercase();
    if !rf_base_valida(&base) {
        return None;
    }
    let r = mod97(&format!("{base}RF00"))?;
    Some(format!("RF{:02}{base}", 98 - r))
}

/// Valida una referencia RF (se ignoran espacios): mover "RFdd" al final debe dar resto 1.
pub fn rf_valida(r: &str) -> bool {
    let r: String = r.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
    if !r.is_ascii() || r.len() < 5 || r.len() > 25 || !r.starts_with("RF") || !r[2..4].bytes().all(|b| b.is_ascii_digit()) || !rf_base_valida(&r[4..]) {
        return false;
    }
    mod97(&format!("{}{}", &r[4..], &r[..4])) == Some(1)
}

// =============================================================================================
// CLABE e instituciones (catálogo de claves del CEP de Banxico)
// =============================================================================================

/// Claves de institución publicadas por Banxico en el CEP. Los 3 primeros dígitos de una CLABE
/// son los 3 últimos de esta clave (p. ej. 40012 BBVA → CLABE 012…).
pub const INSTITUCIONES: &[(u32, &str)] = &[
    (40133, "ACTINVER"), (40062, "AFIRME"), (90721, "albo"), (90660, "Altor"), (90706, "ARCUS FI"),
    (90659, "ASP INTEGRA OPC"), (40127, "AZTECA"), (37166, "BaBien"), (40030, "BAJIO"), (40002, "BANAMEX"),
    (40154, "BANCO COVALTO"), (37006, "BANCOMEXT"), (40137, "BANCOPPEL"), (40160, "BANCO S3"), (40152, "BANCREA"),
    (37019, "BANJERCITO"), (40147, "BANKAOOL"), (40106, "BANK OF AMERICA"), (40159, "BANK OF CHINA"), (37009, "BANOBRAS"),
    (40072, "BANORTE"), (40058, "BANREGIO"), (40060, "BANSI"), (2001, "BANXICO"), (40129, "BARCLAYS"),
    (40145, "BBASE"), (40012, "BBVA MEXICO"), (40112, "BMONEX"), (90677, "CAJA POP MEXICA"), (90683, "CAJA TELEFONIST"),
    (90715, "CASHI CUENTA"), (40124, "CITI MEXICO"), (90730, "Clip"), (90901, "CLS"), (90903, "CoDi Valida"),
    (40130, "COMPARTAMOS"), (40140, "CONSUBANCO"), (90725, "COOPDESARROLLO"), (90652, "CREDICAPITAL"), (90688, "CREDICLUB"),
    (90680, "CRISTOBAL COLON"), (90723, "Cuenca"), (90729, "Dep y Pag Dig"), (40151, "DONDE"), (90616, "FINAMEX"),
    (90634, "FINCOMUN"), (90734, "FINCO PAY"), (90738, "FINTOC"), (90699, "FONDEADORA"), (90685, "FONDO (FIRA)"),
    (90601, "GBM"), (40167, "HEY BANCO"), (37168, "HIPOTECARIA FED"), (40021, "HSBC"), (40155, "ICBC"),
    (40036, "INBURSA"), (90902, "INDEVAL"), (40150, "INMOBILIARIO"), (40136, "INTERCAM BANCO"), (40059, "INVEX"),
    (40110, "JP MORGAN"), (40128, "KAPITAL"), (90661, "KLAR"), (90653, "KUSPIT"), (90670, "LIBERTAD"),
    (90602, "MASARI"), (90722, "Mercado Pago W"), (90720, "MexPago"), (40042, "MIFEL"), (40158, "MIZUHO BANK"),
    (90600, "MONEXCB"), (40108, "MUFG"), (40132, "MULTIVA BANCO"), (37135, "NAFIN"), (40638, "NUBANK"),
    (90710, "NVIO"), (40148, "PAGATODO"), (90732, "Peibo"), (90714, "PPBALANCEMX"), (90620, "PROFUTURO"),
    (40170, "REVOLUT BANK"), (40156, "SABADELL"), (40014, "SANTANDER"), (40044, "SCOTIABANK"), (40157, "SHINHAN"),
    (90728, "SPIN BY OXXO"), (90646, "STP"), (90703, "TESORED"), (90684, "TRANSFER"), (90727, "TRANSFER DIRECT"),
    (90631, "TRF"), (40138, "UALA"), (90656, "UNAGRA"), (90617, "VALMEX"), (90605, "VALUE"),
    (40113, "VE POR MAS"), (40141, "VOLKSWAGEN"),
];

/// Institución por clave completa de Banxico (p. ej. `40012`, como la envía pey en `bankCode`).
pub fn institucion(clave: u32) -> Option<&'static str> {
    INSTITUCIONES.iter().find(|(c, _)| *c == clave).map(|(_, n)| *n)
}

/// Institución por los 3 primeros dígitos de una CLABE.
pub fn banco_de_clabe(c: &str) -> Option<&'static str> {
    let codigo: u32 = c.get(..3)?.parse().ok()?;
    INSTITUCIONES.iter().find(|(k, _)| k % 1000 == codigo).map(|(_, n)| *n)
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct InfoClabe {
    pub clabe: String,
    pub valida: bool,
    pub banco: String,
    pub codigo_banco: String,
    pub plaza: String,
    pub cuenta: String,
    pub digito: String,
    /// Dígito de control correcto para los 17 primeros dígitos (si son 17 dígitos).
    pub digito_esperado: Option<u8>,
    pub mensaje: String,
}

/// Desarma y valida una CLABE (acepta espacios y guiones).
pub fn analizar_clabe(entrada: &str) -> InfoClabe {
    let c: String = entrada.chars().filter(char::is_ascii_digit).collect();
    let otros = entrada.chars().any(|ch| !(ch.is_ascii_digit() || ch.is_whitespace() || ch == '-'));
    let parte = |a: usize, b: usize| c.get(a..b.min(c.len())).unwrap_or("").to_string();
    let digito_esperado = (c.len() >= 17).then(|| (0..=9u8).find(|d| clabe_valida(&format!("{}{d}", &c[..17])))).flatten();
    let valida = !otros && clabe_valida(&c);
    let banco = banco_de_clabe(&c).unwrap_or("").to_string();
    let mensaje = if otros {
        "La CLABE sólo lleva dígitos.".to_string()
    } else if c.len() != 18 {
        format!("La CLABE tiene 18 dígitos; escribiste {}.", c.len())
    } else if !valida {
        format!("El dígito de control no coincide: con estos 17 dígitos debería ser {}.", digito_esperado.map(|d| d.to_string()).unwrap_or_default())
    } else if banco.is_empty() {
        "Estructura válida, pero el código de banco no está en el catálogo de Banxico que trae Mistique.".to_string()
    } else {
        format!("CLABE válida de {banco}.")
    };
    InfoClabe { valida, codigo_banco: parte(0, 3), plaza: parte(3, 6), cuenta: parte(6, 17), digito: parte(17, 18), banco, digito_esperado, mensaje, clabe: c }
}

// =============================================================================================
// Borrador del Complemento para recepción de pagos (CFDI 4.0 + Pagos 2.0)
// =============================================================================================

/// Escapa texto para XML (atributos y contenido) y quita caracteres no permitidos en XML 1.0.
pub fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            '\t' | '\n' | '\r' => o.push(' '),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => o.push(c),
        }
    }
    o
}

/// Importe con 2 decimales (centavos no negativos).
fn importe(c: i64) -> String {
    let c = c.max(0);
    format!("{}.{:02}", c / 100, c % 100)
}

/// `YYYY-MM-DD HH:MM:SS` → `YYYY-MM-DDTHH:MM:SS`.
fn fecha_cfdi(s: &str) -> String {
    let s = s.trim();
    if !s.is_ascii() {
        return String::new();
    }
    if s.len() >= 19 { format!("{}T{}", &s[..10], &s[11..19]) } else if s.len() == 10 { format!("{s}T12:00:00") } else { s.replace(' ', "T") }
}

#[derive(Debug, Clone, Default)]
pub struct DatosRep {
    pub emisor_rfc: String,
    pub emisor_nombre: String,
    pub receptor_rfc: String,
    pub receptor_nombre: String,
    /// Folio interno del REP.
    pub folio: String,
    /// Fecha de emisión `YYYY-MM-DD HH:MM:SS`.
    pub fecha_emision: String,
    /// Fecha del pago `YYYY-MM-DD HH:MM:SS`.
    pub fecha_pago: String,
    pub monto_pago_c: i64,
    /// Clave de rastreo SPEI o, si no la hay, el id de transacción de pey.
    pub num_operacion: String,
    /// Folio del comprobante de Mistique al que corresponde el pago.
    pub folio_docto: String,
    pub saldo_anterior_c: i64,
}

const MARCA_BORRADOR: &str = "BORRADOR — sin timbrar, requiere PAC";

/// XML del recibo electrónico de pago (CFDI 4.0, TipoDeComprobante "P", complemento Pagos 2.0)
/// según la guía de llenado del SAT. Es un borrador: le faltan sello, certificado y timbre, y los
/// datos que Mistique no conoce van entre corchetes para que los complete el emisor o su PAC.
pub fn rep_xml(d: &DatosRep) -> String {
    let e = |s: &str| xml_escape(s);
    let o = |s: &str, ph: &str| if s.trim().is_empty() { ph.to_string() } else { xml_escape(s.trim()) };
    let pagado = d.monto_pago_c.min(d.saldo_anterior_c).max(0);
    let insoluto = (d.saldo_anterior_c - pagado).max(0);
    let mut x = String::new();
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str(&format!("<!-- {MARCA_BORRADOR}. Generado por Mistique a partir de un pago CoDi recibido vía pey. No tiene validez fiscal hasta que un PAC lo selle y timbre. -->\n"));
    x.push_str("<!-- Completa los valores entre corchetes. Sello, NoCertificado, Certificado y TimbreFiscalDigital los agrega tu sistema de facturación o tu PAC. -->\n");
    x.push_str("<!-- IdDocumento es el folio fiscal (UUID) de la factura PPD timbrada. Si esa factura tiene IVA, ObjetoImpDR es 02 y se agregan ImpuestosDR y los totales de impuestos. -->\n");
    x.push_str(concat!(
        "<cfdi:Comprobante xmlns:cfdi=\"http://www.sat.gob.mx/cfd/4\" xmlns:pago20=\"http://www.sat.gob.mx/Pagos20\" ",
        "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
        "xsi:schemaLocation=\"http://www.sat.gob.mx/cfd/4 http://www.sat.gob.mx/sitio_internet/cfd/4/cfdv40.xsd ",
        "http://www.sat.gob.mx/Pagos20 http://www.sat.gob.mx/sitio_internet/cfd/Pagos/Pagos20.xsd\""
    ));
    x.push_str(&format!(
        " Version=\"4.0\" Serie=\"REP\" Folio=\"{}\" Fecha=\"{}\" SubTotal=\"0\" Moneda=\"XXX\" Total=\"0\" TipoDeComprobante=\"P\" Exportacion=\"01\" LugarExpedicion=\"[CP_EXPEDICION]\">\n",
        o(&d.folio, "[FOLIO]"),
        e(&fecha_cfdi(&d.fecha_emision))
    ));
    x.push_str(&format!(
        "  <cfdi:Emisor Rfc=\"{}\" Nombre=\"{}\" RegimenFiscal=\"[REGIMEN_FISCAL]\"/>\n",
        o(&d.emisor_rfc, "[RFC_EMISOR]"),
        o(&d.emisor_nombre, "[NOMBRE_EMISOR]")
    ));
    x.push_str(&format!(
        "  <cfdi:Receptor Rfc=\"{}\" Nombre=\"{}\" DomicilioFiscalReceptor=\"[CP_RECEPTOR]\" RegimenFiscalReceptor=\"[REGIMEN_RECEPTOR]\" UsoCFDI=\"CP01\"/>\n",
        o(&d.receptor_rfc, "[RFC_RECEPTOR]"),
        o(&d.receptor_nombre, "[NOMBRE_RECEPTOR]")
    ));
    x.push_str("  <cfdi:Conceptos>\n");
    x.push_str("    <cfdi:Concepto ClaveProdServ=\"84111506\" Cantidad=\"1\" ClaveUnidad=\"ACT\" Descripcion=\"Pago\" ValorUnitario=\"0\" Importe=\"0\" ObjetoImp=\"01\"/>\n");
    x.push_str("  </cfdi:Conceptos>\n");
    x.push_str("  <cfdi:Complemento>\n");
    x.push_str("    <pago20:Pagos Version=\"2.0\">\n");
    x.push_str(&format!("      <pago20:Totales MontoTotalPagos=\"{}\"/>\n", importe(d.monto_pago_c)));
    x.push_str(&format!(
        "      <pago20:Pago FechaPago=\"{}\" FormaDePagoP=\"03\" MonedaP=\"MXN\" TipoCambioP=\"1\" Monto=\"{}\" NumOperacion=\"{}\">\n",
        e(&fecha_cfdi(&d.fecha_pago)),
        importe(d.monto_pago_c),
        o(&d.num_operacion.chars().take(100).collect::<String>(), "[NUM_OPERACION]")
    ));
    x.push_str(&format!(
        "        <pago20:DoctoRelacionado IdDocumento=\"[UUID_FACTURA_PPD]\" Folio=\"{}\" MonedaDR=\"MXN\" EquivalenciaDR=\"1\" NumParcialidad=\"1\" ImpSaldoAnt=\"{}\" ImpPagado=\"{}\" ImpSaldoInsoluto=\"{}\" ObjetoImpDR=\"01\"/>\n",
        o(&d.folio_docto.chars().take(40).collect::<String>(), "[FOLIO_FACTURA]"),
        importe(d.saldo_anterior_c),
        importe(pagado),
        importe(insoluto)
    ));
    x.push_str("      </pago20:Pago>\n");
    x.push_str("    </pago20:Pagos>\n");
    x.push_str("  </cfdi:Complemento>\n");
    x.push_str("</cfdi:Comprobante>\n");
    x
}

/// Clave de rastreo y banco ordenante que pey manda en `metadata` del aviso de pago.
fn metadata_pago(raw: &str) -> (String, Option<u32>) {
    let v: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let m = v.get("metadata").unwrap_or(&Value::Null);
    let rastreo = m.get("trackingKey").and_then(|x| x.as_str().map(str::to_string).or_else(|| x.as_u64().map(|n| n.to_string()))).unwrap_or_default();
    let banco = m.get("bankCode").and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))).and_then(|n| u32::try_from(n).ok());
    (rastreo.chars().filter(|c| c.is_ascii_alphanumeric()).take(30).collect(), banco)
}

#[derive(Debug, Serialize, FromRow)]
struct PagoFila {
    transaction_id: String,
    cobro_id: String,
    monto_c: i64,
    pagado_en: String,
    raw: String,
    concepto: String,
    cobro_monto_c: i64,
    folio: String,
    cliente: String,
    cliente_rfc: String,
    factura_monto_c: i64,
}

const SQL_PAGOS: &str = "SELECT p.transaction_id, p.cobro_id, p.monto_c, p.pagado_en, p.raw, c.concepto, c.monto_c AS cobro_monto_c,
        COALESCE(f.folio, '') AS folio, COALESCE(f.cliente_nombre, '') AS cliente, COALESCE(f.cliente_rfc, '') AS cliente_rfc,
        COALESCE(f.monto_c, 0) AS factura_monto_c
     FROM pagos p
     JOIN cobros c ON c.id = p.cobro_id
     LEFT JOIN facturas f ON f.id = (SELECT f2.id FROM facturas f2 WHERE f2.cobro_id = c.id AND f2.referencia LIKE '%' || p.transaction_id ORDER BY f2.id LIMIT 1)
     WHERE c.org_id = ? AND c.estado = 'pagado'";

async fn pagos_recibidos(st: &AppState, org: &str) -> Result<Vec<PagoFila>, AppError> {
    Ok(sqlx::query_as::<_, PagoFila>(&format!("{SQL_PAGOS} ORDER BY p.pagado_en DESC LIMIT 50")).bind(org).fetch_all(&st.db).await?)
}

fn datos_rep(o: &Org, p: &PagoFila) -> DatosRep {
    let (rastreo, _) = metadata_pago(&p.raw);
    let saldo = if p.factura_monto_c > 0 { p.factura_monto_c } else if p.cobro_monto_c > 0 { p.cobro_monto_c } else { p.monto_c };
    DatosRep {
        emisor_rfc: o.rfc.clone(),
        emisor_nombre: if o.razon_social.is_empty() { o.nombre.clone() } else { o.razon_social.clone() },
        receptor_rfc: if p.cliente_rfc.is_empty() { "XAXX010101000".into() } else { p.cliente_rfc.clone() },
        receptor_nombre: if p.cliente.is_empty() { "Público en general".into() } else { p.cliente.clone() },
        folio: if p.folio.is_empty() { p.transaction_id.chars().rev().take(10).collect::<Vec<_>>().into_iter().rev().collect() } else { p.folio.clone() },
        fecha_emision: util::ahora_iso(),
        fecha_pago: p.pagado_en.clone(),
        monto_pago_c: p.monto_c,
        num_operacion: if rastreo.is_empty() { p.transaction_id.clone() } else { rastreo },
        folio_docto: p.folio.clone(),
        saldo_anterior_c: saldo,
    }
}

/// `GET /o/{org}/conectores/rep/{transaction_id}.xml` — descarga el borrador.
async fn rep_descarga(State(st): State<AppState>, _s: Sesion, Path((org, archivo)): Path<(String, String)>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "conectores").await?;
    let tx = archivo.trim_end_matches(".xml");
    let p = sqlx::query_as::<_, PagoFila>(&format!("{SQL_PAGOS} AND p.transaction_id = ?"))
        .bind(&o.id)
        .bind(tx)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NoEncontrado)?;
    let xml = rep_xml(&datos_rep(&o, &p));
    let nombre: String = format!("REP-BORRADOR-{}", if p.folio.is_empty() { tx } else { &p.folio }).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/xml; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nombre}.xml\"")),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        xml,
    )
        .into_response())
}

// =============================================================================================
// CEP: guía de consulta
// =============================================================================================

pub const URL_CEP: &str = "https://www.banxico.org.mx/cep/";

#[derive(Debug, Default, Deserialize)]
pub struct CepForm {
    #[serde(default)]
    pub fecha: String,
    #[serde(default)]
    pub criterio: String,
    #[serde(default)]
    pub clave: String,
    #[serde(default)]
    pub emisor: String,
    #[serde(default)]
    pub receptor: String,
    #[serde(default)]
    pub cuenta: String,
    #[serde(default)]
    pub monto: String,
}

fn fecha_valida(f: &str) -> bool {
    chrono::NaiveDate::parse_from_str(f, "%Y-%m-%d").is_ok()
}

/// Revisa los datos y devuelve (errores, avisos, pasos con los valores exactos a capturar).
pub fn guia_cep(f: &CepForm, hoy: &str) -> Value {
    let mut errores: Vec<String> = vec![];
    let mut avisos: Vec<String> = vec![];
    let fecha = f.fecha.trim();
    if !fecha_valida(fecha) {
        errores.push("Escribe la fecha del pago (AAAA-MM-DD).".into());
    } else if fecha > hoy {
        errores.push("La fecha del pago no puede ser futura.".into());
    }
    let por_referencia = f.criterio == "referencia";
    let clave: String = f.clave.trim().to_ascii_uppercase();
    if por_referencia {
        if clave.is_empty() || clave.len() > 7 || !clave.bytes().all(|b| b.is_ascii_digit()) {
            errores.push("La referencia numérica SPEI tiene de 1 a 7 dígitos.".into());
        }
    } else if clave.is_empty() || clave.len() > 30 || !clave.bytes().all(|b| b.is_ascii_alphanumeric()) {
        errores.push("La clave de rastreo tiene hasta 30 letras y números, sin espacios.".into());
    }
    let cuenta: String = f.cuenta.chars().filter(char::is_ascii_digit).collect();
    let mut receptor = f.receptor.trim().to_string();
    let tipo_cuenta = match cuenta.len() {
        0 => {
            avisos.push("Sin cuenta beneficiaria ni monto, Banxico sólo muestra el estado del pago, no el comprobante.".into());
            ""
        }
        18 => {
            let info = analizar_clabe(&cuenta);
            if !info.valida {
                errores.push(info.mensaje);
            } else if receptor.is_empty() && !info.banco.is_empty() {
                receptor = info.banco.clone();
            }
            "CLABE"
        }
        16 => "tarjeta de débito",
        10 => "número celular (Dimo)",
        _ => {
            errores.push("La cuenta beneficiaria es una CLABE (18), tarjeta de débito (16) o celular (10 dígitos).".into());
            ""
        }
    };
    let monto = parse_centavos(&f.monto).filter(|c| *c > 0);
    if !f.monto.trim().is_empty() && monto.is_none() {
        errores.push("El monto debe ser mayor a cero.".into());
    }
    if f.emisor.trim().is_empty() {
        errores.push("Indica el banco desde el que se envió el pago (institución emisora).".into());
    }
    if receptor.is_empty() {
        errores.push("Indica el banco que recibió el pago (institución receptora).".into());
    }
    let mut pasos = vec![
        format!("Abre {URL_CEP} (sitio oficial de Banco de México)."),
        format!("Fecha en la que realizó el pago: {fecha}"),
        format!("Criterio de búsqueda: {}", if por_referencia { "Número de referencia" } else { "Clave de rastreo" }),
        format!("{}: {clave}", if por_referencia { "Número de referencia" } else { "Clave de rastreo" }),
        format!("Institución emisora del pago: {}", f.emisor.trim()),
        format!("Institución receptora del pago: {receptor}"),
    ];
    if !cuenta.is_empty() {
        pasos.push(format!("Cuenta beneficiaria ({tipo_cuenta}): {cuenta}"));
    }
    if let Some(m) = monto {
        pasos.push(format!("Monto del pago: {}.{:02}", m / 100, m % 100));
    }
    pasos.push("Escribe el código de la imagen de seguridad y consulta; descarga el CEP en PDF o XML.".into());
    json!({ "ok": errores.is_empty(), "errores": errores, "avisos": avisos, "pasos": pasos, "url": URL_CEP })
}

// =============================================================================================
// Comparador de costos por riel
// =============================================================================================

#[derive(Debug, Serialize)]
pub struct FilaCosto {
    pub riel: &'static str,
    pub tarifa: String,
    pub comision_c: Option<i64>,
    pub neto_c: Option<i64>,
    pub pct: String,
    pub nota: &'static str,
    pub fuente: &'static str,
    pub en_mistique: bool,
}

/// `num / den` redondeado a entero (mitad hacia arriba; valores no negativos).
fn redondear(num: i128, den: i128) -> i128 {
    (num + den / 2) / den
}

/// Comisión en centavos: porcentaje en puntos base (1 % = 100) + fijo, con o sin IVA del 16 %.
fn tarifa_c(monto_c: i64, pb: i64, fijo_c: i64, con_iva: bool) -> i64 {
    let base = redondear(i128::from(monto_c) * i128::from(pb), 10_000) + i128::from(fijo_c);
    let total = if con_iva { base + redondear(base * 16, 100) } else { base };
    i64::try_from(total).unwrap_or(i64::MAX)
}

fn pct(comision_c: i64, monto_c: i64) -> String {
    if monto_c <= 0 {
        return "0.00 %".into();
    }
    let p = redondear(i128::from(comision_c) * 10_000, i128::from(monto_c));
    format!("{}.{:02} %", p / 100, p % 100)
}

pub fn comparar(monto_c: i64) -> Vec<FilaCosto> {
    let fila = |riel, tarifa: String, comision: Option<i64>, nota, fuente, en_mistique| FilaCosto {
        riel,
        tarifa,
        comision_c: comision,
        neto_c: comision.map(|c| monto_c - c),
        pct: comision.map(|c| pct(c, monto_c)).unwrap_or_default(),
        nota,
        fuente,
        en_mistique,
    };
    // Tarjeta: el estimador de comisiones de Mistique (tarifa de Stripe México).
    let r = mistique_facturacion::comisiones::rates();
    let est = mistique_facturacion::comisiones::estimate(util::decimal(monto_c), false);
    let tarjeta_c = (est.total * rust_decimal::Decimal::ONE_HUNDRED).round().to_i64().unwrap_or(0);
    vec![
        fila(
            "CoDi vía pey (Mistique)",
            "$0 por transacción".into(),
            Some(0),
            "Banxico: las operaciones CoDi no generan comisiones adicionales. pey: «Por el momento, la API no tiene costo».",
            "https://docs.pey.mx",
            true,
        ),
        fila(
            "Tarjeta nacional (Stripe México)",
            format!("{} % + ${} + IVA", (r.pct * rust_decimal::Decimal::ONE_HUNDRED).normalize(), r.fixed_mxn.normalize()),
            Some(tarjeta_c),
            "Tarifa estándar publicada; Stripe publica sus tarifas sin IVA.",
            "https://stripe.com/es-mx/pricing",
            false,
        ),
        fila("Terminal Clip (pago de contado)", "3.6 % + IVA".into(), Some(tarifa_c(monto_c, 360, 0, true)), "Tarifa publicada por Clip para pagos en una sola exhibición.", "https://apps.apple.com/mx/app/clip/id771245360", false),
        fila(
            "QR Mercado Pago · tarjeta de débito",
            "1.69 %".into(),
            Some(tarifa_c(monto_c, 169, 0, false)),
            "Según su ayuda, no incluye retenciones ni impuestos ajenos a Mercado Pago.",
            "https://www.mercadopago.com.mx/ayuda/cuanto-cuesta-recibir-pagos-con-codigo-QR_3605",
            false,
        ),
        fila(
            "QR Mercado Pago · tarjeta de crédito",
            "2.99 %".into(),
            Some(tarifa_c(monto_c, 299, 0, false)),
            "Según su ayuda, no incluye retenciones ni impuestos ajenos a Mercado Pago.",
            "https://www.mercadopago.com.mx/ayuda/cuanto-cuesta-recibir-pagos-con-codigo-QR_3605",
            false,
        ),
        fila("Efectivo en OXXO (Stripe México)", "4 % + $3 + IVA".into(), Some(tarifa_c(monto_c, 400, 300, true)), "Tarifa estándar publicada; Stripe publica sus tarifas sin IVA.", "https://stripe.com/es-mx/pricing", false),
        fila("Transferencia SPEI (Stripe México)", "$7 + IVA".into(), Some(tarifa_c(monto_c, 0, 700, true)), "Tarifa publicada por transacción.", "https://stripe.com/es-mx/pricing", false),
        fila("Efectivo con referencia (Paynet, PayCash)", "Varía según contrato".into(), None, "No publican una tarifa única para comercios.", "https://www.openpay.mx/paynet", false),
        fila("Compra ahora, paga después (Aplazo, Kueski Pay)", "Varía según contrato".into(), None, "La comisión al comercio se negocia; el crédito lo otorga el proveedor.", "https://aplazo.mx/comercios", false),
    ]
}

// =============================================================================================
// Páginas de herramientas
// =============================================================================================

#[derive(Debug, Serialize, FromRow)]
struct CargoRef {
    id: i64,
    concepto: String,
    monto_c: i64,
    vence: String,
    cliente: String,
}

#[derive(Debug, Serialize)]
struct PagoVista {
    transaction_id: String,
    concepto: String,
    monto_c: i64,
    pagado_en: String,
    folio: String,
    cliente: String,
    rastreo: String,
    emisor: String,
    url_xml: String,
}

/// `GET /o/{org}/conectores/h/{herramienta}` — referencias | clabe | rep | cep | costos
async fn herramienta(State(st): State<AppState>, s: Sesion, Path((org, h)): Path<(String, String)>) -> Result<Response, AppError> {
    let o = web::org_con(&st, &org, "conectores").await?;
    let (titulo, id_conector) = match h.as_str() {
        "referencias" => ("Referencias de pago con dígito verificador", "referencias"),
        "clabe" => ("Validador de CLABE", "clabe"),
        "rep" => ("Borrador de complemento de pago (REP 2.0)", "rep"),
        "cep" => ("Verificar una transferencia en el CEP de Banxico", "cep"),
        "costos" => ("Comparador de costos por riel", "comparador"),
        _ => return Err(AppError::NoEncontrado),
    };
    let c = conector(id_conector).ok_or(AppError::NoEncontrado)?;
    let ficha = tarjeta(&o, c, false);
    let mut cargos: Vec<CargoRef> = vec![];
    let mut pagos: Vec<PagoVista> = vec![];
    if h == "referencias" {
        cargos = sqlx::query_as::<_, CargoRef>(
            "SELECT g.id, g.concepto, g.monto_c, g.vence, COALESCE(cl.nombre, '') AS cliente
             FROM cargos g LEFT JOIN clientes cl ON cl.id = g.cliente_id
             WHERE g.org_id = ? AND g.estado = 'pendiente' ORDER BY g.vence, g.id LIMIT 40",
        )
        .bind(&o.id)
        .fetch_all(&st.db)
        .await?;
    }
    if h == "rep" || h == "cep" {
        pagos = pagos_recibidos(&st, &o.id)
            .await?
            .into_iter()
            .map(|p| {
                let (rastreo, banco) = metadata_pago(&p.raw);
                PagoVista {
                    url_xml: format!("/o/{}/conectores/rep/{}.xml", o.id, p.transaction_id),
                    emisor: banco.and_then(institucion).unwrap_or("").to_string(),
                    rastreo,
                    transaction_id: p.transaction_id,
                    concepto: p.concepto,
                    monto_c: p.monto_c,
                    pagado_en: p.pagado_en,
                    folio: p.folio,
                    cliente: p.cliente,
                }
            })
            .collect();
    }
    let receptor = banco_de_clabe(&o.clabe).unwrap_or("");
    web::render(
        &st,
        &s,
        Pagina::org(&o, "conectores"),
        "conectores_herramienta.html",
        context! {
            herramienta => h, titulo, ficha, cargos, pagos, receptor,
            org_clabe => o.clabe.clone(),
            hoy => util::hoy(),
            url_cep => URL_CEP,
            marca_borrador => MARCA_BORRADOR,
            tiene_egresos => o.tiene("egresos"),
            filas_costos => comparar(50_000),
            instituciones => INSTITUCIONES.iter().map(|(k, n)| context! { codigo => format!("{:03}", k % 1000), clave => k, nombre => n }).collect::<Vec<_>>(),
        },
    )
}

// =============================================================================================
// API JSON (las páginas las llaman con `Mistique.post`)
// =============================================================================================

fn json_error(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, axum::Json(json!({ "ok": false, "error": msg }))).into_response()
}

#[derive(Debug, Default, Deserialize)]
struct RefForm {
    #[serde(default)]
    accion: String,
    #[serde(default)]
    algoritmo: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    fecha: String,
    #[serde(default)]
    texto: String,
}

/// Genera o valida una referencia. `algoritmo`: `spei7` (7 dígitos con Luhn), `luhn`, `rf`.
pub fn referencia(accion: &str, algoritmo: &str, id: &str, fecha: &str, texto: &str) -> Result<Value, String> {
    if accion == "validar" {
        let t: String = texto.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_ascii_uppercase();
        if t.is_empty() {
            return Err("Pega la referencia que quieres validar.".into());
        }
        if t.starts_with("RF") && t.is_ascii() {
            let valida = rf_valida(&t);
            let sugerida = if valida || t.len() < 5 { None } else { rf_generar(&t[4..]) };
            return Ok(json!({ "ok": true, "valida": valida, "referencia": t, "algoritmo": "ISO 11649 (RF, MOD 97-10)",
                "sugerida": sugerida, "detalle": if valida { "Los dígitos de control RF son correctos." } else { "Los dígitos de control RF no coinciden (o la base no es alfanumérica de 1 a 21 caracteres)." } }));
        }
        if !t.bytes().all(|b| b.is_ascii_digit()) || t.len() < 2 {
            return Err("Una referencia Luhn es numérica (al menos 2 dígitos); una ISO 11649 empieza con RF.".into());
        }
        let valida = luhn_valida(&t);
        let base = &t[..t.len() - 1];
        let sugerida = if valida { None } else { luhn_digito(base).map(|d| format!("{base}{d}")) };
        return Ok(json!({ "ok": true, "valida": valida, "referencia": t, "algoritmo": "Luhn (módulo 10)", "sugerida": sugerida,
            "detalle": if valida { "El dígito verificador Luhn es correcto." } else { "El último dígito no es el verificador Luhn correcto." } }));
    }
    let id_limpio: String = id.trim().to_ascii_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if id_limpio.is_empty() {
        return Err("Escribe el folio del cargo o del cliente.".into());
    }
    let fecha = fecha.trim();
    let fecha_corta = if fecha.is_empty() {
        String::new()
    } else if fecha_valida(fecha) {
        format!("{}{}{}", &fecha[2..4], &fecha[5..7], &fecha[8..10])
    } else {
        return Err("La fecha debe ser AAAA-MM-DD.".into());
    };
    match algoritmo {
        "spei7" => {
            let n: u64 = id_limpio.parse().map_err(|_| "Para la referencia SPEI de 7 dígitos el folio debe ser numérico.".to_string())?;
            let base = format!("{:06}", n % 1_000_000);
            let d = luhn_digito(&base).ok_or("Folio inválido")?;
            Ok(json!({ "ok": true, "referencia": format!("{base}{d}"), "algoritmo": "Luhn (módulo 10) sobre 6 dígitos",
                "detalle": "Cabe en la referencia numérica de una transferencia SPEI (hasta 7 dígitos). Usa los últimos 6 dígitos del folio; la fecha no se incluye porque no cabe." }))
        }
        "luhn" => {
            if !id_limpio.bytes().all(|b| b.is_ascii_digit()) {
                return Err("Luhn sólo admite dígitos: usa un folio numérico o elige ISO 11649.".into());
            }
            let base = format!("{id_limpio}{fecha_corta}");
            if base.len() > 30 {
                return Err("La base no puede pasar de 30 dígitos.".into());
            }
            let d = luhn_digito(&base).ok_or("Folio inválido")?;
            Ok(json!({ "ok": true, "referencia": format!("{base}{d}"), "algoritmo": "Luhn (módulo 10)",
                "detalle": if fecha_corta.is_empty() { "Folio + dígito verificador.".to_string() } else { format!("Folio + fecha AAMMDD ({fecha_corta}) + dígito verificador.") } }))
        }
        "rf" => {
            let base = format!("{id_limpio}{fecha_corta}");
            let r = rf_generar(&base).ok_or("La base ISO 11649 es de 1 a 21 letras o dígitos.")?;
            let impresa: String = r.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join(" ");
            Ok(json!({ "ok": true, "referencia": r, "impresa": impresa, "algoritmo": "ISO 11649 (RF, MOD 97-10)",
                "detalle": "Estándar internacional de referencia del acreedor. Revisa que el canal de pago acepte letras en la referencia." }))
        }
        _ => Err("Algoritmo desconocido.".into()),
    }
}

async fn api_referencia(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, axum::Json(f): axum::Json<RefForm>) -> Result<Response, AppError> {
    web::org_con(&st, &org, "conectores").await?;
    Ok(match referencia(&f.accion, &f.algoritmo, &f.id, &f.fecha, &f.texto) {
        Ok(v) => web::json_ok(v),
        Err(e) => json_error(&e),
    })
}

#[derive(Debug, Default, Deserialize)]
struct ClabeForm {
    #[serde(default)]
    clabe: String,
}

async fn api_clabe(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, axum::Json(f): axum::Json<ClabeForm>) -> Result<Response, AppError> {
    web::org_con(&st, &org, "conectores").await?;
    if f.clabe.trim().is_empty() {
        return Ok(json_error("Escribe una CLABE."));
    }
    let info = analizar_clabe(&f.clabe);
    Ok(web::json_ok(json!({ "ok": true, "clabe": info })))
}

async fn api_cep(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, axum::Json(f): axum::Json<CepForm>) -> Result<Response, AppError> {
    web::org_con(&st, &org, "conectores").await?;
    Ok(web::json_ok(guia_cep(&f, &util::hoy())))
}

#[derive(Debug, Default, Deserialize)]
struct CostosForm {
    #[serde(default)]
    monto: String,
}

async fn api_costos(State(st): State<AppState>, _s: Sesion, Path(org): Path<String>, axum::Json(f): axum::Json<CostosForm>) -> Result<Response, AppError> {
    web::org_con(&st, &org, "conectores").await?;
    match parse_centavos(&f.monto).filter(|c| *c > 0 && *c <= 10_000_000_000) {
        Some(m) => Ok(web::json_ok(json!({ "ok": true, "monto_c": m, "filas": comparar(m) }))),
        None => Ok(json_error("Escribe un monto mayor a cero (hasta $100,000,000).")),
    }
}

// =============================================================================================
// Pruebas
// =============================================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    const ORGS: [&str; 4] = ["hospital-valle-alto", "colegio-aurora", "la-frontera-cocina", "pulso-estudio"];

    // ---------------------------------------------------------------- algoritmos
    #[test]
    fn luhn_con_ejemplos_publicados() {
        // Ejemplo de Wikipedia (ISO/IEC 7812-1): base 1789372997 → dígito 4.
        assert_eq!(luhn_digito("1789372997"), Some(4));
        assert!(luhn_valida("17893729974"));
        // Ejemplo clásico 79927398713.
        assert!(luhn_valida("79927398713"));
        assert!(!luhn_valida("79927398710"));
        // Detecta un dígito cambiado y una transposición adyacente.
        assert!(!luhn_valida("17893729984"));
        assert!(!luhn_valida("71893729974"));
        assert_eq!(luhn_digito(""), None);
        assert_eq!(luhn_digito("12a"), None);
        assert!(!luhn_valida("7"));
    }

    #[test]
    fn iso_11649_con_ejemplos_publicados() {
        // Ejemplos de la página "Creditor Reference" (ISO 11649).
        assert!(rf_valida("RF18 5390 0754 7034"));
        assert!(rf_valida("RF18000000000539007547034"));
        assert_eq!(rf_generar("539007547034").as_deref(), Some("RF18539007547034"));
        assert!(rf_valida("RF712348231"));
        assert!(!rf_valida("RF19539007547034"));
        assert!(!rf_valida("RF18539007547043"));
        assert!(!rf_valida("XX18539007547034"));
        assert_eq!(rf_generar(""), None);
        assert_eq!(rf_generar("1234567890123456789012"), None, "máximo 21 caracteres");
        // Con letras (A=10 … Z=35) y vuelta.
        let r = rf_generar("cargo42").unwrap();
        assert!(r.starts_with("RF") && r.ends_with("CARGO42") && rf_valida(&r), "{r}");
    }

    #[test]
    fn referencias_generar_y_validar() {
        let v = referencia("generar", "spei7", "1234567", "", "").unwrap();
        let r = v["referencia"].as_str().unwrap();
        assert_eq!(r.len(), 7);
        assert!(r.starts_with("234567") && luhn_valida(r), "{r}");
        let v = referencia("generar", "luhn", "42", "2026-12-10", "").unwrap();
        let r = v["referencia"].as_str().unwrap().to_string();
        assert!(r.starts_with("42261210") && luhn_valida(&r), "{r}");
        let ok = referencia("validar", "", "", "", &r).unwrap();
        assert_eq!(ok["valida"], true);
        let mala = format!("{}{}", &r[..r.len() - 1], (r.as_bytes()[r.len() - 1] - b'0' + 1) % 10);
        let v = referencia("validar", "", "", "", &mala).unwrap();
        assert_eq!(v["valida"], false);
        assert_eq!(v["sugerida"].as_str(), Some(r.as_str()));
        let v = referencia("generar", "rf", "A-17", "2026-01-31", "").unwrap();
        let rf = v["referencia"].as_str().unwrap();
        assert!(rf.ends_with("A17260131") && rf_valida(rf), "{rf}");
        assert_eq!(referencia("validar", "", "", "", "rf18 5390 0754 7034").unwrap()["valida"], true);
        assert!(referencia("generar", "luhn", "AB", "", "").is_err());
        assert!(referencia("generar", "spei7", "", "", "").is_err());
        assert!(referencia("generar", "rf", "1", "31/01/2026", "").is_err());
        assert!(referencia("validar", "", "", "", "").is_err());
    }

    // ---------------------------------------------------------------- CLABE
    #[test]
    fn clabe_valida_e_invalida() {
        // Ejemplo de Wikipedia: 032180000118359719 (BanBajío, plaza 180).
        let i = analizar_clabe("032 180 00011835971 9");
        assert!(i.valida, "{i:?}");
        assert_eq!((i.codigo_banco.as_str(), i.plaza.as_str(), i.cuenta.as_str(), i.digito.as_str()), ("032", "180", "00011835971", "9"));
        assert_eq!(i.digito_esperado, Some(9));
        // 032 no está en el catálogo vigente del CEP: estructura válida pero sin banco.
        assert_eq!(i.banco, "");
        let b = analizar_clabe("002010077777777771");
        assert!(b.valida && b.banco == "BANAMEX", "{b:?}");
        let mala = analizar_clabe("002010077777777770");
        assert!(!mala.valida);
        assert_eq!(mala.digito_esperado, Some(1));
        assert!(mala.mensaje.contains("debería ser 1"));
        assert!(!analizar_clabe("12345").valida);
        assert!(!analizar_clabe("00201007777777777a").valida);
        // Coincide con el validador de egresos en todos los dígitos de control posibles.
        for d in 0..=9 {
            let c = format!("01218000123456789{d}");
            assert_eq!(analizar_clabe(&c).valida, clabe_valida(&c));
        }
        assert!(analizar_clabe("012180001234567899").valida, "ejemplo 012180001234567899");
    }

    #[test]
    fn catalogo_de_instituciones() {
        assert_eq!(institucion(40012), Some("BBVA MEXICO"));
        assert_eq!(institucion(90646), Some("STP"));
        assert_eq!(banco_de_clabe("646180000000000000"), Some("STP"));
        assert_eq!(banco_de_clabe("638180000000000000"), Some("NUBANK"));
        assert_eq!(banco_de_clabe("722180000000000000"), Some("Mercado Pago W"));
        // Los 3 últimos dígitos de las claves no se repiten (la búsqueda por CLABE es inequívoca).
        let mut cods: Vec<u32> = INSTITUCIONES.iter().map(|(k, _)| k % 1000).collect();
        cods.sort_unstable();
        let n = cods.len();
        cods.dedup();
        assert_eq!(cods.len(), n);
    }

    // ---------------------------------------------------------------- XML
    /// Verificador mínimo de XML bien formado: declaración, comentarios, etiquetas balanceadas,
    /// atributos entre comillas sin duplicados, entidades válidas y una sola raíz. Devuelve los
    /// elementos con sus atributos ya des-escapados.
    type Elementos = Vec<(String, Vec<(String, String)>)>;

    fn bien_formado(x: &str) -> Result<Elementos, String> {
        fn entidades(s: &str) -> Result<String, String> {
            let mut o = String::new();
            let mut it = s.split('&');
            o.push_str(it.next().unwrap_or(""));
            for parte in it {
                let (ent, resto) = parte.split_once(';').ok_or(format!("& sin ;: {parte}"))?;
                o.push(match ent {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ => return Err(format!("entidad desconocida &{ent};")),
                });
                o.push_str(resto);
            }
            Ok(o)
        }
        let nombre_ok = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '_' || c == '-' || c == '.');
        let mut pila: Vec<String> = vec![];
        let mut elementos = vec![];
        let mut raices = 0;
        let mut resto = x.trim_start_matches('\u{feff}');
        if let Some(r) = resto.strip_prefix("<?xml") {
            resto = &r[r.find("?>").ok_or("declaración sin cerrar")? + 2..];
        }
        while !resto.is_empty() {
            let i = resto.find('<').unwrap_or(resto.len());
            let texto = &resto[..i];
            if !texto.trim().is_empty() && pila.is_empty() {
                return Err(format!("texto fuera de la raíz: {texto}"));
            }
            entidades(texto)?;
            if texto.contains('>') {
                return Err("'>' suelto en texto".into());
            }
            resto = &resto[i..];
            if resto.is_empty() {
                break;
            }
            if let Some(r) = resto.strip_prefix("<!--") {
                let fin = r.find("-->").ok_or("comentario sin cerrar")?;
                if r[..fin].contains("--") {
                    return Err("'--' dentro de comentario".into());
                }
                resto = &r[fin + 3..];
                continue;
            }
            let fin = resto.find('>').ok_or("etiqueta sin cerrar")?;
            let etiqueta = &resto[1..fin];
            resto = &resto[fin + 1..];
            if let Some(n) = etiqueta.strip_prefix('/') {
                let abierto = pila.pop().ok_or(format!("cierre sin apertura </{n}>"))?;
                if abierto != n.trim() {
                    return Err(format!("cierre </{n}> no coincide con <{abierto}>"));
                }
                continue;
            }
            if etiqueta.contains('<') {
                return Err(format!("'<' dentro de etiqueta: {etiqueta}"));
            }
            let auto = etiqueta.ends_with('/');
            let cuerpo = etiqueta.trim_end_matches('/');
            let (nombre, mut attrs_txt) = cuerpo.split_once(char::is_whitespace).unwrap_or((cuerpo, ""));
            if !nombre_ok(nombre) {
                return Err(format!("nombre inválido <{nombre}>"));
            }
            let mut attrs: Vec<(String, String)> = vec![];
            loop {
                attrs_txt = attrs_txt.trim_start();
                if attrs_txt.is_empty() {
                    break;
                }
                let (n, r) = attrs_txt.split_once('=').ok_or(format!("atributo sin valor en <{nombre}>: {attrs_txt}"))?;
                let n = n.trim();
                if !nombre_ok(n) {
                    return Err(format!("nombre de atributo inválido '{n}'"));
                }
                let r = r.trim_start();
                let q = r.chars().next().ok_or("atributo vacío")?;
                if q != '"' && q != '\'' {
                    return Err(format!("atributo {n} sin comillas"));
                }
                let cierre = r[1..].find(q).ok_or(format!("comillas sin cerrar en {n}"))?;
                let valor = entidades(&r[1..1 + cierre])?;
                if attrs.iter().any(|(a, _)| a == n) {
                    return Err(format!("atributo duplicado {n}"));
                }
                attrs.push((n.to_string(), valor));
                attrs_txt = &r[cierre + 2..];
            }
            if pila.is_empty() {
                raices += 1;
            }
            elementos.push((nombre.to_string(), attrs));
            if !auto {
                pila.push(nombre.to_string());
            }
        }
        if !pila.is_empty() {
            return Err(format!("sin cerrar: {pila:?}"));
        }
        if raices != 1 {
            return Err(format!("{raices} raíces"));
        }
        Ok(elementos)
    }

    fn attr<'a>(els: &'a [(String, Vec<(String, String)>)], el: &str, a: &str) -> &'a str {
        els.iter().find(|(n, _)| n == el).and_then(|(_, at)| at.iter().find(|(k, _)| k == a)).map(|(_, v)| v.as_str()).unwrap_or("")
    }

    #[test]
    fn verificador_detecta_xml_malo() {
        assert!(bien_formado("<a><b></a></b>").is_err());
        assert!(bien_formado("<a x=\"1\" x=\"2\"/>").is_err());
        assert!(bien_formado("<a x=\"a&b\"/>").is_err());
        assert!(bien_formado("<a x=\"<\"/>").is_err());
        assert!(bien_formado("<a/><b/>").is_err());
        assert!(bien_formado("<a><!-- x -- y --></a>").is_err());
        assert!(bien_formado("<?xml version=\"1.0\"?><a x='1'>t &amp; u</a>").is_ok());
    }

    #[test]
    fn rep_bien_formado_y_escapado() {
        let d = DatosRep {
            emisor_rfc: "EKU9003173C9".into(),
            emisor_nombre: "Tacos \"El <Güero>\" & Hijos' S.A.".into(),
            receptor_rfc: String::new(),
            receptor_nombre: "Ana & Luis <script>\u{0007}".into(),
            folio: "LFC-000001".into(),
            fecha_emision: "2026-12-10 10:00:00".into(),
            fecha_pago: "2026-12-09 18:30:05".into(),
            monto_pago_c: 1,
            num_operacion: "MBAN01002612090001".into(),
            folio_docto: "LFC-000001".into(),
            saldo_anterior_c: 85_000,
        };
        let x = rep_xml(&d);
        assert!(x.contains(MARCA_BORRADOR));
        let els = bien_formado(&x).unwrap_or_else(|e| panic!("{e}\n{x}"));
        assert_eq!(els[0].0, "cfdi:Comprobante");
        assert_eq!(attr(&els, "cfdi:Comprobante", "TipoDeComprobante"), "P");
        assert_eq!(attr(&els, "cfdi:Comprobante", "Version"), "4.0");
        assert_eq!(attr(&els, "cfdi:Comprobante", "Moneda"), "XXX");
        assert_eq!(attr(&els, "cfdi:Comprobante", "SubTotal"), "0");
        assert_eq!(attr(&els, "cfdi:Comprobante", "Total"), "0");
        assert_eq!(attr(&els, "cfdi:Comprobante", "Exportacion"), "01");
        assert_eq!(attr(&els, "cfdi:Comprobante", "Fecha"), "2026-12-10T10:00:00");
        assert_eq!(attr(&els, "cfdi:Emisor", "Nombre"), "Tacos \"El <Güero>\" & Hijos' S.A.", "escapado y recuperado");
        assert_eq!(attr(&els, "cfdi:Receptor", "Nombre"), "Ana & Luis <script>", "sin caracteres de control");
        assert_eq!(attr(&els, "cfdi:Receptor", "Rfc"), "[RFC_RECEPTOR]");
        assert_eq!(attr(&els, "cfdi:Receptor", "UsoCFDI"), "CP01");
        assert_eq!(attr(&els, "cfdi:Concepto", "ClaveProdServ"), "84111506");
        assert_eq!(attr(&els, "cfdi:Concepto", "ClaveUnidad"), "ACT");
        assert_eq!(attr(&els, "cfdi:Concepto", "ObjetoImp"), "01");
        assert_eq!(attr(&els, "pago20:Pagos", "Version"), "2.0");
        assert_eq!(attr(&els, "pago20:Totales", "MontoTotalPagos"), "0.01");
        assert_eq!(attr(&els, "pago20:Pago", "FormaDePagoP"), "03");
        assert_eq!(attr(&els, "pago20:Pago", "MonedaP"), "MXN");
        assert_eq!(attr(&els, "pago20:Pago", "TipoCambioP"), "1");
        assert_eq!(attr(&els, "pago20:Pago", "Monto"), "0.01");
        assert_eq!(attr(&els, "pago20:Pago", "FechaPago"), "2026-12-09T18:30:05");
        assert_eq!(attr(&els, "pago20:Pago", "NumOperacion"), "MBAN01002612090001");
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "ImpSaldoAnt"), "850.00");
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "ImpPagado"), "0.01");
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "ImpSaldoInsoluto"), "849.99");
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "EquivalenciaDR"), "1");
        // Pago completo: saldo insoluto 0.
        let x = rep_xml(&DatosRep { monto_pago_c: 85_000, ..d });
        let els = bien_formado(&x).unwrap();
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "ImpSaldoInsoluto"), "0.00");
    }

    #[test]
    fn metadata_de_pey() {
        let raw = r#"{"metadata":{"trackingKey":"0192191042","bankCode":40012,"clabe":"000000000000000000"}}"#;
        assert_eq!(metadata_pago(raw), ("0192191042".to_string(), Some(40012)));
        assert_eq!(metadata_pago(r#"{"metadata":{"bankCode":"90646"}}"#), (String::new(), Some(90646)));
        assert_eq!(metadata_pago("no es json"), (String::new(), None));
    }

    // ---------------------------------------------------------------- CEP y costos
    #[test]
    fn guia_cep_valida_datos() {
        let f = CepForm {
            fecha: "2026-12-09".into(),
            criterio: "rastreo".into(),
            clave: "mban01002612090001".into(),
            emisor: "BBVA MEXICO".into(),
            cuenta: "002010077777777771".into(),
            monto: "850".into(),
            ..Default::default()
        };
        let g = guia_cep(&f, "2026-12-10");
        assert_eq!(g["ok"], true, "{g}");
        let pasos = g["pasos"].to_string();
        assert!(pasos.contains("MBAN01002612090001") && pasos.contains("BANAMEX") && pasos.contains("850.00"), "{pasos}");
        assert_eq!(g["url"], URL_CEP);
        let malo = guia_cep(&CepForm { fecha: "2027-01-01".into(), clave: "con espacio".into(), cuenta: "123".into(), ..Default::default() }, "2026-12-10");
        assert_eq!(malo["ok"], false);
        assert!(malo["errores"].as_array().unwrap().len() >= 4, "{malo}");
        let celular = guia_cep(&CepForm { fecha: "2026-12-09".into(), criterio: "referencia".into(), clave: "1234567".into(), emisor: "NUBANK".into(), receptor: "STP".into(), cuenta: "5512345678".into(), ..Default::default() }, "2026-12-10");
        assert_eq!(celular["ok"], true, "{celular}");
        assert!(celular["pasos"].to_string().contains("Dimo"));
        assert_eq!(guia_cep(&CepForm { criterio: "referencia".into(), clave: "12345678".into(), ..Default::default() }, "2026-12-10")["ok"], false);
    }

    #[test]
    fn comparador_con_tarifas_citadas() {
        let f = comparar(100_000); // $1,000.00
        assert_eq!(f[0].comision_c, Some(0));
        assert!(f[0].en_mistique);
        // Stripe tarjeta (valores por omisión): 3.6 % + $3 = $39.00; IVA $6.24 → $45.24.
        let tarjeta = f.iter().find(|x| x.riel.starts_with("Tarjeta")).unwrap();
        assert_eq!(tarjeta.comision_c, Some(4524));
        assert_eq!(tarjeta.neto_c, Some(100_000 - 4524));
        // OXXO vía Stripe: 4 % + $3 = $43.00; IVA $6.88 → $49.88.
        assert_eq!(f.iter().find(|x| x.riel.contains("OXXO")).unwrap().comision_c, Some(4988));
        // Clip 3.6 % + IVA = $36.00 + $5.76.
        assert_eq!(f.iter().find(|x| x.riel.contains("Clip")).unwrap().comision_c, Some(4176));
        // Mercado Pago débito 1.69 %.
        assert_eq!(f.iter().find(|x| x.riel.contains("débito")).unwrap().comision_c, Some(1690));
        // SPEI vía Stripe: $7 + IVA.
        assert_eq!(f.iter().find(|x| x.riel.contains("SPEI")).unwrap().comision_c, Some(812));
        // Sin tarifa pública: no se inventa.
        let bnpl = f.iter().find(|x| x.riel.contains("Aplazo")).unwrap();
        assert_eq!((bnpl.comision_c, bnpl.tarifa.as_str()), (None, "Varía según contrato"));
        assert!(f.iter().all(|x| x.fuente.starts_with("http")));
        assert_eq!(pct(4524, 100_000), "4.52 %");
    }

    #[test]
    fn catalogo_completo_y_honesto() {
        let mut ids: Vec<&str> = CATALOGO.iter().map(|c| c.id).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "ids únicos");
        for c in CATALOGO {
            assert!(!c.fuentes.is_empty(), "{} sin fuente", c.id);
            assert!(c.fuentes.iter().all(|(_, u)| u.starts_with("http")), "{}", c.id);
            if c.estado == Estado::Cuenta {
                assert!(!c.requiere.is_empty(), "{} debe decir qué se necesita", c.id);
            }
            if c.estado == Estado::Activo {
                assert!(c.id.starts_with("codi") || c.id == "webhooks", "sólo CoDi vía pey está activo: {}", c.id);
            }
            let texto = format!("{} {} {}", c.nombre, c.que_es, c.para_que).to_lowercase();
            assert!(!texto.contains("cripto") && !texto.contains("bitcoin"), "{}", c.id);
        }
    }

    // ---------------------------------------------------------------- HTTP
    async fn pedir(st: &AppState, metodo: &str, uri: &str, cuerpo: Value) -> (StatusCode, String, String) {
        let (cookie, csrf) = crate::pruebas::cookie(st, "jurado");
        let req = Request::builder()
            .method(metodo)
            .uri(uri)
            .header(header::COOKIE, cookie)
            .header("x-csrf", csrf)
            .header(header::CONTENT_TYPE, "application/json")
            .body(if metodo == "GET" { Body::empty() } else { Body::from(cuerpo.to_string()) })
            .unwrap();
        let r = crate::app(st.clone()).oneshot(req).await.unwrap();
        let code = r.status();
        let tipo = r.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let b = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
        // minijinja escapa "/" como &#x2f; en HTML; para las aserciones se lee como el navegador.
        (code, String::from_utf8_lossy(&b).replace("&#x2f;", "/"), tipo)
    }

    #[tokio::test]
    async fn paginas_en_todas_las_formas() {
        let st = crate::pruebas::estado().await;
        for org in ORGS {
            let (c, html, _) = pedir(&st, "GET", &format!("/o/{org}/conectores"), Value::Null).await;
            assert_eq!(c, StatusCode::OK, "{org}: {html}");
            assert!(html.contains("Dimo") && html.contains("Requiere cuenta del negocio") && html.contains("banxico.org.mx/cep"), "{org}");
            assert!(html.contains("/static/conectores.js"));
            for h in ["referencias", "clabe", "rep", "cep", "costos"] {
                let (c, html, _) = pedir(&st, "GET", &format!("/o/{org}/conectores/h/{h}"), Value::Null).await;
                assert_eq!(c, StatusCode::OK, "{org}/{h}: {html}");
            }
        }
        let (c, _, _) = pedir(&st, "GET", "/o/colegio-aurora/conectores/h/nada", Value::Null).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
        // Para qué sirve, adaptado al giro.
        let (_, html, _) = pedir(&st, "GET", "/o/colegio-aurora/conectores", Value::Null).await;
        assert!(html.contains("Colegiatura al celular del tutor"));
        // El layout SPEI sólo es herramienta si el negocio tiene egresos.
        let (_, html, _) = pedir(&st, "GET", "/o/hospital-valle-alto/conectores", Value::Null).await;
        assert!(html.contains("/o/hospital-valle-alto/egresos"));
    }

    #[tokio::test]
    async fn endpoints_json() {
        let st = crate::pruebas::estado().await;
        let o = "pulso-estudio";
        let (c, b, tipo) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/clabe"), json!({"clabe": "002010077777777771"})).await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert!(tipo.contains("json"));
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["clabe"]["valida"], true);
        assert_eq!(v["clabe"]["banco"], "BANAMEX");
        let (c, b, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/clabe"), json!({})).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        assert_eq!(serde_json::from_str::<Value>(&b).unwrap()["ok"], false);
        let (c, b, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/referencia"), json!({"accion": "generar", "algoritmo": "rf", "id": "539007547034"})).await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert_eq!(serde_json::from_str::<Value>(&b).unwrap()["referencia"], "RF18539007547034");
        let (c, _, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/referencia"), json!({"accion": "generar", "algoritmo": "luhn", "id": "x"})).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        let (c, b, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/costos"), json!({"monto": "1,000"})).await;
        assert_eq!(c, StatusCode::OK);
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(v["monto_c"], 100_000);
        assert_eq!(v["filas"][0]["comision_c"], 0);
        let (c, _, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/costos"), json!({"monto": "-5"})).await;
        assert_eq!(c, StatusCode::BAD_REQUEST);
        let (c, b, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/api/cep"), json!({"fecha": "2026-01-05", "clave": "ABC123", "emisor": "BBVA MEXICO", "receptor": "STP"})).await;
        assert_eq!(c, StatusCode::OK);
        assert_eq!(serde_json::from_str::<Value>(&b).unwrap()["ok"], true, "{b}");
        // Sin CSRF se rechaza.
        let (cookie, _) = crate::pruebas::cookie(&st, "jurado");
        let req = Request::post(format!("/o/{o}/conectores/api/clabe")).header(header::COOKIE, cookie).header(header::CONTENT_TYPE, "application/json").body(Body::from("{}")).unwrap();
        assert_eq!(crate::app(st.clone()).oneshot(req).await.unwrap().status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn me_interesa_fija_arriba() {
        let st = crate::pruebas::estado().await;
        let o = "la-frontera-cocina";
        let (c, b, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/interes/paynet"), Value::Null).await;
        assert_eq!(c, StatusCode::OK, "{b}");
        assert_eq!(serde_json::from_str::<Value>(&b).unwrap()["interes"], true);
        let (_, html, _) = pedir(&st, "GET", &format!("/o/{o}/conectores"), Value::Null).await;
        let primera = html.find("data-id=\"").map(|i| &html[i + 9..i + 15]).unwrap_or("");
        assert_eq!(primera, "paynet", "el marcado va primero");
        let (_, b, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/interes/paynet"), Value::Null).await;
        assert_eq!(serde_json::from_str::<Value>(&b).unwrap()["interes"], false);
        let (c, _, _) = pedir(&st, "POST", &format!("/o/{o}/conectores/interes/no-existe"), Value::Null).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn rep_de_un_pago_codi() {
        let st = crate::pruebas::estado().await;
        let org = "hospital-valle-alto";
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, estado, pagado_en, creado) VALUES ('C9', ?, 'qr', 85000, 1, 'Consulta & \"estudios\"', 'pagado', '2026-12-09 18:30:05', '2026-12-09 18:29:00')")
            .bind(org)
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO pagos (cobro_id, transaction_id, monto_c, fuente, pagado_en, raw) VALUES ('C9', '01JTX000000000000000000001', 1, 'webhook', '2026-12-09 18:30:05', ?)")
            .bind(r#"{"metadata":{"trackingKey":"MBAN01002612090001","bankCode":40012}}"#)
            .execute(&st.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO facturas (org_id, folio, cobro_id, cliente_nombre, cliente_rfc, concepto, monto_c, referencia, emitida) VALUES (?, 'HVA-000777', 'C9', 'Paciente <demo>', 'XAXX010101000', 'Consulta', 85000, 'IDC · 01JTX000000000000000000001', '2026-12-09 18:30:06')")
            .bind(org)
            .execute(&st.db)
            .await
            .unwrap();
        // Aparece en la herramienta (REP y CEP) con su clave de rastreo y banco emisor.
        let (_, html, _) = pedir(&st, "GET", &format!("/o/{org}/conectores/h/rep"), Value::Null).await;
        assert!(html.contains("HVA-000777") && html.contains("/conectores/rep/01JTX000000000000000000001.xml"), "{html}");
        let (_, html, _) = pedir(&st, "GET", &format!("/o/{org}/conectores/h/cep"), Value::Null).await;
        assert!(html.contains("MBAN01002612090001") && html.contains("BBVA MEXICO"));
        // Descarga del XML.
        let (c, xml, tipo) = pedir(&st, "GET", &format!("/o/{org}/conectores/rep/01JTX000000000000000000001.xml"), Value::Null).await;
        assert_eq!(c, StatusCode::OK, "{xml}");
        assert!(tipo.starts_with("application/xml"));
        let els = bien_formado(&xml).unwrap_or_else(|e| panic!("{e}\n{xml}"));
        assert_eq!(attr(&els, "pago20:Pago", "NumOperacion"), "MBAN01002612090001");
        assert_eq!(attr(&els, "pago20:Pago", "Monto"), "0.01");
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "Folio"), "HVA-000777");
        assert_eq!(attr(&els, "pago20:DoctoRelacionado", "ImpSaldoAnt"), "850.00");
        assert_eq!(attr(&els, "cfdi:Receptor", "Nombre"), "Paciente <demo>");
        assert!(xml.contains(MARCA_BORRADOR));
        // De otra organización: no se encuentra.
        let (c, _, _) = pedir(&st, "GET", "/o/colegio-aurora/conectores/rep/01JTX000000000000000000001.xml", Value::Null).await;
        assert_eq!(c, StatusCode::NOT_FOUND);
    }
}
