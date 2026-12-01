//! Punto d'ingresso di GTNH Updater. In M2 stampa solo la versione.

fn main() {
    println!("gtnh-updater {}", gtnh_core::app::TOOL_VERSION);
}
