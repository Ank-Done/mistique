//! Motor de cobros CoDi: crea cobros en pey, registra pagos (webhook o conciliación) y dispara
//! la reacción del giro (confirmar cita, saldar colegiatura, cerrar mesa…) y el comprobante.

use anyhow::{Context, bail};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::pey::{NuevoCobro, PeyError};
use crate::state::AppState;
use crate::util::{self, pesos};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Cobro {
    pub id: String,
    pub org_id: String,
    pub canal: String,
    pub monto_c: i64,
    pub monto_cobrado_c: i64,
    pub concepto: String,
    pub num_ref: String,
    pub telefono: String,
    pub cliente_id: Option<i64>,
    pub pey_id: String,
    pub codi_folio: String,
    pub qr_string: String,
    pub link_url: String,
    pub estado: String,
    pub origen_tipo: String,
    pub origen_id: Option<i64>,
    pub expira_seg: i64,
    pub error: String,
    pub pagado_en: Option<String>,
    pub creado: String,
    /// `codi` (pey) | `spei_directo` (modo temporal: transferencia SPEI a la CLABE configurada).
    pub metodo: String,
    /// SPEI directo: clave de rastreo capturada en caja o tomada del CEP.
    pub spei_rastreo: String,
    /// SPEI directo: `verificado` si Banxico entregó el CEP de la transferencia.
    pub spei_cep: String,
}

/// Datos para crear un cobro. `canal`: `qr` | `pn` | `link`.
#[derive(Debug, Clone, Default)]
pub struct CobroNuevo {
    pub org_id: String,
    pub canal: String,
    pub monto_c: i64,
    pub concepto: String,
    pub telefono: String,
    pub cliente_id: Option<i64>,
    /// caja | cita | cargo | comanda | multipago
    pub origen_tipo: String,
    pub origen_id: Option<i64>,
    /// 0 = sin expiración (sólo QR); mínimo 360.
    pub expira_seg: i64,
    /// Llave de límite de uso (sesión).
    pub quien: String,
}

/// Pago reportado por pey (webhook o conciliación).
#[derive(Debug, Clone)]
pub struct PagoRecibido {
    /// IDC (qr) · transactionId (pn) · paymentLinkId (link).
    pub pey_id: String,
    pub transaction_id: String,
    pub monto_c: i64,
    pub pagado_unix: Option<i64>,
    pub canal: &'static str,
    pub raw: Value,
}

#[derive(Debug, Clone, FromRow)]
pub struct OrgCobro {
    pub nombre: String,
    pub pey_bank_account_id: String,
    pub pey_bank_status: String,
}

pub async fn obtener(st: &AppState, id: &str) -> anyhow::Result<Option<Cobro>> {
    Ok(sqlx::query_as::<_, Cobro>("SELECT * FROM cobros WHERE id = ?").bind(id).fetch_optional(&st.db).await?)
}

/// Error mostrado al usuario (en español, sin detalles internos).
#[derive(Debug)]
pub struct ErrorCobro(pub String);
impl std::fmt::Display for ErrorCobro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ErrorCobro {}

fn amable(e: &PeyError) -> String {
    match e {
        PeyError::SinLlave => "El servidor no tiene configurada la llave de pey.".into(),
        PeyError::Red(_) => "No hubo respuesta de pey. Intenta de nuevo en unos segundos.".into(),
        PeyError::Api { status: 429, .. } => "pey alcanzó el límite de llamadas del periodo. Espera un momento.".into(),
        PeyError::Api { tipo, mensaje, .. } => format!("pey rechazó el cobro ({tipo}): {mensaje}"),
    }
}

