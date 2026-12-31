//! La nube de quien usa la app, vista desde el PC: peticiones y archivo base.
//! Lo que viaja va siempre cifrado (`finanzillo_motor::nube`); aquí solo se
//! transportan bytes. Todo lo de red se llama desde otro hilo.

use std::path::PathBuf;
use std::time::Duration;

use finanzillo_motor::sync::Link;
use serde::Deserialize;
use ureq::http::{Method, Request, Response, Uri};

use crate::store;

/// Nombre con el que este aparato sale en la lista (nunca el del equipo).
const NAME: &str = "PC";
const MAX_BYTES: u64 = 17 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    Offline,
    /// Este aparato ya no está enlazado.
    Unlinked,
    Other(String),
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Offline => write!(f, "No hay conexión con tu nube. Revisa la dirección y la conexión."),
            Fail::Unlinked => write!(f, "Este aparato ya no está enlazado"),
            Fail::Other(e) => write!(f, "{e}"),
        }
    }
}

pub struct Reply {
    pub status: u16,
    pub version: i64,
    pub body: Vec<u8>,
}

impl Reply {
    fn json<T: for<'a> Deserialize<'a>>(&self) -> Result<T, Fail> {
        serde_json::from_slice(&self.body).map_err(|_| Fail::Other("Esa dirección no responde como una nube de FinanZillo".into()))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Device {
    pub id: i64,
    pub nombre: String,
    /// Milisegundos desde 1970.
    pub alta: i64,
    pub visto: i64,
    pub yo: bool,
}

/// La dirección escrita a mano, limpia: solo el servidor y siempre con https
/// (http se admite en este mismo equipo, para probar).
pub fn clean_url(text: &str) -> Result<String, String> {
    let t = text.trim();
    let t = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let uri: Uri = t.parse().map_err(|_| "La dirección no es válida")?;
    let (scheme, host) = (uri.scheme_str().unwrap_or(""), uri.host().unwrap_or(""));
    let local = matches!(host, "localhost" | "127.0.0.1");
    let server = uri.authority().map(|a| a.as_str()).unwrap_or("");
    if server.contains('@') || !(local || host.contains('.')) {
        return Err("La dirección no es válida: es algo como finanzillo.tu-usuario.workers.dev".into());
    }
    if scheme != "https" && !(local && scheme == "http") {
        return Err("La dirección tiene que empezar por https://".into());
    }
    Ok(format!("{scheme}://{server}"))
}

/// Una petición. Los errores del servidor llegan con su propio texto.
fn call(url: &str, token: Option<&str>, method: Method, path: &str, headers: &[(&str, String)], body: Option<Vec<u8>>, secs: u64) -> Result<Reply, Fail> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .http_status_as_error(false)
        // El permiso no se manda a otro servidor.
        .max_redirects(0)
        .user_agent("FinanZillo")
        // Lo cifrado no se comprime.
        .accept_encoding("identity")
        .build()
        .into();
    let mut req = Request::builder().method(method).uri(format!("{url}{path}"));
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    let bad = |_| Fail::Other("La dirección no es válida".into());
    let sent: Result<Response<ureq::Body>, ureq::Error> = match body {
        Some(b) => agent.run(req.body(b).map_err(bad)?),
        None => agent.run(req.body(()).map_err(bad)?),
    };
    let mut res = sent.map_err(|_| Fail::Offline)?;
    let status = res.status().as_u16();
    let version = res.headers().get("X-Version").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
    // Las respuestas sin contenido no se leen: con «gzip» puesto fallarían.
    let body = if matches!(status, 204 | 304 | 412) { Vec::new() } else { res.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|_| Fail::Offline)? };
    let reply = Reply { status, version, body };
    match status {
        200..=299 | 304 | 412 => Ok(reply),
        401 => Err(Fail::Unlinked),
        _ => {
            #[derive(Deserialize)]
            struct E {
                error: String,
            }
            Err(Fail::Other(reply.json::<E>().map_or_else(|_| format!("La nube ha respondido {status}"), |e| e.error)))
        }
    }
}

