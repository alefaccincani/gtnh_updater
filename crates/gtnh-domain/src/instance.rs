//! Descrizione di un'istanza GTNH: dove sta e com'è fatta. La scoperta su disco è nel core.

use crate::error::ValidationError;
use crate::ids::RelPath;
use std::path::{Path, PathBuf};

/// Variante del pack (F28): Java 17+ porta anche `libraries/`, `patches/`, `mmc-pack.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackFlavor {
    Java8,
    Java17Plus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Launcher {
    Prism,
    MultiMc,
    PolyMc,
    AtLauncher,
    Custom,
}

/// Pterodactyl non è previsto finché D11 non è decisa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerHost {
    Generic,
    Amp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Client,
    Server,
}

/// Istanza client: `instance_root` contiene i file del launcher; `game_dir` (es. `.minecraft`)
/// è la cartella del gioco. ATLauncher non ha `game_dir`: mod e config stanno nella radice.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ClientRepr", into = "ClientRepr")]
pub struct ClientInstall {
    instance_root: PathBuf,
    game_dir: Option<RelPath>,
    launcher: Launcher,
    flavor: PackFlavor,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ClientRepr {
    instance_root: PathBuf,
    game_dir: Option<RelPath>,
    launcher: Launcher,
    flavor: PackFlavor,
}

impl ClientInstall {
    pub fn new(
        instance_root: PathBuf,
        game_dir: Option<RelPath>,
        launcher: Launcher,
        flavor: PackFlavor,
    ) -> Result<Self, ValidationError> {
        require_absolute(&instance_root)?;
        if let Some(dir) = &game_dir
            && (dir.segments().count() != 1 || dir.is_reserved())
        {
            return Err(ValidationError::Instance {
                reason: "game_dir deve essere un solo segmento non riservato",
            });
        }
        Ok(Self {
            instance_root,
            game_dir,
            launcher,
            flavor,
        })
    }

    #[must_use]
    pub fn launcher(&self) -> Launcher {
        self.launcher
    }
}

impl TryFrom<ClientRepr> for ClientInstall {
    type Error = ValidationError;
    fn try_from(r: ClientRepr) -> Result<Self, Self::Error> {
        Self::new(r.instance_root, r.game_dir, r.launcher, r.flavor)
    }
}

impl From<ClientInstall> for ClientRepr {
    fn from(c: ClientInstall) -> Self {
        Self {
            instance_root: c.instance_root,
            game_dir: c.game_dir,
            launcher: c.launcher,
            flavor: c.flavor,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ServerRepr", into = "ServerRepr")]
pub struct ServerInstall {
    root: PathBuf,
    host: ServerHost,
    flavor: PackFlavor,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ServerRepr {
    root: PathBuf,
    host: ServerHost,
    flavor: PackFlavor,
}

impl ServerInstall {
    pub fn new(
        root: PathBuf,
        host: ServerHost,
        flavor: PackFlavor,
    ) -> Result<Self, ValidationError> {
        require_absolute(&root)?;
        Ok(Self { root, host, flavor })
    }

    #[must_use]
    pub fn host(&self) -> ServerHost {
        self.host
    }
}

impl TryFrom<ServerRepr> for ServerInstall {
    type Error = ValidationError;
    fn try_from(r: ServerRepr) -> Result<Self, Self::Error> {
        Self::new(r.root, r.host, r.flavor)
    }
}

impl From<ServerInstall> for ServerRepr {
    fn from(s: ServerInstall) -> Self {
        Self {
            root: s.root,
            host: s.host,
            flavor: s.flavor,
        }
    }
}

/// Controllo lessicale, senza I/O.
fn require_absolute(path: &Path) -> Result<(), ValidationError> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(ValidationError::Instance {
            reason: "la radice dell'istanza deve essere un percorso assoluto",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Instance {
    Client(ClientInstall),
    Server(ServerInstall),
}

/// File e cartelle preservati negli update (`FilePreservation.ps1`), relativi al content root.
const SERVER_PRESERVE: &[&str] = &[
    "config/JourneyMapServer",
    "serverutilities",
    "opencomputers",
    "visualprospecting",
    "ops.json",
    "whitelist.json",
    "banned-players.json",
    "banned-ips.json",
    "usercache.json",
    "server.properties",
];

const CLIENT_PRESERVE: &[&str] = &[
    "journeymap",
    "config/journeymap",
    "visualprospecting",
    "TCNodeTracker",
    "saves",
    "schematics",
    "screenshots",
    "shaderpacks",
    "resourcepacks",
    "opencomputers",
    "maps",
    "options.txt",
    "optionsof.txt",
    "optionsnf.txt",
    "servers.dat",
    "localconfig.cfg",
    "BotaniaVars.dat",
    "config/NEI",
    "config/shaders.properties",
    "config/vendingmachine",
];

impl Instance {
    /// Radice protetta dalla transazione: contiene `.gtnh-updater/`.
    #[must_use]
    pub fn txn_root(&self) -> &Path {
        match self {
            Self::Client(c) => &c.instance_root,
            Self::Server(s) => &s.root,
        }
    }

    /// Cartella del gioco relativa a [`Self::txn_root`], se diversa dalla radice.
    #[must_use]
    pub fn content_root_rel(&self) -> Option<&RelPath> {
        match self {
            Self::Client(c) => c.game_dir.as_ref(),
            Self::Server(_) => None,
        }
    }

    #[must_use]
    pub fn flavor(&self) -> PackFlavor {
        match self {
            Self::Client(c) => c.flavor,
            Self::Server(s) => s.flavor,
        }
    }

    #[must_use]
    pub fn target(&self) -> Target {
        match self {
            Self::Client(_) => Target::Client,
            Self::Server(_) => Target::Server,
        }
    }

    /// Percorsi da preservare, relativi a [`Self::txn_root`]. Una voce non valida nelle costanti
    /// è un errore esplicito, non una voce scartata in silenzio.
    pub fn preserve_set(&self) -> Result<Vec<RelPath>, ValidationError> {
        let list = match self.target() {
            Target::Client => CLIENT_PRESERVE,
            Target::Server => SERVER_PRESERVE,
        };
        list.iter()
            .map(|p| RelPath::parse(p))
            .map(|p| {
                p.map(|p| match self.content_root_rel() {
                    Some(root) => root.join(&p),
                    None => p,
                })
            })
            .collect()
    }
}
