//! El motor de FinanZillo para el navegador del iPhone.
//!
//! La web solo pinta: los datos, el cifrado y los cálculos son los mismos que
//! los del PC. Se habla con `llamar(método, JSON)` y, para lo cifrado, con
//! funciones que reciben y devuelven bytes. Los datos en claro no salen de la
//! memoria del motor salvo lo que se va a enseñar.

pub mod api;

use std::cell::RefCell;

use api::App;
use wasm_bindgen::prelude::*;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn js(e: String) -> JsValue {
    JsValue::from_str(&e)
}

fn with<T>(f: impl FnOnce(&mut App) -> Result<T, String>) -> Result<T, JsValue> {
    APP.with_borrow_mut(|a| f(a.as_mut().ok_or("La app está bloqueada")?)).map_err(js)
}

fn put(app: Result<App, String>) -> Result<(), JsValue> {
    let app = app.map_err(js)?;
    APP.with_borrow_mut(|a| *a = Some(app));
    Ok(())
}

/// Datos nuevos, vacíos, con esa contraseña.
#[wasm_bindgen]
pub fn crear(clave: &str) -> Result<(), JsValue> {
    put(App::create(clave))
}

/// Abre un archivo cifrado. Con la contraseña mal, el error es «clave».
#[wasm_bindgen]
pub fn abrir(datos: &[u8], clave: &str) -> Result<(), JsValue> {
    put(App::open(datos, clave))
}

/// Abre con la clave ya derivada (la que guarda Face ID).
#[wasm_bindgen]
pub fn abrir_con_llave(datos: &[u8], llave: &[u8]) -> Result<(), JsValue> {
    put(App::open_with_key(datos, llave))
}

#[wasm_bindgen]
pub fn bloquear() {
    APP.with_borrow_mut(|a| *a = None);
}

/// El archivo cifrado, para guardarlo en este aparato.
#[wasm_bindgen]
pub fn guardar() -> Result<Vec<u8>, JsValue> {
    with(App::sealed)
}

/// La clave derivada, para envolverla con Face ID.
#[wasm_bindgen]
pub fn llave() -> Result<Vec<u8>, JsValue> {
    with(|a| Ok(a.key()))
}

/// Cambia la contraseña. Devuelve la base cifrada con la nueva (vacía si no hay).
#[wasm_bindgen]
pub fn cambiar_clave(actual: &str, nueva: &str, base: &[u8]) -> Result<Vec<u8>, JsValue> {
    with(|a| a.change_password(actual, nueva, base))
}

/// Junta lo que hay en la nube con lo de aquí. Error «clave» si está cifrado
/// con otra contraseña.
#[wasm_bindgen]
pub fn recibir(base: &[u8], remoto: &[u8]) -> Result<String, JsValue> {
    with(|a| a.receive(base, remoto))
}

/// Pasa a usar la contraseña con la que están cifrados los datos de la nube.
/// Devuelve la base cifrada con ella.
#[wasm_bindgen]
pub fn adoptar(remoto: &[u8], clave: &str, base: &[u8]) -> Result<Vec<u8>, JsValue> {
    with(|a| a.adopt(remoto, clave, base))
}

/// ¿Hay algo que subir?
#[wasm_bindgen]
pub fn pendiente(base: &[u8]) -> Result<bool, JsValue> {
    with(|a| a.pending(base))
}

/// Lo que se sube, cifrado.
#[wasm_bindgen]
pub fn enviar() -> Result<Vec<u8>, JsValue> {
    with(App::outgoing)
}

/// Lo último visto en la nube, listo para guardarlo como base de la próxima
/// comparación (lleva dentro la versión a la que corresponde).
#[wasm_bindgen]
pub fn hacer_base(version: f64, datos: &[u8]) -> Vec<u8> {
    finanzillo_motor::sync::pack_base(version as i64, datos)
}

/// Consultas y cambios, en JSON.
#[wasm_bindgen]
pub fn llamar(metodo: &str, datos: &str) -> Result<String, JsValue> {
    with(|a| a.call(metodo, datos))
}

/// Nóminas de un PDF. No necesita la app abierta: se llama en un hilo aparte,
/// porque un PDF raro puede tirar el motor.
#[wasm_bindgen]
pub fn leer_pdf(pdf: &[u8], formatos: &str) -> Result<String, JsValue> {
    api::read_pdf(pdf, formatos).map_err(js)
}
