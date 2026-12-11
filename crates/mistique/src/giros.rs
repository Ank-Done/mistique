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

pub const MAPA: Modulo = Modulo { id: "mapa", titulo: "Mapa de solicitudes", icono: "⌖", ruta: "mapa", descripcion: "Pedidos, visitas y servicios a domicilio en el mapa, cada uno con su cobro CoDi" };
pub const CONECTORES: Modulo = Modulo { id: "conectores", titulo: "Conectores de pago", icono: "⧉", ruta: "conectores", descripcion: "Otros rieles y herramientas de cobro: SPEI, DiMo, referencias bancarias, CFDI y más" };
pub const AGENDA_GEN: Modulo = Modulo { id: "agenda", titulo: "Agenda", icono: "◷", ruta: "agenda", descripcion: "Citas y reservas que se confirman al pagar" };
pub const CARGOS_GEN: Modulo = Modulo { id: "cargos", titulo: "Cuentas por cobrar", icono: "✎", ruta: "cargos", descripcion: "Mensualidades, cuentas y cobro masivo al celular" };
pub const CLIENTES_GEN: Modulo = CLIENTES;

/// Catálogo completo de plugins, con su categoría. Orden = orden del menú.
pub const CATALOGO: &[(Modulo, &str)] = &[
    (TABLERO, "Base"),
    (MAPA, "Operación"),
    (AGENDA_GEN, "Operación"),
    (MESAS, "Operación"),
    (INVENTARIO, "Operación"),
    (CARGOS_GEN, "Cobranza"),
    (CAJA, "Base"),
    (EGRESOS_GEN, "Finanzas"),
    (CONECTORES, "Pagos"),
    (CLIENTES_GEN, "Clientes"),
    (FACTURAS, "Base"),
];

/// Plugins que todo Mistique trae (no se pueden quitar).
pub const BASE: &[&str] = &["tablero", "caja", "facturas"];

pub fn plugin(id: &str) -> Option<&'static Modulo> {
    CATALOGO.iter().map(|(m, _)| m).find(|m| m.id == id)
}

/// Módulos efectivos de un negocio: los del giro (con su vocabulario) o la combinación elegida
/// en el asistente. Siempre incluye la base y los conectores.
pub fn modulos_de(giro: &Giro, plugins: &str) -> Vec<Modulo> {
    let elegidos: Vec<&str> = plugins.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut ids: Vec<&str> = if elegidos.is_empty() { giro.modulos.iter().map(|m| m.id).collect() } else { elegidos };
    for b in BASE.iter().chain(["conectores"].iter()) {
        if !ids.contains(b) {
            ids.push(b);
        }
    }
    let mut out: Vec<Modulo> = vec![];
    // Orden: el del giro para sus módulos; después, el del catálogo.
    let orden = |id: &str| -> usize {
        giro.modulos.iter().position(|m| m.id == id).unwrap_or_else(|| 100 + CATALOGO.iter().position(|(m, _)| m.id == id).unwrap_or(99))
    };
    ids.sort_by_key(|id| if *id == "tablero" { 0 } else { orden(id) + 1 });
    ids.dedup();
    for id in ids {
        if let Some(m) = giro.modulos.iter().find(|m| m.id == id).or_else(|| plugin(id)) {
            out.push(*m);
        }
    }
    out
}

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
        // Plugins a la medida: un consultorio con mapa de visitas a domicilio y sin nómina.
        let m = modulos_de(giro("hospital"), "agenda,mapa,cargos");
        let ids: Vec<&str> = m.iter().map(|m| m.id).collect();
        assert_eq!(ids[0], "tablero");
        assert!(ids.contains(&"mapa") && ids.contains(&"caja") && ids.contains(&"facturas") && ids.contains(&"conectores"));
        assert!(!ids.contains(&"egresos"));
        assert_eq!(m.iter().find(|m| m.id == "agenda").unwrap().titulo, "Agenda de citas", "conserva el vocabulario del giro");
        assert!(modulos_de(giro("restaurante"), "").iter().any(|m| m.id == "inventario"));
    }
}
