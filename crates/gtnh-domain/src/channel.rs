//! Canali di aggiornamento (D2): `Channel { Release, Daily, Experimental }` e `ReleaseKind`.

use crate::error::ValidationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Release,
    Daily,
    Experimental,
}

/// Tipo di una release: associato alla versione disponibile, non al canale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReleaseKind {
    Stable,
    Beta,
    Rc,
}

/// Sottoinsieme di [`Channel`] che ha un manifest DAXXL: un manifest Release è irrappresentabile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NightlyChannel {
    Daily,
    Experimental,
}

impl From<NightlyChannel> for Channel {
    fn from(value: NightlyChannel) -> Self {
        match value {
            NightlyChannel::Daily => Channel::Daily,
            NightlyChannel::Experimental => Channel::Experimental,
        }
    }
}

impl TryFrom<Channel> for NightlyChannel {
    type Error = ValidationError;
    fn try_from(value: Channel) -> Result<Self, Self::Error> {
        match value {
            Channel::Daily => Ok(NightlyChannel::Daily),
            Channel::Experimental => Ok(NightlyChannel::Experimental),
            Channel::Release => Err(ValidationError::NotNightly),
        }
    }
}
