//! Tipi di dominio puri di GTNH Updater: nessun I/O, nessun runtime async.
//!
//! Ogni tipo valida i propri invarianti nel costruttore: un valore che esiste è valido.

pub mod error;
pub mod hash;
pub mod ids;
pub mod time;

pub use error::ValidationError;
