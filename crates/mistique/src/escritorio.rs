//! Modo local («escritorio»): el mismo Mistique como un solo ejecutable que una empresa descarga y
//! corre en su equipo (Windows, Linux, Raspberry Pi, Android con Termux…), sin configurar nada.
//!
//! - Sin variables de entorno: la base SQLite va a la carpeta de datos del usuario
//!   (Windows `%APPDATA%\Mistique`, Linux `$XDG_DATA_HOME/mistique` o `~/.local/share/mistique`;
//!   `DATA_DIR` o `--datos` la cambian) y las migraciones se aplican solas.
//! - Primera vez: genera la clave del dueño (`admin`) y la llave de sesiones y las guarda en
//!   `secretos.env`; siembra los negocios demo y sus accesos (como el servidor).
//! - Llaves de pey opcionales: `mistique.env` o `.env` junto al ejecutable o en la carpeta de datos.
//!   Sin llave, la app funciona en modo demo («sin llave»).
//! - Escucha en 127.0.0.1; con `--red` en 0.0.0.0 para que celulares y tabletas de la misma Wi-Fi
//!   entren (se imprime la URL y un QR en la consola).
//! - Imprime un aviso con URL y accesos, lo guarda en `credenciales.txt` y abre el navegador.
//!
//! Los webhooks de pey no pueden llegar a un equipo local: los pagos se confirman con la
//! conciliación activa (`cobros::conciliador`, consulta a pey cada pocos segundos).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Opciones del modo local ya resueltas.
#[derive(Debug, Clone)]
pub struct Local {
    pub red: bool,
    pub navegador: bool,
    pub datos: PathBuf,
    pub puerto: u16,
    /// La clave de `admin` se generó en este arranque (primera vez).
    pub admin_nueva: bool,
    /// IP de este equipo en la red local (para `--red`).
    pub ip_red: Option<IpAddr>,
}

static LOCAL: OnceLock<Local> = OnceLock::new();

/// `Some` si corre en modo local.
pub fn activo() -> Option<&'static Local> {
    LOCAL.get()
}

#[derive(Debug, Default, PartialEq)]
struct Args {
    local: bool,
    servidor: bool,
    red: bool,
    sin_navegador: bool,
    puerto: Option<u16>,
    datos: Option<PathBuf>,
    ayuda: bool,
    version: bool,
}

fn leer_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(x) = it.next() {
        let (k, v) = match x.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (x.as_str(), None),
        };
        let mut valor = |nombre: &str| v.clone().or_else(|| it.next().cloned()).ok_or(format!("{nombre} necesita un valor"));
        match k {
            "--local" => a.local = true,
            "--servidor" => a.servidor = true,
            "--red" | "--lan" => a.red = true,
            "--sin-navegador" | "--no-browser" => a.sin_navegador = true,
            "--puerto" | "--port" | "-p" => a.puerto = Some(valor("--puerto")?.parse().map_err(|_| "--puerto debe ser un número (1-65535)".to_string())?),
            "--datos" | "--data" => a.datos = Some(PathBuf::from(valor("--datos")?)),
            "--ayuda" | "--help" | "-h" | "/?" => a.ayuda = true,
            "--version" | "-V" => a.version = true,
            otro => return Err(format!("opción desconocida: {otro}")),
        }
    }
    Ok(a)
}

const AYUDA: &str = "Mistique — cobro CoDi que cambia de forma según tu negocio.

Uso: mistique [opciones]

  (sin opciones)     Modo local: abre http://127.0.0.1:8080 en este equipo.
  --red              Permite entrar desde celulares/tabletas de la misma red Wi-Fi (muestra un QR).
  --puerto N         Puerto (por defecto 8080, o el siguiente libre).
  --datos CARPETA    Dónde guardar la base de datos (por defecto la carpeta de datos del usuario).
  --sin-navegador    No abrir el navegador al arrancar.
  --servidor         Modo servidor (configuración sólo por variables de entorno, como en Docker).
  --version          Muestra la versión.

Llaves de pey (opcional): crea mistique.env junto al ejecutable o en la carpeta de datos con
  PEY_API_KEY=...
  PEY_WEBHOOK_SECRET=...
Sin llave, los cobros CoDi quedan desactivados. Más: README del proyecto.";

