//! # mistique-facturacion
//!
//! **Componente pre-existente (declarado en la postulación).** Estas piezas vienen del motor de
//! facturación de Ankin Cloud (`ankin-core::pdf`, `ankin-finance::{words, fees}`), escrito antes
//! del Hackatón México 2026 y adaptado aquí a Mistique:
//!
//! - [`pdf`]: lienzo PDF estilo reportlab y comprobante de pago *CFDI-ready* (ahora con importe con
//!   letra y referencia CoDi).
//! - [`letra`]: *cantidad con letra* para comprobantes mexicanos (`MIL QUINIENTOS PESOS 50/100 M.N.`).
//! - [`comisiones`]: estimación de comisiones de tarjeta, para mostrar el ahorro de cobrar con CoDi.
//! - [`dinero`]: formato de montos.
//!
//! Lo construido durante el hackatón (integración pey/CoDi, módulos por giro, agenda, inventario,
//! colegiaturas, voz del narrador) vive en el crate `mistique`.

pub mod comisiones;
pub mod dinero;
pub mod letra;
pub mod pdf;

pub use letra::amount_es as importe_con_letra;
pub use pdf::{InvoiceDoc, PdfAssets, invoice_pdf};
