//! The two languages of the panel (our own texts, `guessed`) and how it writes times and waits.

use std::time::Duration;

use axum::http::{HeaderMap, header};
use jiff::Timestamp;
use jiff::tz::Offset;

/// A language of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lang {
    En,
    Tr,
}

/// The cookie that keeps the chosen language. It holds no secret.
pub(super) const LANG_COOKIE: &str = "panel_lang";

/// Turkish time: UTC+3 the whole year.
const TURKISH_TIME: Offset = Offset::constant(3);

impl Lang {
    /// The text of this language.
    pub(super) const fn of(self, en: &'static str, tr: &'static str) -> &'static str {
        match self {
            Self::En => en,
            Self::Tr => tr,
        }
    }

    /// The code of the page's `lang` and of the cookie.
    pub(super) const fn code(self) -> &'static str {
        self.of("en", "tr")
    }

    pub(super) fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "tr" => Some(Self::Tr),
            _ => None,
        }
    }

    /// The language of a request: the chosen one, else Turkish for a browser that asks for it first,
    /// else English.
    pub(super) fn of_request(headers: &HeaderMap) -> Self {
        if let Some(chosen) = cookie(headers, LANG_COOKIE).and_then(Self::from_code) {
            return chosen;
        }
        let asks_turkish = headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split([',', ';']).next())
            .is_some_and(|first| {
                let first = first.trim();
                first.eq_ignore_ascii_case("tr") || first.eq_ignore_ascii_case("tr-TR")
            });
        if asks_turkish { Self::Tr } else { Self::En }
    }

    /// `at` in Turkish time.
    pub(super) fn time(self, at: Timestamp) -> String {
        let local = TURKISH_TIME.to_datetime(at);
        format!(
            "{:02}.{:02}.{:04} {:02}:{:02} {}",
            local.day(),
            local.month(),
            local.year(),
            local.hour(),
            local.minute(),
            self.of("(UTC+3)", "(TSİ)")
        )
    }

    /// `wait` in whole minutes, or hours from two hours on, rounded up.
    pub(super) fn wait(self, wait: Duration) -> String {
        let minutes = wait.as_secs().div_ceil(60).max(1);
        if minutes < 120 {
            format!("{minutes} {}", self.of("min", "dakika"))
        } else {
            format!("{} {}", minutes.div_ceil(60), self.of("hours", "saat"))
        }
    }
}

/// The value of the cookie `name`.
pub(super) fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(header::HeaderName, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (name.clone(), HeaderValue::from_static(value)))
            .collect()
    }

    #[test]
    fn the_chosen_language_wins_over_the_browsers() {
        let turkish = (header::ACCEPT_LANGUAGE, "tr-TR,tr;q=0.9,en;q=0.8");
        assert_eq!(
            Lang::of_request(&headers(std::slice::from_ref(&turkish))),
            Lang::Tr
        );
        assert_eq!(Lang::of_request(&headers(&[])), Lang::En);
        let german = (header::ACCEPT_LANGUAGE, "de,tr;q=0.5");
        assert_eq!(Lang::of_request(&headers(&[german])), Lang::En);
        let chosen = (header::COOKIE, "other=1; panel_lang=en");
        assert_eq!(Lang::of_request(&headers(&[turkish, chosen])), Lang::En);
        let forged = (header::COOKIE, "panel_lang=<script>");
        assert_eq!(Lang::of_request(&headers(&[forged])), Lang::En);
    }

    #[test]
    fn times_are_turkish_and_waits_are_rounded_up() {
        let at = Timestamp::from_second(1_798_059_840).unwrap();
        assert_eq!(at.to_string(), "2026-12-23T21:04:00Z", "vacuum guard");
        assert_eq!(Lang::En.time(at), "24.12.2026 00:04 (UTC+3)");
        assert_eq!(Lang::Tr.wait(Duration::from_secs(61)), "2 dakika");
        assert_eq!(Lang::En.wait(Duration::from_millis(3)), "1 min");
        assert_eq!(Lang::En.wait(Duration::from_secs(3 * 3_600 + 1)), "4 hours");
    }
}