/// Carpeta de datos por usuario según el sistema.
pub fn carpeta_datos() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        if let Some(p) = var("APPDATA") {
            return p.join("Mistique");
        }
    } else if cfg!(target_os = "macos") {
        if let Some(h) = var("HOME") {
            return h.join("Library/Application Support/Mistique");
        }
    } else {
        if let Some(x) = var("XDG_DATA_HOME") {
            return x.join("mistique");
        }
        if let Some(h) = var("HOME") {
            return h.join(".local/share/mistique");
        }
    }
    PathBuf::from("mistique-datos")
}

/// `KEY=VALOR` por línea; ignora comentarios, `export ` y comillas.
fn parsear_env(texto: &str) -> Vec<(String, String)> {
    texto
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            let k = k.trim();
            if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return None;
            }
            let v = v.trim();
            let v = if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) { &v[1..v.len() - 1] } else { v };
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

fn definida(k: &str) -> bool {
    std::env::var_os(k).is_some_and(|v| !v.is_empty())
}

/// Fija la variable sólo si no existe (el entorno real siempre gana).
///
/// SAFETY de `set_var`: sólo se llama desde `preparar`, antes de crear el runtime de tokio
/// o cualquier otro hilo.
fn poner(k: &str, v: &str) {
    if !definida(k) {
        unsafe { std::env::set_var(k, v) };
    }
}

fn clave_aleatoria() -> String {
    use rand::Rng;
    const A: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut r = rand::thread_rng();
    let mut t = |n: usize| (0..n).map(|_| A[r.gen_range(0..A.len())] as char).collect::<String>();
    format!("{}-{}-{}", t(4), t(4), t(4))
}

fn llave_sesion() -> String {
    use rand::Rng;
    rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(48).map(char::from).collect()
}

#[cfg(unix)]
fn privado(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
}

/// Escribe un archivo con secretos. En Unix nace con permisos 0600 (no se crea legible para otros
/// usuarios y luego se cierra); en Windows la carpeta de datos del usuario ya es privada.
fn escribir_privado(p: &Path, contenido: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(p)?;
        f.write_all(contenido.as_bytes())?;
        privado(p); // por si ya existía con permisos más abiertos
        Ok(())
    }
    #[cfg(not(unix))]
    std::fs::write(p, contenido)
}

/// Carpeta de datos recién creada: sólo para su dueño (la base guarda accesos de los negocios).
#[cfg(unix)]
fn carpeta_privada(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700));
}
#[cfg(not(unix))]
fn carpeta_privada(_: &Path) {}

/// Lee (o crea) `secretos.env` en la carpeta de datos: clave de `admin` y llave de sesiones.
/// Devuelve las parejas y si la clave de admin se acaba de generar.
fn secretos(datos: &Path) -> anyhow::Result<(Vec<(String, String)>, bool)> {
    let ruta = datos.join("secretos.env");
    let mut pares = std::fs::read_to_string(&ruta).map(|t| parsear_env(&t)).unwrap_or_default();
    let tiene = |pares: &Vec<(String, String)>, k: &str| pares.iter().any(|(x, v)| x == k && !v.is_empty());
    let mut nuevo = false;
    let mut admin_nueva = false;
    if !tiene(&pares, "ADMIN_CLAVE") {
        pares.push(("ADMIN_CLAVE".into(), clave_aleatoria()));
        nuevo = true;
        admin_nueva = true;
    }
    if !tiene(&pares, "SESSION_SECRET") {
        pares.push(("SESSION_SECRET".into(), llave_sesion()));
        nuevo = true;
    }
    if nuevo {
        let mut t = String::from("# Mistique (modo local): generado en el primer arranque. No lo compartas.\n");
        for (k, v) in &pares {
            t.push_str(&format!("{k}={v}\n"));
        }
        escribir_privado(&ruta, &t)?;
    }
    Ok((pares, admin_nueva))
}

/// IP de este equipo hacia la red local (no envía paquetes: sólo consulta la ruta).
fn ip_local() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?; // TEST-NET-1: nunca sale nada
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

fn libre(ip: IpAddr, puerto: u16) -> bool {
    std::net::TcpListener::bind(SocketAddr::new(ip, puerto)).is_ok()
}