fn json_body(v: serde_json::Value) -> (Vec<(&'static str, String)>, Option<Vec<u8>>) {
    (vec![("Content-Type", "application/json".into())], Some(v.to_string().into_bytes()))
}

// ---------- sincronizar ----------

/// Lo que hay en la nube: 200 con datos, 304 si sigue en `known`, 204 si está vacía.
pub fn get(l: &Link, known: Option<i64>, secs: u64) -> Result<Reply, Fail> {
    let headers: Vec<_> = known.map(|v| ("If-None-Match", format!("\"{v}\""))).into_iter().collect();
    call(&l.url, Some(&l.token), Method::GET, "/api/datos", &headers, None, secs)
}

/// Sube los datos sobre la versión `over`. `None`: otro aparato se adelantó.
pub fn put(l: &Link, over: i64, sealed: &[u8], secs: u64) -> Result<Option<i64>, Fail> {
    #[derive(Deserialize)]
    struct V {
        version: i64,
    }
    let headers = [("If-Match", format!("\"{over}\"")), ("Content-Type", "application/octet-stream".into())];
    let r = call(&l.url, Some(&l.token), Method::PUT, "/api/datos", &headers, Some(sealed.to_vec()), secs)?;
    if r.status == 412 { Ok(None) } else { r.json::<V>().map(|v| Some(v.version)) }
}

// ---------- enlazar ----------

#[derive(Deserialize)]
struct Token {
    token: String,
}

/// ¿Está sin estrenar? Falla si en esa dirección no hay una nube de FinanZillo.
pub fn is_free(url: &str) -> Result<bool, Fail> {
    #[derive(Deserialize)]
    struct S {
        app: String,
        libre: bool,
    }
    let not_ours = || Fail::Other("En esa dirección no hay una nube de FinanZillo".into());
    let s: S = call(url, None, Method::GET, "/api/estado", &[], None, 15).map_err(|e| if e == Fail::Offline { e } else { not_ours() })?.json().map_err(|_| not_ours())?;
    if s.app == "finanzillo" { Ok(s.libre) } else { Err(not_ours()) }
}

/// Permiso para este PC: como primer aparato o con un código de otro.
pub fn join(url: &str, code: Option<&str>) -> Result<String, Fail> {
    let (path, v) = match code {
        None => ("/api/alta", serde_json::json!({ "nombre": NAME })),
        Some(c) => ("/api/enlazar", serde_json::json!({ "nombre": NAME, "codigo": c })),
    };
    let (h, b) = json_body(v);
    call(url, None, Method::POST, path, &h, b, 15)?.json::<Token>().map(|t| t.token)
}

/// Código de un solo uso para otro aparato y hasta cuándo vale (milisegundos).
pub fn new_code(l: &Link) -> Result<(String, i64), Fail> {
    #[derive(Deserialize)]
    struct C {
        codigo: String,
        hasta: i64,
    }
    let (h, b) = json_body(serde_json::json!({}));
    call(&l.url, Some(&l.token), Method::POST, "/api/codigo", &h, b, 15)?.json::<C>().map(|c| (c.codigo, c.hasta))
}

pub fn devices(l: &Link) -> Result<Vec<Device>, Fail> {
    call(&l.url, Some(&l.token), Method::GET, "/api/aparatos", &[], None, 15)?.json()
}

fn delete(l: &Link, path: &str) -> Result<(), Fail> {
    call(&l.url, Some(&l.token), Method::DELETE, path, &[], None, 15).map(|_| ())
}

pub fn remove_device(l: &Link, id: i64) -> Result<(), Fail> {
    delete(l, &format!("/api/aparatos/{id}"))
}

/// Este PC deja de estar enlazado.
pub fn leave(l: &Link) -> Result<(), Fail> {
    delete(l, "/api/yo")
}

/// Borra los datos de la nube y desenlaza todos los aparatos.
pub fn wipe(l: &Link) -> Result<(), Fail> {
    delete(l, "/api/todo")
}

// ---------- base ----------

/// Última copia compartida (cifrada), para saber qué cambió cada aparato.
fn base_file() -> PathBuf {
    store::data_dir().join("nube-base.fzl")
}

/// Vacía si no hay o no se puede leer: entonces se junta como la primera vez.
pub fn read_base() -> Vec<u8> {
    std::fs::read(base_file()).unwrap_or_default()
}

pub fn write_base(packed: &[u8]) -> Result<(), String> {
    if packed.is_empty() {
        let _ = std::fs::remove_file(base_file());
        return Ok(());
    }
    store::write_atomic(&base_file(), packed).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcciones() {
        for (t, want) in [
            ("finanzillo.alguien.workers.dev", "https://finanzillo.alguien.workers.dev"),
            ("  https://finanzillo.alguien.workers.dev/#x ", "https://finanzillo.alguien.workers.dev"),
            ("https://fz.example.com/algo?x=1", "https://fz.example.com"),
            ("http://localhost:8787", "http://localhost:8787"),
        ] {
            assert_eq!(clean_url(t).as_deref(), Ok(want), "{t}");
        }
        for t in ["", "finanzillo", "http://fz.example.com", "https://a@b.com", "ftp://fz.example.com", "hola que tal"] {
            assert!(clean_url(t).is_err(), "{t}");
        }
    }
}