/// Crea el cobro en pey y lo guarda. Aplica los límites de uso.
pub async fn crear(st: &AppState, n: CobroNuevo) -> anyhow::Result<Cobro> {
    let org: OrgCobro = sqlx::query_as("SELECT nombre, pey_bank_account_id, pey_bank_status FROM orgs WHERE id = ?")
        .bind(&n.org_id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| ErrorCobro("Organización desconocida".into()))?;
    if !matches!(n.canal.as_str(), "qr" | "pn" | "link") {
        bail!(ErrorCobro("Canal de cobro inválido".into()));
    }
    if n.monto_c < 0 || n.monto_c > 100_000_000 {
        bail!(ErrorCobro("Monto fuera de rango (máximo $1,000,000)".into()));
    }
    if n.monto_c == 0 && n.canal != "qr" {
        bail!(ErrorCobro("Sólo el QR admite monto libre".into()));
    }
    let telefono = if n.canal == "pn" {
        util::telefono_mx(&n.telefono).ok_or_else(|| ErrorCobro("El celular debe tener 10 dígitos".into()))?
    } else {
        String::new()
    };
    if !st.permitir(&format!("cobros:{}", n.quien), st.cfg.limite_cobros_hora, 3600) {
        bail!(ErrorCobro("Límite de cobros por hora alcanzado en esta sesión (protección contra abuso).".into()));
    }
    if !st.permitir("cobros:global", 600, 86_400) {
        bail!(ErrorCobro("Se alcanzó el límite diario de cobros.".into()));
    }
    if n.canal == "pn" && !st.permitir("pn:global", st.cfg.limite_pn_dia, 86_400) {
        bail!(ErrorCobro("Se alcanzó el límite diario de notificaciones CoDi.".into()));
    }

    let monto_cobrado_c = n.monto_c;
    let id = ulid::Ulid::new().to_string();
    let seq: i64 = sqlx::query_scalar("SELECT COUNT(*) + 1 FROM cobros").fetch_one(&st.db).await?;
    let mut num_ref = (seq % 10_000_000).to_string();
    let bank = (org.pey_bank_status == "ACTIVE").then_some(org.pey_bank_account_id.as_str());
    let metadata = json!({ "mistique_cobro": id, "org": n.org_id, "origen": n.origen_tipo });
    let concepto = if n.concepto.trim().is_empty() { org.nombre.clone() } else { n.concepto.trim().to_string() };
    let pc = NuevoCobro {
        monto: util::centavos_a_f64(monto_cobrado_c),
        concepto: &concepto,
        num_ref: &num_ref,
        expiracion_seg: if n.expira_seg > 0 { n.expira_seg.max(360) } else { 0 },
        bank_account_id: bank,
        metadata: metadata.clone(),
    };

    let (mut pey_id, mut codi_folio, mut qr_string, mut link_url) = (String::new(), String::new(), String::new(), String::new());
    let res = match n.canal.as_str() {
        "qr" => st.pey.crear_qr(&pc).await.map(|r| {
            pey_id = r.id;
            qr_string = r.qr_string;
        }),
        "pn" => st.pey.crear_pn(&pc, &telefono).await.map(|r| {
            pey_id = r.transaction_id;
            codi_folio = r.codi_id;
        }),
        _ => {
            let ok = format!("{}/pagado/{}", st.cfg.public_url, id);
            let back = format!("{}/o/{}", st.cfg.public_url, n.org_id);
            st.pey.crear_link(pc.monto, &id, &ok, &back, metadata).await.map(|r| {
                pey_id = r.id;
                link_url = r.url;
            })
        }
    };
    // Modo temporal «SPEI directo»: si pey no tiene CoDi habilitado (o no hay llave), el cobro no
    // falla: queda pendiente y se paga por transferencia a la CLABE configurada, con una referencia
    // de 7 dígitos propia. Si pey funciona, este bloque no hace nada.
    let mut metodo = "codi";
    let res = match res {
        Err(e) if n.monto_c > 0 && st.cfg.spei_directo.is_some() && crate::spei::pey_sin_codi(&e) => {
            tracing::warn!("cobro {id}: pey sin CoDi ({e}); queda por transferencia SPEI directa");
            metodo = crate::spei::METODO;
            num_ref = crate::spei::referencia(&st.db).await?;
            Ok(())
        }
        r => r,
    };
    let (estado, error) = match &res {
        Ok(()) => ("pendiente", String::new()),
        Err(e) => {
            tracing::warn!("cobro {id}: {e}");
            ("error", amable(e))
        }
    };
    sqlx::query(
        "INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, num_ref, telefono, cliente_id, pey_id, codi_folio, qr_string, link_url, estado, origen_tipo, origen_id, expira_seg, error, creado, metodo)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&n.org_id)
    .bind(&n.canal)
    .bind(n.monto_c)
    .bind(monto_cobrado_c)
    .bind(&concepto)
    .bind(&num_ref)
    .bind(&telefono)
    .bind(n.cliente_id)
    .bind(&pey_id)
    .bind(&codi_folio)
    .bind(&qr_string)
    .bind(&link_url)
    .bind(estado)
    .bind(if n.origen_tipo.is_empty() { "caja" } else { n.origen_tipo.as_str() })
    .bind(n.origen_id)
    .bind(n.expira_seg)
    .bind(&error)
    .bind(util::ahora_iso())
    .bind(metodo)
    .execute(&st.db)
    .await?;
    if let Err(e) = res {
        bail!(ErrorCobro(amable(&e)));
    }
    if metodo == crate::spei::METODO {
        let m = format!("Cobro por transferencia SPEI (temporal) creado: {} · {} · ref. {}", pesos(n.monto_c), concepto, num_ref);
        st.bitacora(&n.org_id, "cobro", &m, Some(&id), Some(n.monto_c)).await;
        return obtener(st, &id).await?.context("cobro recién creado");
    }
    let canal = match n.canal.as_str() {
        "qr" => "QR CoDi",
        "pn" => "notificación CoDi al celular",
        _ => "enlace de pago",
    };
    st.bitacora(&n.org_id, "cobro", &format!("Cobro por {} creado: {} · {}", canal, pesos(n.monto_c), concepto), Some(&id), Some(n.monto_c))
        .await;
    obtener(st, &id).await?.context("cobro recién creado")
}

/// Registra un pago (idempotente por `transaction_id`) y ejecuta la reacción del giro.
/// Devuelve `true` si el pago era nuevo.
pub async fn registrar_pago(st: &AppState, p: PagoRecibido, fuente: &str) -> anyhow::Result<bool> {
    if p.transaction_id.is_empty() {
        return Ok(false);
    }
    let mut cobro = sqlx::query_as::<_, Cobro>("SELECT * FROM cobros WHERE pey_id = ? AND canal = ? ORDER BY creado DESC LIMIT 1")
        .bind(&p.pey_id)
        .bind(p.canal)
        .fetch_optional(&st.db)
        .await?;
    if cobro.is_none() {
        // Respaldo: metadata.mistique_cobro.
        if let Some(mid) = p.raw.get("metadata").and_then(|m| m.get("mistique_cobro")).and_then(Value::as_str) {
            cobro = obtener(st, mid).await?;
        }
    }
    let Some(cobro) = cobro else {
        tracing::warn!("pago {} sin cobro conocido (pey_id {})", p.transaction_id, p.pey_id);
        return Ok(false);
    };
    let pagado_en = p.pagado_unix.map(util::unix_a_iso).unwrap_or_else(util::ahora_iso);
    let monto = if p.monto_c > 0 { p.monto_c } else { cobro.monto_cobrado_c };
    let nuevo = sqlx::query("INSERT OR IGNORE INTO pagos (cobro_id, transaction_id, monto_c, fuente, pagado_en, raw) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(&cobro.id)
        .bind(&p.transaction_id)
        .bind(monto)
        .bind(fuente)
        .bind(&pagado_en)
        .bind(p.raw.to_string())
        .execute(&st.db)
        .await?
        .rows_affected()
        == 1;
    if !nuevo {
        return Ok(false);
    }
    let primera_vez = cobro.estado != "pagado";
    sqlx::query("UPDATE cobros SET estado = 'pagado', pagado_en = COALESCE(pagado_en, ?), error = '' WHERE id = ?")
        .bind(&pagado_en)
        .bind(&cobro.id)
        .execute(&st.db)
        .await?;
    let via = match fuente {
        "webhook" => "webhook firmado",
        "spei_cep" => "verificada con CEP de Banxico",
        "spei_manual" => "confirmada en caja",
        _ => "conciliación con pey",
    };
    let que = if cobro.metodo == crate::spei::METODO { "Transferencia SPEI recibida" } else { "Pago CoDi recibido" };
    st.bitacora(
        &cobro.org_id,
        "pago",
        &format!("💸 {que}: {} · {} ({via})", pesos(monto), cobro.concepto),
        Some(&cobro.id),
        Some(monto),
    )
    .await;
    if primera_vez || cobro.origen_tipo == "multipago" {
        reaccionar(st, &cobro).await?;
        crate::facturas::emitir_por_cobro(st, &cobro, &p.transaction_id).await?;
    }
    Ok(true)
}

/// Confirma en caja un cobro del modo temporal «SPEI directo» («Recibí la transferencia»). Pasa por
/// `registrar_pago`, así que dispara lo mismo que un webhook de pey: reacción del giro, comprobante
/// y evento en vivo. La fuente del pago queda como `spei_manual` o `spei_cep` (verificado en Banxico).
pub async fn confirmar_spei(st: &AppState, c: &Cobro, rastreo: &str, cep_verificado: bool) -> anyhow::Result<bool> {
    if c.metodo != crate::spei::METODO {
        bail!(ErrorCobro("Este cobro no es por transferencia SPEI".into()));
    }
    if c.estado != "pendiente" {
        bail!(ErrorCobro("Este cobro ya no está pendiente".into()));
    }
    // Una transferencia (clave de rastreo) sólo puede saldar un cobro.
    let transaction_id = if rastreo.is_empty() { format!("SPEI-{}", c.id) } else { format!("SPEI-{rastreo}") };
    let usada: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pagos WHERE transaction_id = ?").bind(&transaction_id).fetch_one(&st.db).await?;
    if usada > 0 {
        bail!(ErrorCobro("Esa clave de rastreo ya está registrada en otro pago".into()));
    }
    sqlx::query("UPDATE cobros SET spei_rastreo = ?, spei_cep = ? WHERE id = ?")
        .bind(rastreo)
        .bind(if cep_verificado { "verificado" } else { "" })
        .bind(&c.id)
        .execute(&st.db)
        .await?;
    let raw = json!({
        "metadata": { "mistique_cobro": c.id },
        "metodo": crate::spei::METODO,
        "referencia": c.num_ref,
        "claveRastreo": rastreo,
        "cep": if cep_verificado { "verificado" } else { "sin verificar" },
    });
    let p = PagoRecibido { pey_id: format!("spei:{}", c.id), transaction_id, monto_c: c.monto_cobrado_c, pagado_unix: None, canal: "spei", raw };
    registrar_pago(st, p, if cep_verificado { "spei_cep" } else { "spei_manual" }).await
}

/// La "forma" de Mistique: qué pasa en el negocio cuando entra el dinero.
async fn reaccionar(st: &AppState, c: &Cobro) -> anyhow::Result<()> {
    let Some(oid) = c.origen_id else { return Ok(()) };
    match c.origen_tipo.as_str() {
        "cita" => {
            sqlx::query("UPDATE citas SET estado = 'confirmada', cobro_id = ? WHERE id = ? AND org_id = ? AND estado = 'por_pagar'")
                .bind(&c.id)
                .bind(oid)
                .bind(&c.org_id)
                .execute(&st.db)
                .await?;
            let info: Option<(String, String)> = sqlx::query_as(
                "SELECT cl.nombre, ci.inicio FROM citas ci JOIN clientes cl ON cl.id = ci.cliente_id WHERE ci.id = ?",
            )
            .bind(oid)
            .fetch_optional(&st.db)
            .await?;
            if let Some((nombre, inicio)) = info {
                st.bitacora(&c.org_id, "agenda", &format!("📅 Cita de {nombre} ({}) confirmada automáticamente al pagar", inicio.replace('T', " ")), Some(&c.id), None)
                    .await;
            }
        }
        "cargo" => {
            sqlx::query("UPDATE cargos SET estado = 'pagado', cobro_id = ? WHERE id = ? AND org_id = ?")
                .bind(&c.id)
                .bind(oid)
                .bind(&c.org_id)
                .execute(&st.db)
                .await?;
            st.bitacora(&c.org_id, "cargo", &format!("✅ Cuenta saldada: {}", c.concepto), Some(&c.id), None).await;
        }
        "comanda" => {
            sqlx::query("UPDATE comandas SET estado = 'pagada', cobro_id = ?, cerrada = ? WHERE id = ? AND org_id = ?")
                .bind(&c.id)
                .bind(util::ahora_iso())
                .bind(oid)
                .bind(&c.org_id)
                .execute(&st.db)
                .await?;
            st.bitacora(&c.org_id, "mesa", &format!("🍽️ Cuenta pagada y mesa liberada: {}", c.concepto), Some(&c.id), None).await;
        }
        "solicitud" => {
            sqlx::query("UPDATE solicitudes SET pagada = 1, cobro_id = ? WHERE id = ? AND org_id = ?")
                .bind(&c.id)
                .bind(oid)
                .bind(&c.org_id)
                .execute(&st.db)
                .await?;
            st.bitacora(&c.org_id, "mapa", &format!("📍 Solicitud pagada por CoDi: {}", c.concepto), Some(&c.id), None).await;
        }
        _ => {}
    }
    Ok(())
}

/// Conciliación activa: pregunta a pey por los cobros pendientes (respaldo del webhook).
pub async fn conciliar_cobro(st: &AppState, c: &Cobro) -> anyhow::Result<usize> {
    if c.pey_id.is_empty() || c.estado == "error" {
        return Ok(0);
    }
    let mut pagos = vec![];
    match c.canal.as_str() {
        "qr" => {
            let pag = st.pey.transacciones_qr(&c.pey_id).await?;
            for t in pag.items.into_iter().filter(|t| t.status == "PAID") {
                pagos.push(PagoRecibido {
                    pey_id: c.pey_id.clone(),
                    monto_c: (t.amount * 100.0).round() as i64,
                    pagado_unix: t.date_paid.as_ref().and_then(Value::as_i64),
                    transaction_id: t.id.clone(),
                    canal: "qr",
                    raw: serde_json::to_value(&t).unwrap_or_default(),
                });
            }
        }
        "pn" => {
            let t = st.pey.transaccion(&c.pey_id).await?;
            if t.status == "PAID" {
                pagos.push(PagoRecibido {
                    pey_id: c.pey_id.clone(),
                    monto_c: (t.amount * 100.0).round() as i64,
                    pagado_unix: t.date_paid.as_ref().and_then(Value::as_i64),
                    transaction_id: t.id.clone(),
                    canal: "pn",
                    raw: serde_json::to_value(&t).unwrap_or_default(),
                });
            }
        }
        _ => {
            let l = st.pey.link(&c.pey_id).await?;
            pagos = pagos_de_link(&c.pey_id, l.transactions);
        }
    }
    let mut n = 0;
    for p in pagos {
        if registrar_pago(st, p, "conciliacion").await? {
            n += 1;
        }
    }
    Ok(n)
}

/// Pagos de un enlace de pago. En `GET /payment-link/{id}`, `transactions` sólo trae transacciones ya
/// pagadas y sin campo `status` (docs.pey.mx); se descartan las que no traen id o monto, y una con
/// `status` explícito distinto de `PAID` (por si pey lo agrega).
fn pagos_de_link(pey_id: &str, transacciones: Vec<Value>) -> Vec<PagoRecibido> {
    transacciones
        .into_iter()
        .filter(|t| t.get("status").and_then(Value::as_str).is_none_or(|e| e == "PAID"))
        .filter(|t| t.get("transactionId").and_then(Value::as_str).is_some_and(|i| !i.is_empty()))
        .filter(|t| t.get("amount").and_then(Value::as_f64).is_some_and(|a| a > 0.0))
        .map(|t| PagoRecibido {
            pey_id: pey_id.to_string(),
            monto_c: t.get("amount").and_then(Value::as_f64).map(|a| (a * 100.0).round() as i64).unwrap_or(0),
            pagado_unix: t.get("datePaid").and_then(Value::as_i64),
            transaction_id: t.get("transactionId").and_then(Value::as_str).unwrap_or_default().to_string(),
            canal: "link",
            raw: t,
        })
        .collect()
}

/// Margen tras la vigencia del cobro antes de darlo por vencido: un pago autorizado en el último
/// segundo todavía puede estar en camino a pey.
const GRACIA_VENCE_SEG: i64 = 60;

/// ¿Ya terminó la vigencia del cobro (más la gracia)? Sólo aplica a cobros CoDi pendientes creados
/// en pey con vigencia (`expira_seg > 0`, QR o notificación): un cobro sin vigencia sigue pendiente.
/// `creado` y `ahora` son hora local de CDMX (`util::ahora_iso`); pey recibe mínimo 360 s (ver `crear`).
pub fn vigencia_agotada(c: &Cobro, ahora: &str) -> bool {
    if c.estado != "pendiente" || c.expira_seg <= 0 || c.metodo != "codi" || c.pey_id.is_empty() || !matches!(c.canal.as_str(), "qr" | "pn") {
        return false;
    }
    const F: &str = "%Y-%m-%d %H:%M:%S";
    match (chrono::NaiveDateTime::parse_from_str(&c.creado, F), chrono::NaiveDateTime::parse_from_str(ahora, F)) {
        (Ok(creado), Ok(ahora)) => ahora >= creado + chrono::Duration::seconds(c.expira_seg.max(360) + GRACIA_VENCE_SEG),
        _ => false,
    }
}

/// Cierra como `vencido` un cobro que sigue pendiente. Devuelve `false` si ya no lo estaba (p. ej.
/// el webhook del pago llegó entre tanto). Publica el evento en vivo del cobro.
async fn marcar_vencido(st: &AppState, c: &Cobro) -> anyhow::Result<bool> {
    let cambio = sqlx::query("UPDATE cobros SET estado = 'vencido' WHERE id = ? AND estado = 'pendiente'").bind(&c.id).execute(&st.db).await?.rows_affected() == 1;
    if cambio {
        let monto = if c.monto_c > 0 { pesos(c.monto_c) } else { "monto libre".to_string() };
        st.bitacora(&c.org_id, "cobro", &format!("⌛ Cobro CoDi vencido sin pago: {monto} · {}", c.concepto), Some(&c.id), None).await;
    }
    Ok(cambio)
}

/// Concilia el cobro con pey y, si su vigencia ya terminó y pey respondió sin ningún pago, lo cierra
/// como `vencido`. Si pey no responde (error o sin llave) el cobro queda pendiente y se reintenta.
/// pey no informa si quien paga rechazó el cobro: sólo se sabe que venció sin pago. Un pago tardío
/// se registra igual (`registrar_pago` lo pasa a `pagado`). Devuelve `(pagos nuevos, venció)`.
pub async fn conciliar_y_vencer(st: &AppState, c: &Cobro) -> anyhow::Result<(usize, bool)> {
    let nuevos = conciliar_cobro(st, c).await?;
    let vencio = nuevos == 0 && vigencia_agotada(c, &util::ahora_iso()) && marcar_vencido(st, c).await?;
    Ok((nuevos, vencio))
}

/// Cobros que toca conciliar en esta vuelta. Recientes (< 20 min): cada vuelta. `completa`: los de
/// las últimas 24 h más un lote acotado de cobros con vigencia que quedaron pendientes desde antes
/// (fuera de esa ventana), para cerrarlos como vencidos.
async fn por_conciliar(st: &AppState, completa: bool) -> Vec<Cobro> {
    let ahora = util::ahora_iso();
    let q = if completa {
        "SELECT * FROM cobros WHERE estado = 'pendiente' AND creado >= datetime(?, '-1 day') ORDER BY creado DESC LIMIT 40"
    } else {
        "SELECT * FROM cobros WHERE estado = 'pendiente' AND creado >= datetime(?, '-20 minutes') ORDER BY creado DESC LIMIT 15"
    };
    let mut cobros = sqlx::query_as::<_, Cobro>(q).bind(&ahora).fetch_all(&st.db).await.unwrap_or_default();
    if completa {
        // Orden aleatorio: si pey falla con algunos, no bloquean al resto en las vueltas siguientes.
        let rezago = "SELECT * FROM cobros WHERE estado = 'pendiente' AND expira_seg > 0 AND metodo = 'codi' AND pey_id != ''
             AND creado < datetime(?, '-1 day') ORDER BY RANDOM() LIMIT 10";
        cobros.extend(sqlx::query_as::<_, Cobro>(rezago).bind(&ahora).fetch_all(&st.db).await.unwrap_or_default());
    }
    cobros
}

/// Tarea de fondo: concilia cobros pendientes (más frecuente para los recientes) y cierra como
/// `vencido` los que agotaron su vigencia sin pago.
pub async fn conciliador(st: AppState) {
    let mut vuelta: u64 = 0;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(8)).await;
        vuelta += 1;
        if !st.pey.configurado() {
            continue;
        }
        // Recientes: cada vuelta. Hasta 24 h y rezago: cada ~2 min.
        for c in por_conciliar(&st, vuelta.is_multiple_of(15)).await {
            if let Err(e) = conciliar_y_vencer(&st, &c).await {
                tracing::debug!("conciliación {}: {e:#}", c.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;

    #[tokio::test]
    async fn pago_por_webhook_confirma_cita_y_emite_factura() {
        let st = crate::pruebas::estado().await;
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, origen_tipo, origen_id, creado) VALUES ('C1', 'hospital-valle-alto', 'qr', 85000, 1, 'Consulta', 'IDC1', 'cita', 1, '2026-12-10 10:00:00')")
            .execute(&st.db).await.unwrap();
        sqlx::query("UPDATE citas SET estado = 'por_pagar' WHERE id = 1").execute(&st.db).await.unwrap();
        let p = PagoRecibido { pey_id: "IDC1".into(), transaction_id: "T1".into(), monto_c: 1, pagado_unix: Some(1_790_000_000), canal: "qr", raw: Value::Null };
        assert!(registrar_pago(&st, p.clone(), "webhook").await.unwrap());
        // Idempotente.
        assert!(!registrar_pago(&st, p, "webhook").await.unwrap());
        let estado: String = sqlx::query_scalar("SELECT estado FROM citas WHERE id = 1").fetch_one(&st.db).await.unwrap();
        assert_eq!(estado, "confirmada");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM facturas WHERE cobro_id = 'C1'").fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 1);
        let _: &AppState = &st;
    }

    #[test]
    fn enlace_cuenta_las_transacciones_pagadas() {
        // Forma real de pey: transacciones pagadas, sin `status`.
        let ts = vec![
            json!({ "transactionId": "TB", "paymentMethod": "CODI", "amount": 120.5, "datePaid": 1_790_000_000 }),
            json!({ "transactionId": "TC", "status": "PENDING", "amount": 120.0 }),
            json!({ "transactionId": "", "amount": 120.0 }),
            json!({ "transactionId": "TE", "amount": 0.0 }),
        ];
        let pagos = pagos_de_link("L1", ts);
        assert_eq!(pagos.len(), 1);
        let p = &pagos[0];
        assert_eq!((p.pey_id.as_str(), p.transaction_id.as_str(), p.monto_c, p.pagado_unix, p.canal), ("L1", "TB", 12050, Some(1_790_000_000), "link"));
    }

    #[tokio::test]
    async fn sin_llave_el_cobro_queda_en_error_legible() {
        let st = crate::pruebas::estado().await;
        let r = crear(&st, CobroNuevo { org_id: "la-frontera-cocina".into(), canal: "qr".into(), monto_c: 25000, concepto: "Mesa 4".into(), quien: "t".into(), ..Default::default() }).await;
        let e = r.unwrap_err();
        assert!(e.to_string().contains("llave de pey"), "{e}");
        let cobrado: i64 = sqlx::query_scalar("SELECT monto_cobrado_c FROM cobros ORDER BY creado DESC LIMIT 1").fetch_one(&st.db).await.unwrap();
        assert_eq!(cobrado, 25000, "se cobra el monto real");
    }

    /// pey local: responde `{"items": []}` (sin pagos) o lo que se indique a cualquier consulta.
    async fn pey_local(respuesta: Value) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let app = axum::Router::new().fallback(move || {
            let r = respuesta.clone();
            async move { axum::Json(r) }
        });
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        base
    }

    async fn estado_con_pey(base: &str) -> AppState {
        let mut cfg = crate::pruebas::config();
        cfg.pey_api_key = "llave-local".into();
        cfg.pey_base_url = base.to_string();
        crate::pruebas::estado_con(cfg).await
    }

    /// Inserta un cobro QR pendiente creado hace `hace_seg` segundos (hora CDMX, como `crear`).
    async fn cobro_qr(st: &AppState, id: &str, expira_seg: i64, hace_seg: i64) -> Cobro {
        let creado = util::unix_a_iso(chrono::Utc::now().timestamp() - hace_seg);
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, origen_tipo, expira_seg, creado) VALUES (?, 'la-frontera-cocina', 'qr', 25000, 25000, 'Mesa 4', ?, 'caja', ?, ?)")
            .bind(id).bind(format!("IDC-{id}")).bind(expira_seg).bind(creado)
            .execute(&st.db).await.unwrap();
        obtener(st, id).await.unwrap().unwrap()
    }

    async fn estado_de(st: &AppState, id: &str) -> String {
        sqlx::query_scalar("SELECT estado FROM cobros WHERE id = ?").bind(id).fetch_one(&st.db).await.unwrap()
    }

    #[tokio::test]
    async fn cobro_con_vigencia_agotada_y_sin_pago_vence() {
        let st = estado_con_pey(&pey_local(json!({ "items": [] })).await).await;
        let mut eventos = st.eventos.subscribe();
        // Vigencia de 600 s: a los 700 s ya pasó (600 + 60 de gracia); a los 500 s, no.
        let vencible = cobro_qr(&st, "V1", 600, 700).await;
        let vigente = cobro_qr(&st, "V2", 600, 500).await;
        // Vigencia menor al mínimo de pey: cuenta como 360 s (lo que se envía en `crear`).
        let minimo = cobro_qr(&st, "V3", 60, 300).await;
        // Sin vigencia: nunca vence.
        let eterno = cobro_qr(&st, "V4", 0, 400_000).await;
        assert_eq!(conciliar_y_vencer(&st, &vencible).await.unwrap(), (0, true));
        for c in [&vigente, &minimo, &eterno] {
            assert_eq!(conciliar_y_vencer(&st, c).await.unwrap(), (0, false), "{}", c.id);
            assert_eq!(estado_de(&st, &c.id).await, "pendiente", "{}", c.id);
        }
        assert_eq!(estado_de(&st, "V1").await, "vencido");
        // Bitácora y evento en vivo ligado al cobro (la pantalla del cobro se actualiza sola).
        let ev = eventos.try_recv().expect("evento");
        assert_eq!((ev.tipo.as_str(), ev.cobro_id.as_deref()), ("cobro", Some("V1")));
        assert!(ev.mensaje.starts_with("⌛ Cobro CoDi vencido sin pago: $250.00 · Mesa 4"), "{}", ev.mensaje);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bitacora WHERE mensaje LIKE '⌛ Cobro CoDi vencido%'").fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 1);
        // Ya vencido: no se repite el aviso.
        let v1 = obtener(&st, "V1").await.unwrap().unwrap();
        assert_eq!(conciliar_y_vencer(&st, &v1).await.unwrap(), (0, false));
        assert!(eventos.try_recv().is_err());
    }

    #[tokio::test]
    async fn el_barrido_incluye_cobros_viejos_con_vigencia() {
        let st = estado_con_pey(&pey_local(json!({ "items": [] })).await).await;
        cobro_qr(&st, "R1", 600, 3 * 86_400).await; // fuera de la ventana de 24 h
        cobro_qr(&st, "R2", 0, 3 * 86_400).await; // sin vigencia: no entra al rezago
        cobro_qr(&st, "R3", 600, 120).await; // reciente y vigente
        let ids = |v: Vec<Cobro>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(por_conciliar(&st, false).await), ["R3"]);
        let completa = ids(por_conciliar(&st, true).await);
        assert!(completa.contains(&"R1".to_string()) && completa.contains(&"R3".to_string()) && !completa.contains(&"R2".to_string()), "{completa:?}");
        for c in por_conciliar(&st, true).await {
            conciliar_y_vencer(&st, &c).await.unwrap();
        }
        assert_eq!((estado_de(&st, "R1").await, estado_de(&st, "R2").await, estado_de(&st, "R3").await), ("vencido".to_string(), "pendiente".to_string(), "pendiente".to_string()));
    }

    #[tokio::test]
    async fn sin_respuesta_de_pey_el_cobro_no_vence() {
        // Sin llave de pey.
        let st = crate::pruebas::estado().await;
        let c = cobro_qr(&st, "S1", 600, 7200).await;
        assert!(conciliar_y_vencer(&st, &c).await.is_err());
        assert_eq!(estado_de(&st, "S1").await, "pendiente");
        // Con llave, pero pey inalcanzable.
        let st = estado_con_pey("http://127.0.0.1:9").await;
        let c = cobro_qr(&st, "S2", 600, 7200).await;
        assert!(conciliar_y_vencer(&st, &c).await.is_err());
        assert_eq!(estado_de(&st, "S2").await, "pendiente");
        // pey responde con error (p. ej. límite de llamadas): tampoco.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let app = axum::Router::new().fallback(|| async { (axum::http::StatusCode::TOO_MANY_REQUESTS, axum::Json(json!({ "error": { "type": "CALL_LIMIT_REACHED", "message": "x" } }))) });
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let st = estado_con_pey(&base).await;
        let c = cobro_qr(&st, "S3", 600, 7200).await;
        assert!(conciliar_y_vencer(&st, &c).await.is_err());
        assert_eq!(estado_de(&st, "S3").await, "pendiente");
    }

    #[tokio::test]
    async fn pago_encontrado_al_vencer_gana() {
        // La vigencia ya pasó, pero pey sí reporta el pago: queda pagado, no vencido.
        let pago = json!({ "items": [{ "id": "TP1", "status": "PAID", "amount": 250.0, "datePaid": 1_790_000_000 }] });
        let st = estado_con_pey(&pey_local(pago).await).await;
        let c = cobro_qr(&st, "P1", 600, 7200).await;
        assert_eq!(conciliar_y_vencer(&st, &c).await.unwrap(), (1, false));
        assert_eq!(estado_de(&st, "P1").await, "pagado");
    }

    #[tokio::test]
    async fn pago_tardio_sobre_cobro_vencido_lo_marca_pagado_y_reacciona() {
        let st = crate::pruebas::estado().await;
        sqlx::query("INSERT INTO cobros (id, org_id, canal, monto_c, monto_cobrado_c, concepto, pey_id, origen_tipo, origen_id, expira_seg, estado, creado) VALUES ('CV', 'hospital-valle-alto', 'qr', 85000, 85000, 'Consulta', 'IDCV', 'cita', 1, 600, 'vencido', '2026-12-10 10:00:00')")
            .execute(&st.db).await.unwrap();
        sqlx::query("UPDATE citas SET estado = 'por_pagar' WHERE id = 1").execute(&st.db).await.unwrap();
        let p = PagoRecibido { pey_id: "IDCV".into(), transaction_id: "TV1".into(), monto_c: 85000, pagado_unix: Some(1_790_000_000), canal: "qr", raw: Value::Null };
        assert!(registrar_pago(&st, p, "webhook").await.unwrap());
        let c = obtener(&st, "CV").await.unwrap().unwrap();
        assert_eq!(c.estado, "pagado");
        assert!(c.pagado_en.is_some());
        let cita: String = sqlx::query_scalar("SELECT estado FROM citas WHERE id = 1").fetch_one(&st.db).await.unwrap();
        assert_eq!(cita, "confirmada", "la reacción del giro corre igual");
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM facturas WHERE cobro_id = 'CV'").fetch_one(&st.db).await.unwrap();
        assert_eq!(n, 1, "y se emite el comprobante");
    }
}
