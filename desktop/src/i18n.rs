//! UI texts: the web UI's dictionary (ui/i18n.js, exported to ui/i18n.json by
//! tools/gen-assets.mjs) with the same plural rules and `{var}` filling.
use serde_json::Value;

pub struct I18n {
    dict: Value,
    pub lang: String,
}

impl I18n {
    /// `YTM_LANG` (en, uk, ru); English by default, like the web UI.
    pub fn new() -> Self {
        let dict: Value = serde_json::from_str(include_str!("../ui/i18n.json")).expect("ui/i18n.json");
        let lang = std::env::var("YTM_LANG").ok().filter(|l| dict.get(l).is_some()).unwrap_or_else(|| "en".into());
        Self { dict, lang }
    }

    fn raw(&self, key: &str) -> Option<&Value> {
        self.dict[&self.lang].get(key).or_else(|| self.dict["en"].get(key))
    }

    pub fn t(&self, key: &str) -> String {
        self.raw(key).and_then(Value::as_str).unwrap_or(key).to_string()
    }

    pub fn t_with(&self, key: &str, var: &str, val: &str) -> String {
        self.t(key).replace(&format!("{{{var}}}"), val)
    }

    /// Plural forms: en [one, other]; uk/ru [one, few, many].
    pub fn tn(&self, key: &str, n: u64) -> String {
        let forms = self.raw(key).and_then(Value::as_array);
        let s = match forms {
            Some(f) if !f.is_empty() => f[self.plural_idx(n).min(f.len() - 1)].as_str().unwrap_or(key),
            _ => return self.t_with(key, "n", &n.to_string()),
        };
        s.replace("{n}", &n.to_string())
    }

    fn plural_idx(&self, n: u64) -> usize {
        if self.lang == "en" {
            return if n == 1 { 0 } else { 1 };
        }
        let (m10, m100) = (n % 10, n % 100);
        if m10 == 1 && m100 != 11 {
            0
        } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
            1
        } else {
            2
        }
    }

    /// Intl.NumberFormat(locale, { notation: 'compact', maximumFractionDigits: 1 }).
    pub fn compact(&self, n: u64) -> String {
        let (div, en, uk, ru) = match n {
            0..=999 => return n.to_string(),
            1_000..=999_999 => (1e3, "K", " тис.", " тыс."),
            1_000_000..=999_999_999 => (1e6, "M", " млн", " млн"),
            _ => (1e9, "B", " млрд", " млрд"),
        };
        let v = (n as f64 / div * 10.0).round() / 10.0;
        let num = if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") };
        match self.lang.as_str() {
            "uk" => num.replace('.', ",") + uk,
            "ru" => num.replace('.', ",") + ru,
            _ => num + en,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::I18n;

    #[test]
    fn plurals_and_compact() {
        let mut i = I18n::new();
        i.lang = "en".into();
        assert_eq!(i.tn("tracks", 1), "1 song");
        assert_eq!(i.tn("tracks", 14), "14 songs");
        assert_eq!(i.compact(2_400_000), "2.4M");
        assert_eq!(i.t_with("search.results", "q", "neon"), "Results for “neon”");
        i.lang = "uk".into();
        assert_eq!(i.tn("tracks", 3), "3 треки");
        assert_eq!(i.tn("tracks", 11), "11 треків");
        assert_eq!(i.compact(2_400_000), "2,4 млн");
    }
}
