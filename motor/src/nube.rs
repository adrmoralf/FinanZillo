//! Lo que va y viene de la nube, siempre cifrado. Lo usan igual el PC y el
//! iPhone; cada uno pone aparte cómo se conecta y dónde guarda la base.

use zeroize::Zeroizing;

use crate::cifrado::{Sealer, StoreError, wipe};
use crate::ledger::Core;
use crate::sync::{Received, pack_base, unpack_base};

type R<T> = Result<T, String>;

/// Señal de «está cifrado con otra contraseña», distinta de cualquier otro fallo.
pub const OTHER_PASSWORD: &str = "clave";

/// Clave con la que siguen cifrados los datos de la nube tras cambiar la
/// contraseña aquí. Se borra en cuanto se suben con la nueva.
const OLD_KEY: &str = "nube_clave";

pub fn store_err(e: StoreError) -> String {
    match e {
        StoreError::WrongPassword => OTHER_PASSWORD.into(),
        e => e.to_string(),
    }
}

pub fn check_password(p: &str) -> R<()> {
    if p.chars().count() < 8 { Err("La contraseña debe tener al menos 8 caracteres".into()) } else { Ok(()) }
}

fn version(core: &Core) -> i64 {
    core.cloud_link().map_or(0, |l| l.version)
}

fn old_key(core: &Core) -> Option<Zeroizing<[u8; 32]>> {
    let hex = Zeroizing::new(core.setting(OLD_KEY)?);
    let mut key = Zeroizing::new([0u8; 32]);
    if hex.len() != 64 {
        return None;
    }
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(key)
}

fn unseal(core: &Core, sealer: &Sealer, bytes: &[u8]) -> R<Zeroizing<Vec<u8>>> {
    match Sealer::open_with_key(bytes, sealer.key_material().0) {
        Err(StoreError::WrongPassword) => match old_key(core) {
            Some(k) => Sealer::open_with_key(bytes, k),
            None => Err(StoreError::WrongPassword),
        },
        r => r,
    }
    .map(|x| x.1)
    .map_err(store_err)
}

/// La base en claro, si hay y sirve.
fn base(core: &Core, sealer: &Sealer, packed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    unpack_base(packed, version(core)).and_then(|b| unseal(core, sealer, b).ok())
}

/// Pasa a cifrar con `new`. Devuelve la base cifrada con ella (vacía si no hay).
fn rekey(core: &mut Core, sealer: &mut Sealer, new: Sealer, packed: &[u8]) -> R<Vec<u8>> {
    let out = match base(core, sealer, packed) {
        Some(b) => pack_base(version(core), &new.seal(&b).map_err(store_err)?),
        None => Vec::new(),
    };
    *sealer = new;
    core.touch();
    Ok(out)
}

/// Contraseña nueva. En la nube se cambia al subir: hasta entonces se recuerda
/// la clave de antes, por si otro aparato sube algo mientras tanto.
pub fn change_password(core: &mut Core, sealer: &mut Sealer, new: &str, packed: &[u8]) -> R<Vec<u8>> {
    check_password(new)?;
    let new = Sealer::new(new).map_err(store_err)?;
    if core.cloud_link().is_some() && core.setting(OLD_KEY).is_none() {
        let hex: String = sealer.key_material().0.iter().map(|b| format!("{b:02x}")).collect();
        core.set_setting(OLD_KEY, &hex)?;
    }
    core.set_cloud_must_send(true)?;
    rekey(core, sealer, new, packed)
}

/// Pasa a usar la contraseña con la que están cifrados los datos de la nube.
pub fn adopt(core: &mut Core, sealer: &mut Sealer, remote: &[u8], password: &str, packed: &[u8]) -> R<Vec<u8>> {
    let (new, _) = Sealer::open(remote, password).map_err(store_err)?;
    rekey(core, sealer, new, packed)
}

/// Junta lo que hay en la nube con lo de aquí. Error `OTHER_PASSWORD` si está
/// cifrado con otra contraseña.
pub fn receive(core: &mut Core, sealer: &Sealer, packed: &[u8], remote: &[u8]) -> R<Received> {
    let remote = unseal(core, sealer, remote)?;
    let base = base(core, sealer, packed);
    let done = core.receive(base.as_ref().map(|b| &b[..]), &remote)?;
    core.apply_pending();
    Ok(done)
}

/// ¿Hay algo que subir?
pub fn pending(core: &Core, sealer: &Sealer, packed: &[u8]) -> R<bool> {
    if core.cloud_must_send() {
        return Ok(true);
    }
    match base(core, sealer, packed) {
        Some(b) => core.changed_since(&b),
        None => Ok(true),
    }
}

/// Lo que se sube, cifrado.
pub fn outgoing(core: &mut Core, sealer: &Sealer) -> R<Vec<u8>> {
    let plain = core.outgoing()?;
    let sealed = sealer.seal(&plain).map_err(store_err);
    wipe(plain);
    sealed
}

/// Lo último ya está en la nube con la contraseña de ahora.
pub fn sent(core: &mut Core) -> R<()> {
    core.set_cloud_must_send(false)?;
    core.remove_setting(OLD_KEY)
}
