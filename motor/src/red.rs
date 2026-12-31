//! Peticiones JSON para los precios.
//!
//! En el PC se hacen directamente. En el navegador, Yahoo no deja: la web pide
//! las direcciones a través de su propio servidor. Como el cálculo de precios
//! es el mismo código en los dos sitios, en el navegador se repite: cada
//! pasada anota las direcciones que le faltan, la web las trae y se vuelve a
//! intentar hasta que no falta ninguna.

use std::cell::RefCell;
use std::collections::HashMap;

/// Lo que contestó el servidor: código HTTP y cuerpo.
type Reply = (u16, String);

thread_local! {
    static REPLIES: RefCell<HashMap<String, Reply>> = RefCell::new(HashMap::new());
    static MISSING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// De dónde salen las respuestas.
pub enum Agent {
    #[cfg(not(target_arch = "wasm32"))]
    Direct(ureq::Agent),
    /// Solo lo que ya trajo la web (`supply`).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Supplied,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn agent() -> Agent {
    const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) FinanZillo";
    Agent::Direct(ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(8))).user_agent(UA).build().into())
}

#[cfg(target_arch = "wasm32")]
pub fn agent() -> Agent {
    Agent::Supplied
}

/// Guarda la respuesta de una dirección (código 0: sin conexión).
pub fn supply(url: &str, status: u16, body: &str) {
    REPLIES.with_borrow_mut(|r| r.insert(url.to_string(), (status, body.to_string())));
}

/// Direcciones que faltaron desde la última vez.
pub fn take_missing() -> Vec<String> {
    MISSING.with_borrow_mut(std::mem::take)
}

pub fn forget() {
    REPLIES.with_borrow_mut(HashMap::clear);
    MISSING.with_borrow_mut(Vec::clear);
}

fn failure(status: u16) -> String {
    match status {
        404 => "404".into(),
        0 => "Sin conexión con el servidor de precios".into(),
        s => format!("HTTP {s}"),
    }
}

pub fn get_json(agent: &Agent, url: &str) -> Result<serde_json::Value, String> {
    match agent {
        #[cfg(not(target_arch = "wasm32"))]
        Agent::Direct(a) => {
            let mut res = a.get(url).header("Accept", "application/json").call().map_err(|e| match e {
                ureq::Error::StatusCode(c) => failure(c),
                _ => failure(0),
            })?;
            res.body_mut().read_json::<serde_json::Value>().map_err(|e| e.to_string())
        }
        Agent::Supplied => match REPLIES.with_borrow(|r| r.get(url).cloned()) {
            Some((200, body)) => serde_json::from_str(&body).map_err(|e| e.to_string()),
            Some((status, _)) => Err(failure(status)),
            None => {
                MISSING.with_borrow_mut(|m| {
                    if !m.iter().any(|u| u == url) {
                        m.push(url.to_string());
                    }
                });
                Err("pendiente".into())
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anota_lo_que_falta_y_lo_usa_despues() {
        forget();
        let a = Agent::Supplied;
        assert!(get_json(&a, "https://uno").is_err() && get_json(&a, "https://uno").is_err() && get_json(&a, "https://dos").is_err());
        assert_eq!(take_missing(), ["https://uno", "https://dos"]);
        supply("https://uno", 200, r#"{"x":1}"#);
        supply("https://dos", 404, "");
        assert_eq!(get_json(&a, "https://uno").unwrap()["x"], 1);
        assert_eq!(get_json(&a, "https://dos").unwrap_err(), "404");
        assert!(take_missing().is_empty());
    }
}
