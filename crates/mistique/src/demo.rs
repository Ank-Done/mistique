//! Datos de demostración. Todo es ficticio (regla 16.4: sin datos personales reales).
//! Los clientes sembrados NO tienen celular: así ninguna notificación CoDi puede llegar a un
//! número ajeno. Para probar notificaciones se escribe un celular propio en el momento.
//! No se siembran pagos: todo pago que aparece en Mistique vino de pey.

use sqlx::SqlitePool;

use crate::util;

struct Item(&'static str, &'static str, i64, i64);

fn catalogo(giro: &str) -> Vec<Item> {
    match giro {
        "hospital" => vec![
            Item("Consulta de medicina general", "Consultas", 65000, 30),
            Item("Consulta de pediatría", "Consultas", 85000, 30),
            Item("Consulta de cardiología", "Consultas", 120000, 45),
            Item("Consulta de ginecología", "Consultas", 95000, 30),
            Item("Ultrasonido abdominal", "Estudios", 140000, 30),
            Item("Química sanguínea (laboratorio externo)", "Estudios", 48000, 15),
            Item("Rayos X de tórax", "Estudios", 72000, 20),
            Item("Curación y sutura", "Urgencias", 90000, 40),
            Item("Día de hospitalización (habitación estándar)", "Hospitalización", 380000, 0),
        ],
        "escuela" => vec![
            Item("Colegiatura mensual primaria", "Colegiaturas", 450000, 0),
            Item("Colegiatura mensual secundaria", "Colegiaturas", 520000, 0),
            Item("Inscripción ciclo 2026-2027", "Inscripciones", 300000, 0),
            Item("Clase individual de matemáticas", "Clases individuales", 35000, 60),
            Item("Clase individual de inglés", "Clases individuales", 38000, 60),
            Item("Clase de piano", "Clases individuales", 42000, 45),
            Item("Uniforme deportivo", "Tienda escolar", 65000, 0),
        ],
        "restaurante" => vec![
            Item("Tacos al pastor (orden de 5)", "Platillos", 11500, 0),
            Item("Enchiladas suizas", "Platillos", 14500, 0),
            Item("Arrachera con guarnición", "Platillos", 26500, 0),
            Item("Sopa de tortilla", "Entradas", 8500, 0),
            Item("Guacamole con totopos", "Entradas", 9500, 0),
            Item("Agua fresca de horchata", "Bebidas", 4500, 0),
            Item("Café de olla", "Bebidas", 3800, 0),
            Item("Flan napolitano", "Postres", 6500, 0),
        ],
        "gimnasio" => vec![
            Item("Membresía mensual", "Membresías", 69000, 0),
            Item("Membresía anual", "Membresías", 690000, 0),
            Item("Clase de spinning", "Clases", 12000, 50),
            Item("Clase de yoga", "Clases", 12000, 60),
            Item("Entrenamiento personal", "Clases", 35000, 60),
            Item("Visita de un día", "Recepción", 9000, 0),
        ],
        _ => vec![
            Item("Servicio estándar", "Servicios", 50000, 0),
            Item("Servicio a domicilio", "Servicios", 80000, 0),
            Item("Producto", "Mostrador", 15000, 0),
        ],
    }
}

/// Catálogo base del giro (no duplica nombres existentes). También se usa al cambiar de giro.
pub async fn catalogo_base(db: &SqlitePool, org: &str, giro: &str) -> anyhow::Result<()> {
    for Item(nombre, cat, precio, dur) in catalogo(giro) {
        sqlx::query(
            "INSERT INTO servicios (org_id, nombre, categoria, precio_c, duracion_min)
             SELECT ?1, ?2, ?3, ?4, ?5 WHERE NOT EXISTS (SELECT 1 FROM servicios WHERE org_id = ?1 AND nombre = ?2)",
        )
        .bind(org)
        .bind(nombre)
        .bind(cat)
        .bind(precio)
        .bind(dur)
        .execute(db)
        .await?;
    }
    if giro == "restaurante" {
        restaurante(db, org).await?;
    }
    Ok(())
}

