//! The sites that the script of a plugin may ask, as `sites` in its manifest names them.

use std::fmt;
use std::str::FromStr;

use serde::Deserialize;

use crate::home::{is_home, is_number};

/// A host in the internet, or all below one. Asked with https only.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct SiteName {
    /// `*.` stands in front: any host below this one, but not itself.
    below: bool,
    /// In lower case.
    host: String,
    port: u16,
}

impl SiteName {
    /// `host` in lower case.
    pub fn covers(&self, host: &str, port: u16) -> bool {
        let is_host = match self.below {
            true => host
                .strip_suffix(self.host.as_str())
                .and_then(|name| name.strip_suffix('.'))
                .is_some_and(|name| !name.is_empty()),
            false => self.host == host,
        };
        is_host && self.port == port
    }
}

impl FromStr for SiteName {
    type Err = String;

    fn from_str(text: &str) -> Result<SiteName, String> {
        let explain = |problem: &str| Err(format!("`{}`: {problem}", text.escape_debug()));
        let (host, port) = match text.split_once(':') {
            Some((host, port)) => (host, port.parse().ok().filter(|port| *port > 0)),
            None => (text, Some(443)),
        };
        let Some(port) = port else {
            return explain(
                "a site is only its host, like api.example.com or api.example.com:8443",
            );
        };
        let host = host.to_ascii_lowercase();
        let (below, host) = match host.strip_prefix("*.") {
            Some(host) => (true, host),
            None => (false, &*host),
        };
        let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
        let mut labels = host.split('.');
        if !labels.all(|label| !label.is_empty() && label.bytes().all(is_plain)) {
            return explain("a site is only its host, like api.example.com or *.example.com");
        }
        let one = if below { &*format!("a.{host}") } else { host };
        if is_home(one) {
            return explain(
                "a device at home cannot be named here: a person types it into a setting of the \
                 type `address`",
            );
        }
        // Also no number in the place of a name: nobody could tell whose it is.
        let last = host.rsplit('.').next().unwrap_or_default();
        if !host.contains('.') || is_number(last) {
            return explain("this is not the name of a site");
        }
        Ok(SiteName {
            below,
            host: host.to_owned(),
            port,
        })
    }
}

impl TryFrom<String> for SiteName {
    type Error = String;

    fn try_from(text: String) -> Result<SiteName, String> {
        text.parse()
    }
}

impl fmt::Display for SiteName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let below = if self.below { "*." } else { "" };
        write!(f, "{below}{}", self.host)?;
        match self.port {
            443 => Ok(()),
            port => write!(f, ":{port}"),
        }
    }
}
