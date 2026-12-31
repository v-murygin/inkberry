//! What a plugin may do. Nobody declares it: it is read from the manifest.

use crate::data::Shared;
use crate::home::{Host, host_of};
use crate::manifest::{Manifest, Source};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rights {
    pub sites: Vec<Asks>,
    /// Devices at home, see `Source::is_at_home`.
    pub home: Vec<Asks>,
    pub uses: Vec<Shared>,
    /// It keeps what people write.
    pub writes: bool,
    pub script: bool,
}

/// Several sources of one site are one of these, and so are several of the same address at home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asks {
    /// For a site its host, with a port that is not 443. For a device the whole address as written.
    pub whom: String,
    /// The key of the setting that is the host.
    pub host_from: Option<String>,
    /// The keys of all settings in the address, in its order.
    pub settings: Vec<String>,
    /// Whether the address has the language or the units of the panel.
    pub language: bool,
    pub units: bool,
    /// The shortest time between two questions.
    pub every_minutes: u32,
}

impl Rights {
    pub fn of(manifest: &Manifest) -> Rights {
        let mut rights = Rights {
            uses: manifest.uses.clone(),
            writes: !manifest.inputs.is_empty(),
            script: manifest.script.is_some(),
            ..Rights::default()
        };
        for source in &manifest.sources {
            let all = match source.is_at_home() {
                true => &mut rights.home,
                false => &mut rights.sites,
            };
            let asks = Asks::of(source);
            match all.iter_mut().find(|its| its.whom == asks.whom) {
                Some(its) => its.join(asks),
                None => all.push(asks),
            }
        }
        rights
    }

    /// What `self` has and `before` has not. How often is not compared.
    pub fn beyond(&self, before: &Rights) -> Rights {
        let new = |all: &[Asks], before: &[Asks]| {
            let is_new = |asks: &&Asks| !before.iter().any(|its| its.covers(asks));
            all.iter().filter(is_new).cloned().collect()
        };
        let uses = self.uses.iter().copied();
        Rights {
            sites: new(&self.sites, &before.sites),
            home: new(&self.home, &before.home),
            uses: uses.filter(|its| !before.uses.contains(its)).collect(),
            writes: self.writes && !before.writes,
            script: self.script && !before.script,
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Rights::default()
    }
}

impl Asks {
    fn of(source: &Source) -> Asks {
        let url = &source.url;
        let whom = match source.is_at_home() {
            true => url.clone(),
            false => {
                let after = url.split_once("://").map_or("", |(_, after)| after);
                let place = after.split('/').next().unwrap_or_default();
                place.trim_end_matches(":443").to_ascii_lowercase()
            }
        };
        let mut asks = Asks {
            whom,
            host_from: match host_of(url) {
                Ok(Host::Typed(key)) => Some(key.to_owned()),
                _ => None,
            },
            settings: Vec::new(),
            language: false,
            units: false,
            every_minutes: source.every_minutes,
        };
        for key in source.keys() {
            match key {
                "panel.language" => asks.language = true,
                "panel.units" => asks.units = true,
                key => asks.add(key),
            }
        }
        asks
    }

    fn add(&mut self, key: &str) {
        if self.settings.iter().all(|its| its != key) {
            self.settings.push(key.to_owned());
        }
    }

    fn join(&mut self, other: Asks) {
        other.settings.iter().for_each(|key| self.add(key));
        self.language |= other.language;
        self.units |= other.units;
        self.every_minutes = self.every_minutes.min(other.every_minutes);
    }

    /// Whether whoever has agreed to `self` has agreed to `other`.
    fn covers(&self, other: &Asks) -> bool {
        let mut settings = other.settings.iter();
        self.whom == other.whom
            && settings.all(|key| self.settings.contains(key))
            && (self.language || !other.language)
            && (self.units || !other.units)
    }
}
