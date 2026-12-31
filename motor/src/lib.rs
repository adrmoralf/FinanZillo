//! Motor de FinanZillo: base de datos, cifrado, cálculos y sincronización.
//! Lo comparten la app de escritorio y la del iPhone, así los números son
//! los mismos en los dos sitios.

pub mod cifrado;
pub mod colores;
pub mod db;
pub mod demo;
pub mod ledger;
pub mod nomina;
pub mod nube;
pub mod red;
pub mod sync;
pub mod util;
