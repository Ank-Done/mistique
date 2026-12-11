//! Los giros: la "forma" que toma Mistique. Cada giro es una combinación de módulos y un
//! vocabulario propio. Los módulos son los mismos bloques de Rust; el giro sólo decide cuáles
//! se encienden, cómo se llaman y qué pasa cuando llega un pago CoDi.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Modulo {
    pub id: &'static str,
    pub titulo: &'static str,
    pub icono: &'static str,
    /// Ruta relativa a `/o/{org}/`.
    pub ruta: &'static str,
    pub descripcion: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Giro {
    pub id: &'static str,
    pub nombre: &'static str,
    pub icono: &'static str,
    pub color: &'static str,
    pub lema: &'static str,
    /// Cómo se llama a quien paga.
    pub cliente: &'static str,
    pub clientes: &'static str,
    pub personal: &'static str,
    pub modulos: &'static [Modulo],
    /// Qué hace CoDi aquí (texto para el tablero y el video).
    pub codi_aqui: &'static [&'static str],
}

pub const TABLERO: Modulo = Modulo { id: "tablero", titulo: "Tablero", icono: "◎", ruta: "", descripcion: "Ingresos en vivo y bitácora" };
pub const CAJA: Modulo = Modulo { id: "caja", titulo: "Caja CoDi", icono: "⌁", ruta: "caja", descripcion: "Cobra con QR, notificación al celular o enlace" };
pub const FACTURAS: Modulo = Modulo { id: "facturas", titulo: "Comprobantes", icono: "▤", ruta: "facturas", descripcion: "Comprobantes CFDI-ready automáticos" };
pub const CLIENTES: Modulo = Modulo { id: "clientes", titulo: "Directorio", icono: "☺", ruta: "clientes", descripcion: "Personas a quienes cobras" };
pub const AGENDA_CITAS: Modulo = Modulo { id: "agenda", titulo: "Agenda de citas", icono: "◷", ruta: "agenda", descripcion: "Citas que se confirman solas al pagar" };
pub const AGENDA_CLASES: Modulo = Modulo { id: "agenda", titulo: "Clases individuales", icono: "◷", ruta: "agenda", descripcion: "Clases que se reservan al pagar" };
pub const AGENDA_GYM: Modulo = Modulo { id: "agenda", titulo: "Clases y entrenamientos", icono: "◷", ruta: "agenda", descripcion: "Reserva de lugar pagada por CoDi" };
pub const COLEGIATURAS: Modulo = Modulo { id: "cargos", titulo: "Colegiaturas", icono: "✎", ruta: "cargos", descripcion: "Cobro masivo mensual con becas y recargos" };
pub const MEMBRESIAS: Modulo = Modulo { id: "cargos", titulo: "Membresías", icono: "✎", ruta: "cargos", descripcion: "Mensualidades con aviso al celular" };
pub const CUENTAS_HOSP: Modulo = Modulo { id: "cargos", titulo: "Cuentas de pacientes", icono: "✎", ruta: "cargos", descripcion: "Hospitalización, estudios y abonos" };
pub const EGRESOS_HOSP: Modulo = Modulo { id: "egresos", titulo: "Nómina y pagos", icono: "⇄", ruta: "egresos", descripcion: "Salarios, transferencias y servicios externos" };
pub const EGRESOS_ESC: Modulo = Modulo { id: "egresos", titulo: "Nómina docente", icono: "⇄", ruta: "egresos", descripcion: "Pagos a maestros y proveedores" };
pub const EGRESOS_GEN: Modulo = Modulo { id: "egresos", titulo: "Gastos", icono: "⇄", ruta: "egresos", descripcion: "Proveedores y nómina" };
pub const MESAS: Modulo = Modulo { id: "mesas", titulo: "Mesas y comandas", icono: "▦", ruta: "mesas", descripcion: "Cada mesa cobra con su propio QR CoDi" };
pub const INVENTARIO: Modulo = Modulo { id: "inventario", titulo: "Inventario", icono: "▣", ruta: "inventario", descripcion: "Insumos que se descuentan por receta" };