async fn restaurante(db: &SqlitePool, org: &str) -> anyhow::Result<()> {
    let ya: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM insumos WHERE org_id = ?").bind(org).fetch_one(db).await?;
    if ya > 0 {
        return Ok(());
    }
    // (nombre, unidad, stock, mínimo, costo por unidad en centavos)
    let insumos = [
        ("Carne al pastor", "kg", 12.0, 4.0, 18000),
        ("Arrachera", "kg", 6.0, 3.0, 38000),
        ("Pollo deshebrado", "kg", 8.0, 3.0, 12000),
        ("Tortilla de maíz", "kg", 15.0, 5.0, 2600),
        ("Aguacate", "kg", 3.5, 2.0, 6500),
        ("Queso", "kg", 4.0, 1.5, 15000),
        ("Crema", "l", 5.0, 2.0, 5500),
        ("Arroz", "kg", 10.0, 3.0, 2800),
        ("Horchata (base)", "l", 6.0, 2.0, 3000),
        ("Café molido", "kg", 2.0, 0.8, 22000),
        ("Leche", "l", 8.0, 3.0, 2600),
        ("Huevo", "pz", 60.0, 24.0, 300),
    ];
    for (n, u, s, m, c) in insumos {
        sqlx::query("INSERT INTO insumos (org_id, nombre, unidad, stock, minimo, costo_c) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(org)
            .bind(n)
            .bind(u)
            .bind(s)
            .bind(m)
            .bind(c)
            .execute(db)
            .await?;
    }
    // Recetas: platillo → (insumo, cantidad por porción).
    let recetas: &[(&str, &[(&str, f64)])] = &[
        ("Tacos al pastor (orden de 5)", &[("Carne al pastor", 0.15), ("Tortilla de maíz", 0.12)]),
        ("Enchiladas suizas", &[("Pollo deshebrado", 0.12), ("Tortilla de maíz", 0.1), ("Queso", 0.05), ("Crema", 0.06)]),
        ("Arrachera con guarnición", &[("Arrachera", 0.3), ("Arroz", 0.1), ("Aguacate", 0.06), ("Tortilla de maíz", 0.08)]),
        ("Sopa de tortilla", &[("Tortilla de maíz", 0.06), ("Queso", 0.03), ("Crema", 0.03), ("Aguacate", 0.04)]),
        ("Guacamole con totopos", &[("Aguacate", 0.25), ("Tortilla de maíz", 0.1)]),
        ("Agua fresca de horchata", &[("Horchata (base)", 0.4)]),
        ("Café de olla", &[("Café molido", 0.02)]),
        ("Flan napolitano", &[("Leche", 0.15), ("Huevo", 2.0)]),
    ];
    for (platillo, ins) in recetas {
        for (insumo, cant) in *ins {
            sqlx::query(
                "INSERT OR IGNORE INTO recetas (servicio_id, insumo_id, cantidad)
                 SELECT s.id, i.id, ?1 FROM servicios s, insumos i WHERE s.org_id = ?2 AND i.org_id = ?2 AND s.nombre = ?3 AND i.nombre = ?4",
            )
            .bind(cant)
            .bind(org)
            .bind(platillo)
            .bind(insumo)
            .execute(db)
            .await?;
        }
    }
    for (i, lugares) in [2, 4, 4, 6, 4, 2, 8, 4].iter().enumerate() {
        sqlx::query("INSERT INTO mesas (org_id, nombre, lugares) VALUES (?, ?, ?)")
            .bind(org)
            .bind(if i == 6 { "Terraza".to_string() } else { format!("Mesa {}", i + 1) })
            .bind(lugares)
            .execute(db)
            .await?;
    }
    Ok(())
}

async fn org(db: &SqlitePool, id: &str, nombre: &str, giro: &str, rfc: &str, razon: &str) -> anyhow::Result<()> {
    let g = crate::giros::giro(giro);
    sqlx::query("INSERT INTO orgs (id, nombre, giro, rfc, razon_social, color, creado) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(nombre)
        .bind(giro)
        .bind(rfc)
        .bind(razon)
        .bind(g.color)
        .bind(util::ahora_iso())
        .execute(db)
        .await?;
    catalogo_base(db, id, giro).await
}

async fn personas(db: &SqlitePool, org: &str, filas: &[(&str, &str, &str, i64)]) -> anyhow::Result<()> {
    for (nombre, rol, esp, salario) in filas {
        sqlx::query("INSERT INTO personal (org_id, nombre, rol, especialidad, salario_c) VALUES (?, ?, ?, ?, ?)")
            .bind(org)
            .bind(nombre)
            .bind(rol)
            .bind(esp)
            .bind(salario)
            .execute(db)
            .await?;
    }
    Ok(())
}

async fn clientes(db: &SqlitePool, org: &str, filas: &[(&str, &str, &str, i64)]) -> anyhow::Result<()> {
    for (nombre, tutor, grupo, beca) in filas {
        sqlx::query("INSERT INTO clientes (org_id, nombre, tutor, grupo, beca_pct) VALUES (?, ?, ?, ?, ?)")
            .bind(org)
            .bind(nombre)
            .bind(tutor)
            .bind(grupo)
            .bind(beca)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Siembra las organizaciones demo si la base está vacía.
pub async fn sembrar(db: &SqlitePool) -> anyhow::Result<()> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orgs").fetch_one(db).await?;
    if n > 0 {
        return Ok(());
    }
    let hoy = util::hoy();
    let mes = &hoy[..7];

    // ---- Hospital ----
    let h = "hospital-valle-alto";
    org(db, h, "Hospital Valle Alto", "hospital", "HVA101010AB1", "Hospital Valle Alto, S.A. de C.V.").await?;
    personas(db, h, &[
        ("Dra. Mariana Ríos", "Médica", "Pediatría", 4_800_000),
        ("Dr. Esteban Lozano", "Médico", "Cardiología", 5_600_000),
        ("Dra. Paula Ibarra", "Médica", "Medicina general", 3_900_000),
        ("Dr. Iván Cortés", "Médico", "Ginecología", 5_200_000),
        ("Lic. Teresa Galván", "Enfermería", "Hospitalización", 2_100_000),
        ("Ing. Ramiro Soto", "Administración", "Facturación", 2_400_000),
    ])
    .await?;
    clientes(db, h, &[
        ("Sofía Hernández Ruiz", "", "Particular", 0),
        ("Diego Martínez León", "", "Seguro GNP (demo)", 0),
        ("Valentina Castro Peña", "", "Particular", 0),
        ("Emilio Navarro Gil", "", "Particular", 0),
        ("Regina Fuentes Lara", "", "Seguro AXA (demo)", 0),
    ])
    .await?;
    // Citas de hoy y mañana (por pagar y confirmadas).
    let manana = chrono::NaiveDate::parse_from_str(&hoy, "%Y-%m-%d").map(|d| (d + chrono::Days::new(1)).to_string()).unwrap_or(hoy.clone());
    let citas = [
        (1, 1, 2, &hoy, "10:00", "10:30", "Consultorio 3", "por_pagar"),
        (2, 2, 3, &hoy, "11:00", "11:45", "Consultorio 1", "por_pagar"),
        (3, 3, 1, &hoy, "12:30", "13:00", "Consultorio 2", "confirmada"),
        (4, 4, 4, &manana, "09:00", "09:30", "Consultorio 4", "por_pagar"),
        (5, 1, 5, &manana, "16:00", "16:30", "Imagenología", "por_pagar"),
    ];
    for (cli, per, serv, dia, ini, fin, sala, estado) in citas {
        sqlx::query(
            "INSERT INTO citas (org_id, cliente_id, personal_id, servicio_id, inicio, fin, sala, estado, monto_c)
             SELECT ?1, c.id, p.id, s.id, ?2, ?3, ?4, ?5, s.precio_c
             FROM clientes c, personal p, servicios s
             WHERE c.org_id = ?1 AND p.org_id = ?1 AND s.org_id = ?1
               AND c.id = (SELECT id FROM clientes WHERE org_id = ?1 ORDER BY id LIMIT 1 OFFSET ?6)
               AND p.id = (SELECT id FROM personal WHERE org_id = ?1 ORDER BY id LIMIT 1 OFFSET ?7)
               AND s.id = (SELECT id FROM servicios WHERE org_id = ?1 ORDER BY id LIMIT 1 OFFSET ?8)",
        )
        .bind(h)
        .bind(format!("{dia}T{ini}"))
        .bind(format!("{dia}T{fin}"))
        .bind(sala)
        .bind(estado)
        .bind(cli - 1)
        .bind(per - 1)
        .bind(serv - 1)
        .execute(db)
        .await?;
    }
    sqlx::query("INSERT INTO cargos (org_id, cliente_id, concepto, periodo, monto_c, vence) SELECT ?, id, 'Hospitalización 2 días + estudios', ?, 856000, ? FROM clientes WHERE org_id = ? ORDER BY id LIMIT 1 OFFSET 1")
        .bind(h).bind(mes).bind(&hoy).bind(h).execute(db).await?;
    let egresos = [
        ("servicio_externo", "Laboratorio Clínico Delta (demo)", "Estudios de laboratorio de la semana", 1_845_000),
        ("servicio_externo", "Imagen Diagnóstica Norte (demo)", "Tomografías subrogadas", 2_260_000),
        ("transferencia", "Fondo de reserva", "Transferencia a cuenta de reserva", 5_000_000),
        ("proveedor", "Insumos Médicos del Bajío (demo)", "Material de curación", 932_000),
    ];
    for (tipo, ben, con, monto) in egresos {
        sqlx::query("INSERT INTO egresos (org_id, tipo, beneficiario, concepto, monto_c, fecha) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(h).bind(tipo).bind(ben).bind(con).bind(monto).bind(&hoy).execute(db).await?;
    }

    // ---- Escuela ----
    let e = "colegio-aurora";
    org(db, e, "Colegio Aurora", "escuela", "CAU090807XY2", "Colegio Aurora, A.C.").await?;
    personas(db, e, &[
        ("Mtra. Lucía Benítez", "Docente", "Matemáticas", 1_850_000),
        ("Mtro. Andrés Villalobos", "Docente", "Inglés", 1_790_000),
        ("Mtra. Carmen Olvera", "Docente", "Música", 1_400_000),
        ("Lic. Jorge Medina", "Dirección", "Administración", 2_900_000),
    ])
    .await?;
    clientes(db, e, &[
        ("Mateo Aguilar Sánchez", "Laura Sánchez (mamá)", "3° Primaria A", 0),
        ("Ximena Rojas Treviño", "Carlos Rojas (papá)", "5° Primaria B", 25),
        ("Santiago Delgado Mora", "Patricia Mora (mamá)", "1° Secundaria A", 0),
        ("Camila Vega Ortiz", "Ricardo Vega (papá)", "2° Secundaria A", 50),
        ("Leonardo Pineda Cruz", "Ana Cruz (mamá)", "6° Primaria A", 0),
        ("Renata Salinas Paz", "Miguel Salinas (papá)", "3° Secundaria B", 10),
    ])
    .await?;
    // Colegiaturas del mes con beca aplicada.
    sqlx::query(
        "INSERT INTO cargos (org_id, cliente_id, concepto, periodo, monto_c, vence)
         SELECT c.org_id, c.id,
                'Colegiatura ' || ? || ' · ' || c.grupo,
                ?,
                (CASE WHEN c.grupo LIKE '%Secundaria%' THEN 520000 ELSE 450000 END) * (100 - c.beca_pct) / 100,
                ?
         FROM clientes c WHERE c.org_id = ?",
    )
    .bind(mes)
    .bind(mes)
    .bind(format!("{mes}-10"))
    .bind(e)
    .execute(db)
    .await?;
    for (cli, per, serv, ini, fin) in [(0, 0, 3, "16:00", "17:00"), (3, 1, 4, "17:00", "18:00"), (2, 2, 5, "18:00", "18:45")] {
        sqlx::query(
            "INSERT INTO citas (org_id, cliente_id, personal_id, servicio_id, inicio, fin, sala, monto_c)
             SELECT ?1, (SELECT id FROM clientes WHERE org_id = ?1 ORDER BY id LIMIT 1 OFFSET ?2),
                        (SELECT id FROM personal WHERE org_id = ?1 ORDER BY id LIMIT 1 OFFSET ?3),
                        s.id, ?4, ?5, 'Salón 2', s.precio_c
             FROM servicios s WHERE s.org_id = ?1 AND s.id = (SELECT id FROM servicios WHERE org_id = ?1 ORDER BY id LIMIT 1 OFFSET ?6)",
        )
        .bind(e)
        .bind(cli)
        .bind(per)
        .bind(format!("{manana}T{ini}"))
        .bind(format!("{manana}T{fin}"))
        .bind(serv)
        .execute(db)
        .await?;
    }

    // ---- Restaurante ----
    let r = "la-frontera-cocina";
    org(db, r, "La Frontera Cocina", "restaurante", "LFC150301QW3", "La Frontera Cocina, S. de R.L.").await?;
    personas(db, r, &[
        ("Rocío Elizondo", "Mesera", "Salón", 950_000),
        ("Hugo Garza", "Mesero", "Terraza", 950_000),
        ("Chef Alma Cantú", "Cocina", "Chef", 2_200_000),
    ])
    .await?;
    sqlx::query("INSERT INTO egresos (org_id, tipo, beneficiario, concepto, monto_c, fecha) VALUES (?, 'proveedor', 'Carnes Selectas del Norte (demo)', 'Compra semanal de carne', 1_250_000, ?)")
        .bind(r)
        .bind(&hoy)
        .execute(db)
        .await?;

    // ---- Gimnasio ----
    let g = "pulso-estudio";
    org(db, g, "Pulso Estudio", "gimnasio", "", "").await?;
    personas(db, g, &[("Coach Dana Ferrer", "Entrenadora", "Spinning", 1_200_000), ("Coach Luis Treviño", "Entrenador", "Fuerza", 1_300_000)]).await?;
    clientes(db, g, &[("Andrea Cárdenas", "", "Plan mensual", 0), ("Bruno Esquivel", "", "Plan anual", 0), ("Fernanda Leal", "", "Plan mensual", 0)]).await?;
    sqlx::query("INSERT INTO cargos (org_id, cliente_id, concepto, periodo, monto_c, vence) SELECT org_id, id, 'Membresía ' || ?, ?, 69000, ? FROM clientes WHERE org_id = ? AND grupo = 'Plan mensual'")
        .bind(mes)
        .bind(mes)
        .bind(&hoy)
        .bind(g)
        .execute(db)
        .await?;

    for (o, m) in [
        (h, "Mistique tomó la forma de Hospital / Clínica"),
        (e, "Mistique tomó la forma de Escuela / Academia"),
        (r, "Mistique tomó la forma de Restaurante / Cafetería"),
        (g, "Mistique tomó la forma de Gimnasio / Estudio"),
    ] {
        sqlx::query("INSERT INTO bitacora (org_id, tipo, mensaje, ts) VALUES (?, 'sistema', ?, ?)").bind(o).bind(format!("✨ {m}")).bind(util::ahora_iso()).execute(db).await?;
    }
    tracing::info!("datos demo sembrados");
    debug_assert!(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM recetas").fetch_one(db).await.unwrap_or(0) > 0);
    Ok(())
}

/// Usuario de empresa para cada organización que aún no tenga uno (también las que se crean después).
/// La clave queda visible para el dueño del proyecto en `/accesos`.
pub async fn usuarios_demo(db: &SqlitePool) -> anyhow::Result<()> {
    let orgs: Vec<(String,)> = sqlx::query_as("SELECT id FROM orgs o WHERE NOT EXISTS (SELECT 1 FROM usuarios u WHERE u.org_id = o.id) ORDER BY creado")
        .fetch_all(db)
        .await?;
    for (id,) in orgs {
        let base = match id.as_str() {
            "hospital-valle-alto" => "hospital".to_string(),
            "colegio-aurora" => "colegio".to_string(),
            "la-frontera-cocina" => "frontera".to_string(),
            "pulso-estudio" => "pulso".to_string(),
            "servicios-tecnicos-norte" => "tecnicos".to_string(),
            otro => otro.chars().take(24).collect(),
        };
        let mut usuario = base.clone();
        let mut n = 2;
        while sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM usuarios WHERE usuario = ?").bind(&usuario).fetch_one(db).await? > 0 {
            usuario = format!("{base}{n}");
            n += 1;
        }
        let clave = crate::auth::clave_nueva(&base.chars().take(8).collect::<String>());
        sqlx::query("INSERT INTO usuarios (usuario, clave_hash, clave_demo, org_id, nombre, rol) VALUES (?, ?, ?, ?, ?, 'dueno')")
            .bind(&usuario)
            .bind(crate::auth::hash_clave(&clave))
            .bind(&clave)
            .bind(&id)
            .bind(format!("Dueño de {id}"))
            .execute(db)
            .await?;
    }
    Ok(())
}