/// Decide el modo y, en modo local, prepara el entorno que leerá `Config::from_env`.
/// Debe llamarse al inicio de `main`, antes de crear hilos.
pub fn preparar() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "salud") {
        return Ok(());
    }
    let a = match leer_args(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{AYUDA}");
            std::process::exit(2);
        }
    };
    if a.ayuda {
        println!("{AYUDA}");
        std::process::exit(0);
    }
    if a.version {
        println!("mistique {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }
    let modo = std::env::var("MISTIQUE_MODO").unwrap_or_default().to_lowercase();
    // Orden: --servidor, --local/--red, MISTIQUE_MODO; si no, local sólo en el binario de escritorio.
    let local = !a.servidor && (a.local || a.red || modo == "local" || (modo != "servidor" && cfg!(feature = "embebido")));
    if !local {
        return Ok(());
    }

    let datos = a.datos.clone().or_else(|| std::env::var_os("DATA_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)).unwrap_or_else(carpeta_datos);
    let carpeta_nueva = !datos.exists();
    std::fs::create_dir_all(&datos).map_err(|e| anyhow::anyhow!("no se pudo crear la carpeta de datos {}: {e}", datos.display()))?;
    if carpeta_nueva {
        carpeta_privada(&datos);
    }
    let datos = datos.canonicalize().unwrap_or(datos);
    let datos = PathBuf::from(datos.to_string_lossy().trim_start_matches(r"\\?\"));

    // Archivos .env opcionales: el primero que define una variable gana; el entorno real, antes que todos.
    let junto_exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let mut fuentes: Vec<PathBuf> = vec![];
    if let Some(d) = &junto_exe {
        fuentes.extend([d.join("mistique.env"), d.join(".env")]);
    }
    fuentes.extend([datos.join("mistique.env"), datos.join(".env")]);
    for f in &fuentes {
        if let Ok(t) = std::fs::read_to_string(f) {
            for (k, v) in parsear_env(&t) {
                poner(&k, &v);
            }
        }
    }
    let (pares, admin_nueva) = secretos(&datos)?;
    let admin_nueva = admin_nueva && !definida("ADMIN_CLAVE");
    for (k, v) in &pares {
        poner(k, v);
    }

    let ip = if a.red { IpAddr::V4(Ipv4Addr::UNSPECIFIED) } else { IpAddr::V4(Ipv4Addr::LOCALHOST) };
    let pedido = a.puerto.or_else(|| std::env::var("PORT").ok().and_then(|p| p.parse().ok()));
    let puerto = match pedido {
        Some(p) if libre(ip, p) => p,
        Some(p) => anyhow::bail!("el puerto {p} ya está ocupado; prueba con --puerto {}", p.saturating_add(1)),
        None => (8080..8100).find(|p| libre(ip, *p)).ok_or_else(|| anyhow::anyhow!("no hay puertos libres entre 8080 y 8099; usa --puerto N"))?,
    };
    let ip_red = if a.red { ip_local() } else { None };
    // SAFETY: ver `poner`; todavía no hay otros hilos.
    unsafe {
        std::env::set_var("DATA_DIR", &datos);
        std::env::set_var("PORT", puerto.to_string());
        std::env::set_var("MISTIQUE_MODO", "local");
    }
    // Por http local no hay TLS: la cookie no puede llevar `Secure`.
    poner("COOKIE_SECURE", "false");
    let publica = match ip_red {
        Some(i) => format!("http://{i}:{puerto}"),
        None => format!("http://127.0.0.1:{puerto}"),
    };
    poner("PUBLIC_URL", &publica);
    // Sin acceso de jurado en local: la pantalla de entrada sugiere «admin».
    poner("DEMO_USUARIO", "admin");
    // Consola limpia: el aviso de arranque dice lo importante.
    poner("RUST_LOG", "warn,sqlx=error,mistique=error");

    let _ = LOCAL.set(Local { red: a.red, navegador: !a.sin_navegador && !definida("MISTIQUE_SIN_NAVEGADOR"), datos, puerto, admin_nueva, ip_red });
    Ok(())
}

/// Dirección donde escuchar: 127.0.0.1 en modo local (0.0.0.0 con `--red`), 0.0.0.0 en servidor.
pub fn direccion(puerto: u16) -> SocketAddr {
    match activo() {
        Some(l) if !l.red => SocketAddr::from(([127, 0, 0, 1], puerto)),
        _ => SocketAddr::from(([0, 0, 0, 0], puerto)),
    }
}

fn qr_consola(url: &str) -> String {
    use qrcode::render::unicode::Dense1x2;
    match qrcode::QrCode::new(url.as_bytes()) {
        // Colores invertidos: en una consola oscura los módulos «claros» son bloques llenos.
        Ok(q) => q.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).quiet_zone(true).build(),
        Err(_) => String::new(),
    }
}

/// Texto con URL y accesos (lo mismo que va a `credenciales.txt`).
fn aviso(l: &Local, admin_clave: &str, cuentas: &[(String, String, String)], pey_listo: bool, red_url: Option<&str>) -> String {
    let local_url = format!("http://127.0.0.1:{}/entrar", l.puerto);
    let mut t = String::new();
    let linea = "=".repeat(66);
    t.push_str(&format!("{linea}\n  MISTIQUE · modo local                                   v{}\n{linea}\n", env!("CARGO_PKG_VERSION")));
    t.push_str(&format!("  En este equipo:   {local_url}\n"));
    match (l.red, red_url) {
        (true, Some(u)) => t.push_str(&format!("  En tu red Wi-Fi:  {u}\n                    (celulares y tabletas conectados a la misma red)\n")),
        (true, None) => t.push_str("  En tu red Wi-Fi:  no se detectó la IP de este equipo; usa la IP que muestre tu sistema\n"),
        (false, _) => t.push_str("  Celular/tableta:  ejecuta «mistique --red» para entrar desde la misma red Wi-Fi\n"),
    }
    t.push_str(&format!("  Datos:            {}\n", l.datos.display()));
    t.push_str(&format!(
        "  pey (CoDi):       {}\n",
        if pey_listo { "llave configurada · pagos confirmados por conciliación activa" } else { "sin llave · cobros CoDi desactivados (agrega PEY_API_KEY en mistique.env)" }
    ));
    t.push_str("\n  ACCESOS\n  ----------------------------------------------------------------\n");
    t.push_str(&format!("  {:<18} {:<20} {}\n", "Usuario", "Clave", "Negocio"));
    t.push_str(&format!("  {:<18} {:<20} {}\n", "admin", admin_clave, "Dueño · todos los negocios"));
    for (u, c, n) in cuentas {
        t.push_str(&format!("  {u:<18} {c:<20} {n}\n"));
    }
    t
}

/// Imprime el aviso de arranque, guarda `credenciales.txt` y abre el navegador.
pub async fn anunciar(st: &crate::state::AppState) {
    let Some(l) = activo() else { return };
    let cuentas: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT u.usuario, u.clave_demo, o.nombre FROM usuarios u JOIN orgs o ON o.id = u.org_id WHERE u.clave_demo != '' ORDER BY o.creado, u.id",
    )
    .fetch_all(&st.db)
    .await
    .unwrap_or_default();
    let red_url = l.ip_red.map(|i| format!("http://{i}:{}/entrar", l.puerto));
    let mut t = aviso(l, &st.cfg.admin_clave, &cuentas, st.pey.configurado(), red_url.as_deref());
    let ruta = l.datos.join("credenciales.txt");
    let mut archivo = t.clone();
    archivo.push_str(
        "\nNotas\n  - Los pagos CoDi se confirman consultando a pey cada pocos segundos (conciliación activa):\n    los webhooks no pueden llegar a un equipo local.\n  - Para entrar desde otro dispositivo de la misma red: ejecuta «mistique --red».\n  - Para empezar de cero: cierra Mistique y borra esta carpeta.\n",
    );
    if escribir_privado(&ruta, &archivo.replace('\n', if cfg!(windows) { "\r\n" } else { "\n" })).is_ok() {
        t.push_str(&format!("\n  (guardado en {})\n", ruta.display()));
    }
    if l.admin_nueva {
        t.push_str("  Primera vez: se generó la clave de «admin»; guárdala.\n");
    }
    if let Some(u) = &red_url {
        t.push_str("\n  Escanea con tu celular (misma red Wi-Fi):\n");
        t.push_str(&qr_consola(u));
        t.push('\n');
        if cfg!(windows) {
            t.push_str("  Si Windows pregunta por el firewall, permite «redes privadas».\n");
        }
    }
    t.push_str("\n  Para cerrar Mistique cierra esta ventana o presiona Ctrl+C.\n");
    println!("{t}");
    if l.navegador {
        abrir_navegador(&format!("http://127.0.0.1:{}/entrar", l.puerto));
    }
}

/// Abre la URL en el navegador predeterminado; si falla, no pasa nada (la URL ya se imprimió).
pub fn abrir_navegador(url: &str) {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if std::env::var_os("TERMUX_VERSION").is_some() || Path::new("/data/data/com.termux").exists() {
        let mut c = Command::new("termux-open-url");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// En modo local, si el arranque falla, deja leer el error antes de que se cierre la ventana
/// (doble clic en Windows).
pub fn al_terminar(r: &anyhow::Result<()>) {
    use std::io::IsTerminal;
    if let (Some(_), Err(e)) = (activo(), r) {
        eprintln!("\nMistique no pudo arrancar: {e:#}");
        if cfg!(windows) && std::io::stdin().is_terminal() {
            eprintln!("Presiona Enter para cerrar…");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn argumentos() {
        assert_eq!(leer_args(&[]).unwrap(), Args::default());
        let a = leer_args(&s(&["--red", "--puerto", "9000", "--sin-navegador", "--datos=/tmp/m"])).unwrap();
        assert!(a.red && a.sin_navegador);
        assert_eq!(a.puerto, Some(9000));
        assert_eq!(a.datos, Some(PathBuf::from("/tmp/m")));
        assert_eq!(leer_args(&s(&["--port=81"])).unwrap().puerto, Some(81));
        assert!(leer_args(&s(&["--puerto"])).is_err());
        assert!(leer_args(&s(&["--puerto", "x"])).is_err());
        assert!(leer_args(&s(&["--nada"])).is_err());
    }

    #[test]
    fn archivo_env() {
        let p = parsear_env("# c\nPEY_API_KEY=abc\nexport PEY_WEBHOOK_SECRET=\"whsec_1\"\n\nMALA LINEA\nX='y z'\n=v\n");
        assert_eq!(
            p,
            vec![("PEY_API_KEY".into(), "abc".into()), ("PEY_WEBHOOK_SECRET".into(), "whsec_1".into()), ("X".into(), "y z".into())]
        );
    }

    #[test]
    fn secretos_se_generan_una_vez() {
        let d = std::env::temp_dir().join(format!("mistique-esc-{}", ulid::Ulid::new()));
        std::fs::create_dir_all(&d).unwrap();
        let (p1, nueva1) = secretos(&d).unwrap();
        let (p2, nueva2) = secretos(&d).unwrap();
        assert!(nueva1 && !nueva2);
        assert_eq!(p1, p2, "la clave persiste entre arranques");
        let admin = &p1.iter().find(|(k, _)| k == "ADMIN_CLAVE").unwrap().1;
        assert_eq!(admin.len(), 14);
        assert!(p1.iter().find(|(k, _)| k == "SESSION_SECRET").unwrap().1.len() >= 32);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(modo(&d.join("secretos.env")), 0o600, "los secretos nacen privados");
            // Un archivo que ya existía legible para todos se cierra al reescribirlo.
            let c = d.join("credenciales.txt");
            std::fs::write(&c, "viejo").unwrap();
            std::fs::set_permissions(&c, std::fs::Permissions::from_mode(0o644)).unwrap();
            escribir_privado(&c, "nuevo").unwrap();
            assert_eq!(modo(&c), 0o600);
            assert_eq!(std::fs::read_to_string(&c).unwrap(), "nuevo");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn aviso_y_qr() {
        let l = Local { red: true, navegador: false, datos: PathBuf::from("/d"), puerto: 8081, admin_nueva: true, ip_red: None };
        let t = aviso(&l, "aaaa-bbbb-cccc", &[("hospital".into(), "hospital-x1y2-z3".into(), "Hospital Valle Alto".into())], false, Some("http://192.168.1.9:8081/entrar"));
        assert!(t.contains("http://127.0.0.1:8081/entrar") && t.contains("http://192.168.1.9:8081/entrar"));
        assert!(t.contains("aaaa-bbbb-cccc") && t.contains("hospital-x1y2-z3") && t.contains("sin llave"));
        assert!(qr_consola("http://192.168.1.9:8081/entrar").lines().count() > 10);
        assert!(!carpeta_datos().as_os_str().is_empty());
    }
}
