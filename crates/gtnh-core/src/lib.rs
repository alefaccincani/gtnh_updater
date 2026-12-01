//! Application layer di GTNH Updater. L'unica API pubblica è [`app`]: la TUI non tocca
//! filesystem né rete e usa i tipi del dominio tramite i re-export di `app`.

pub mod app;
mod infra;
