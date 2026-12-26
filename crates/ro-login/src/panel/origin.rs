//! The panel's own address as browsers write it: what a request must name in `Host`, and a form in
//! `Origin`.

/// The origin of the panel, for example `https://account.example.org`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelOrigin {
    text: String,
    is_https: bool,
}

const HTTPS: &str = "https://";
const HTTP: &str = "http://";

impl PanelOrigin {
    /// The origin `text`: a scheme, a host in lower case and a port unless it is the scheme's own; no
    /// path and no `/` at the end. Plain `http` only for this machine: the panel carries passwords.
    ///
    /// # Errors
    /// What is wrong with it.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let (is_https, host) = match (text.strip_prefix(HTTPS), text.strip_prefix(HTTP)) {
            (Some(host), _) => (true, host),
            (None, Some(host)) => (false, host),
            (None, None) => return Err("it starts with neither https:// nor http://"),
        };
        let allowed = |c: char| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | ':' | '[' | ']')
        };
        if host.is_empty() || !host.chars().all(allowed) {
            return Err("it is not a host name in lower case with an optional port");
        }
        if host.ends_with(if is_https { ":443" } else { ":80" }) {
            return Err("browsers leave the scheme's own port out");
        }
        let name = host
            .rsplit_once(':')
            .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
            .map_or(host, |(name, _)| name);
        if !is_https && !matches!(name, "localhost" | "127.0.0.1" | "[::1]") {
            return Err("plain http is for this machine only (localhost)");
        }
        Ok(Self {
            text: text.to_owned(),
            is_https,
        })
    }

    /// What a request's `Host` must be.
    pub(in crate::panel) fn host(&self) -> &str {
        self.text
            .split_once("://")
            .map_or(self.text.as_str(), |(_, host)| host)
    }

    /// What the `Origin` of a form must be.
    pub(in crate::panel) fn as_str(&self) -> &str {
        &self.text
    }

    /// The panel is reached over TLS.
    pub fn is_https(&self) -> bool {
        self.is_https
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_written_as_browsers_write_it() {
        let live = PanelOrigin::parse("https://account.example.org").unwrap();
        assert_eq!(
            (live.host(), live.is_https()),
            ("account.example.org", true)
        );
        let port = PanelOrigin::parse("https://account.example.org:8443").unwrap();
        assert_eq!(port.host(), "account.example.org:8443");
        for local in [
            "http://localhost:9250",
            "http://127.0.0.1:9250",
            "http://[::1]:9250",
        ] {
            assert!(!PanelOrigin::parse(local).unwrap().is_https(), "{local}");
        }
        for bad in [
            "",
            "account.example.org",
            "https://",
            "https://account.example.org/",
            "https://Account.example.org",
            "https://account.example.org:443",
            "http://localhost:80",
            "http://account.example.org",
            "http://localhost.example.org:9250",
            "https://a b",
        ] {
            assert!(PanelOrigin::parse(bad).is_err(), "{bad}");
        }
    }
}