pub const GIROS: &[Giro] = &[
    Giro {
        id: "hospital",
        nombre: "Hospital / Clínica",
        icono: "✚",
        color: "#22C3A6",
        lema: "Citas que se confirman solas, cuentas claras y nómina en orden.",
        cliente: "paciente",
        clientes: "Pacientes",
        personal: "Personal médico",
        modulos: &[TABLERO, AGENDA_CITAS, CAJA, CUENTAS_HOSP, EGRESOS_HOSP, CLIENTES, FACTURAS],
        codi_aqui: &[
            "Anticipo de cita por notificación CoDi: la cita se confirma al instante.",
            "QR en recepción para consultas, estudios y farmacia interna de insumos.",
            "Abonos a cuentas de hospitalización desde el celular del familiar.",
        ],
    },
    Giro {
        id: "escuela",
        nombre: "Escuela / Academia",
        icono: "✎",
        color: "#F5B43C",
        lema: "Colegiaturas sin filas, clases individuales que se pagan al reservar.",
        cliente: "alumno",
        clientes: "Alumnos",
        personal: "Docentes",
        modulos: &[TABLERO, COLEGIATURAS, AGENDA_CLASES, CAJA, EGRESOS_ESC, CLIENTES, FACTURAS],
        codi_aqui: &[
            "Cobro masivo de colegiaturas: una notificación CoDi al celular de cada tutor.",
            "Becas y recargos aplicados antes de cobrar; la referencia CoDi concilia sola.",
            "Clases individuales: el lugar se aparta cuando entra el pago.",
        ],
    },
    Giro {
        id: "restaurante",
        nombre: "Restaurante / Cafetería",
        icono: "♨",
        color: "#FF6B5A",
        lema: "Cada mesa cobra con su QR CoDi; el inventario se descuenta solo.",
        cliente: "comensal",
        clientes: "Comensales",
        personal: "Equipo",
        modulos: &[TABLERO, MESAS, INVENTARIO, CAJA, EGRESOS_GEN, FACTURAS],
        codi_aqui: &[
            "La cuenta de la mesa se vuelve un QR CoDi con propina incluida.",
            "Al pagar, la mesa se libera y se emite el comprobante.",
            "Cada platillo descuenta sus insumos por receta; alertas de stock bajo.",
        ],
    },
    Giro {
        id: "gimnasio",
        nombre: "Gimnasio / Estudio",
        icono: "◆",
        color: "#7C5CFF",
        lema: "Membresías que se cobran solas y clases con cupo pagado.",
        cliente: "socio",
        clientes: "Socios",
        personal: "Entrenadores",
        modulos: &[TABLERO, MEMBRESIAS, AGENDA_GYM, CAJA, CLIENTES, FACTURAS],
        codi_aqui: &[
            "Mensualidad por notificación CoDi el día de corte.",
            "Clases con cupo: el lugar se reserva al pagar.",
            "QR en recepción para visitas y productos.",
        ],
    },
    Giro {
        id: "servicios",
        nombre: "Servicios / Comercio",
        icono: "✦",
        color: "#38BDF8",
        lema: "Cobra en mostrador o a distancia y factura en segundos.",
        cliente: "cliente",
        clientes: "Clientes",
        personal: "Equipo",
        modulos: &[TABLERO, CAJA, CLIENTES, FACTURAS, EGRESOS_GEN],
        codi_aqui: &[
            "QR CoDi en mostrador sin comisión por transacción.",
            "Enlace de pago para WhatsApp o correo.",
            "Comprobante automático al recibir el pago.",
        ],
    },
];

pub fn giro(id: &str) -> &'static Giro {
    GIROS.iter().find(|g| g.id == id).unwrap_or(&GIROS[GIROS.len() - 1])
}

impl Giro {
    pub fn tiene(&self, modulo: &str) -> bool {
        self.modulos.iter().any(|m| m.id == modulo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cada_giro_tiene_tablero_caja_y_comprobantes() {
        for g in GIROS {
            assert!(g.tiene("tablero") && g.tiene("caja") && g.tiene("facturas"), "{}", g.id);
        }
        assert!(giro("restaurante").tiene("inventario"));
        assert!(!giro("escuela").tiene("inventario"));
        assert!(giro("hospital").tiene("egresos"));
        assert_eq!(giro("desconocido").id, "servicios");
    }
}
