//! Multilingual sites. Content follows Hugo and Zola: `about.es.md` is the Spanish translation of
//! `about.md` and renders under `/es/`. UI strings follow Shopify: per-language YAML files in
//! `_quickstatic/i18n/` read through the `t` filter, falling back to the default language.
use indexmap::IndexMap;
use liquid_core::parser::{FilterArguments, ParameterReflection};
use liquid_core::{Error, Expression, Filter, FilterReflection, ParseFilter, Result, Runtime};
use liquid_core::{Value, ValueView};
use serde::Serialize;
use serde_yaml::Value as Yaml;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
use std::{fmt, fs, path::Path};

#[derive(Debug, Default)]
pub struct I18n {
    pub default: String,
    pub languages: IndexMap<String, Yaml>,
    strings: HashMap<String, Yaml>,
    // (lang, permalink) of every page outside the default language, for `lang_url`.
    pages: HashSet<(String, String)>,
    // Language of the document being rendered; set per document so partials need no arguments.
    current: RwLock<String>,
    warned: Mutex<BTreeSet<String>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Translation {
    pub lang: String,
    pub locale: String,
    pub name: String,
    pub permalink: String,
    pub title: String,
}

impl I18n {
    pub fn new(default: String, languages: IndexMap<String, Yaml>) -> Self {
        Self {
            current: RwLock::new(default.clone()),
            default,
            languages,
            ..Default::default()
        }
    }

    /// Reads `<dir>/<lang>.yaml` for every configured language.
    pub fn load_strings(&mut self, dir: &Path) -> eyre::Result<()> {
        for lang in self.languages.keys().chain([&self.default]) {
            let file = dir.join(format!("{lang}.yaml"));
            if file.exists() {
                let yaml = serde_yaml::from_str(&fs::read_to_string(&file)?)
                    .map_err(|e| eyre::eyre!("invalid translations in {file:?}: {e}"))?;
                self.strings.insert(lang.clone(), yaml);
            }
        }
        Ok(())
    }

    /// Splits the language suffix off a content path: `./about.es.md` → (`./about.md`, `es`).
    pub fn split_lang(&self, path: &str) -> (String, String) {
        let split = path.rsplit_once('.').and_then(|(stem, ext)| {
            let (base, code) = stem.rsplit_once('.')?;
            (self.languages.contains_key(code) && !base.ends_with('/'))
                .then(|| (format!("{base}.{ext}"), code.to_string()))
        });
        split.unwrap_or_else(|| (path.to_string(), self.default.clone()))
    }

    /// URL prefix of a language: empty for the default language, `/es` otherwise.
    pub fn prefix(&self, lang: &str) -> String {
        if lang == self.default {
            String::new()
        } else {
            format!("/{lang}")
        }
    }

    fn field(&self, lang: &str, key: &str) -> String {
        self.languages
            .get(lang)
            .and_then(|l| l.get(key))
            .and_then(Yaml::as_str)
            .unwrap_or(lang)
            .into()
    }

    pub fn locale(&self, lang: &str) -> String {
        self.field(lang, "locale")
    }

    pub fn translation(&self, lang: &str, permalink: &str, frontmatter: &Yaml) -> Translation {
        let (lang, permalink) = (lang.to_string(), permalink.to_string());
        let title = frontmatter
            .get("title")
            .and_then(Yaml::as_str)
            .unwrap_or_default()
            .into();
        Translation {
            locale: self.locale(&lang),
            name: self.field(&lang, "name"),
            lang,
            permalink,
            title,
        }
    }

    /// Sort key putting the default language first, then the order of `languages`.
    pub fn rank(&self, lang: &str) -> usize {
        if lang == self.default {
            0
        } else {
            self.languages
                .get_index_of(lang)
                .map_or(usize::MAX, |i| i + 1)
        }
    }

    pub fn register_page(&mut self, lang: &str, permalink: &str) {
        if lang != self.default {
            self.pages.insert((lang.into(), permalink.into()));
        }
    }

    pub fn set_current(&self, lang: &str) {
        *self.current.write().unwrap() = lang.into();
    }

    fn current(&self) -> String {
        self.current.read().unwrap().clone()
    }

    /// Points a site-relative URL at its translation when one exists, else returns it unchanged.
    pub fn lang_url(&self, url: &str, lang: &str) -> String {
        if lang == self.default || !url.starts_with('/') || url.starts_with("//") {
            return url.into();
        }
        let (path, rest) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
        let localized = format!("{}{path}", self.prefix(lang));
        let has_ext = path.rsplit('/').next().is_some_and(|s| s.contains('.'));
        let key = if has_ext || localized.ends_with('/') {
            localized.clone()
        } else {
            format!("{localized}/")
        };
        if self.pages.contains(&(lang.into(), key)) {
            format!("{localized}{rest}")
        } else {
            url.into()
        }
    }

    /// Points every site-relative `href` in a page's HTML at its translation, except language
    /// switcher links (those carrying `hreflang`), so links inside translated content stay in `lang`.
    pub fn localize_links(&self, html: &str, lang: &str) -> String {
        if lang == self.default {
            return html.into();
        }
        let mut out = String::with_capacity(html.len());
        let mut rest = html;
        let next = |s: &str| {
            [("href=\"/", '"'), ("href='/", '\'')]
                .into_iter()
                .filter_map(|(pat, q)| s.find(pat).map(|i| (i, q)))
                .min()
        };
        while let Some((i, quote)) = next(rest) {
            let start = i + 6;
            let end = start + rest[start..].find(quote).unwrap_or(0);
            let tag_start = rest[..i].rfind('<').unwrap_or(0);
            let tag_end = end + rest[end..].find('>').unwrap_or(0);
            let url = &rest[start..end];
            out.push_str(&rest[..start]);
            if rest[tag_start..tag_end].contains("hreflang") {
                out.push_str(url);
            } else {
                out.push_str(&self.lang_url(url, lang));
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        out
    }

    fn lookup(&self, lang: &str, key: &str) -> Option<&Yaml> {
        key.split('.')
            .try_fold(self.strings.get(lang)?, |node, k| node.get(k))
            .filter(|node| !node.is_null())
    }

    /// Looks `key` up for `lang`, falling back to the default language with a warning.
    pub fn t(
        &self,
        key: &str,
        lang: &str,
        vars: &[(String, String)],
    ) -> std::result::Result<String, String> {
        let var = |name: &str| {
            vars.iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        let text = match self.lookup(lang, key) {
            Some(node) => form(key, node, var("count"))?,
            None => {
                let text = match (self.lookup(&self.default, key), var("default")) {
                    (Some(node), _) => form(key, node, var("count"))?,
                    (None, Some(text)) => text.to_string(),
                    (None, None) => {
                        return Err(format!(
                        "missing translation `{key}` for `{lang}` and the default language `{}`",
                        self.default
                    ))
                    }
                };
                if lang != self.default
                    && self.warned.lock().unwrap().insert(format!("{lang}:{key}"))
                {
                    eprintln!(
                        "i18n: `{key}` has no `{lang}` translation, using `{}`: {text}",
                        self.default
                    );
                }
                text
            }
        };
        Ok(vars.iter().fold(text, |s, (k, v)| {
            ["{{ ", "{{", "{"]
                .iter()
                .zip([" }}", "}}", "}"])
                .fold(s, |s, (l, r)| s.replace(&format!("{l}{k}{r}"), v))
        }))
    }
}

/// The string at a translation node, choosing the zero/one/other form when `count` is given.
fn form(key: &str, node: &Yaml, count: Option<&str>) -> std::result::Result<String, String> {
    let node = match (node, count) {
        (Yaml::Mapping(forms), Some(n)) => {
            let form = match n {
                "0" if forms.contains_key("zero") => "zero",
                "1" => "one",
                _ => "other",
            };
            forms
                .get(form)
                .ok_or_else(|| format!("translation `{key}` has no `{form}` form"))?
        }
        _ => node,
    };
    match node {
        Yaml::String(s) => Ok(s.clone()),
        Yaml::Number(n) => Ok(n.to_string()),
        Yaml::Bool(b) => Ok(b.to_string()),
        _ => Err(format!(
            "translation `{key}` is a group, not a string (plural groups need `count:`)"
        )),
    }
}

/// Gives a translation what it leaves out of its default-language page's frontmatter, at any depth.
/// Lists of objects merge item by item, matched by `id` when items have one and by position
/// otherwise; items the translation lacks are appended. Other values in the translation win.
pub fn inherit_frontmatter(base: &Yaml, own: &mut Yaml) {
    let id = |y: &Yaml| y.get("id").cloned();
    match (base, own) {
        (Yaml::Mapping(base), Yaml::Mapping(own)) => {
            base.iter().for_each(|(k, v)| match own.get_mut(k) {
                Some(o) => inherit_frontmatter(v, o),
                None => {
                    own.insert(k.clone(), v.clone());
                }
            })
        }
        (Yaml::Sequence(base), Yaml::Sequence(own))
            if base.iter().chain(own.iter()).all(Yaml::is_mapping) =>
        {
            let mut missing = vec![];
            for (i, b) in base.iter().enumerate() {
                let found = match id(b) {
                    Some(bid) => own.iter_mut().find(|o| id(o).as_ref() == Some(&bid)),
                    None => own.get_mut(i).filter(|o| id(o).is_none()),
                };
                match found {
                    Some(o) => inherit_frontmatter(b, o),
                    None => missing.push(b.clone()),
                }
            }
            own.extend(missing);
        }
        (base, own @ Yaml::Null) => *own = base.clone(),
        _ => {}
    }
}

/// `{{ "nav.pricing" | t }}`, `{{ "cart.items" | t: count: 3 }}`, `{{ "hello" | t: name: user, lang: "fr" }}`.
/// Keyword arguments fill `{{ name }}` (Shopify) or `{name}` (ICU) placeholders; `count` also picks the zero/one/other form, and
/// `default:` (as in Rails) is the text used when no language has the key.
#[derive(Clone)]
pub struct T(pub Arc<I18n>);

/// `{% assign p = page | in_lang %}` gives the current language's entry from a document's
/// `translations` (`lang`, `locale`, `name`, `permalink`, `title`), or the default language's.
#[derive(Clone)]
pub struct InLang(pub Arc<I18n>);

/// `{{ "/pricing/" | lang_url }}` gives `/es/pricing/` on Spanish pages when that page exists.
/// An optional argument picks the language: `{{ "/" | lang_url: "fr" }}`.
#[derive(Clone)]
pub struct LangUrl(pub Arc<I18n>);

const T_REFLECTION: Reflection =
    Reflection("t", "Translate a key from _quickstatic/i18n/<lang>.yaml.");
const IN_LANG_REFLECTION: Reflection =
    Reflection("in_lang", "A document's version in the current language.");
const LANG_URL_REFLECTION: Reflection =
    Reflection("lang_url", "Link to a page's translation when it exists.");

struct Reflection(&'static str, &'static str);

impl FilterReflection for Reflection {
    fn name(&self) -> &str {
        self.0
    }
    fn description(&self) -> &str {
        self.1
    }
    fn positional_parameters(&self) -> &'static [ParameterReflection] {
        &[]
    }
    fn keyword_parameters(&self) -> &'static [ParameterReflection] {
        &[]
    }
}

struct Parsed {
    i18n: Arc<I18n>,
    name: &'static str,
    positional: Vec<Expression>,
    keyword: Vec<(String, Expression)>,
}

impl fmt::Debug for Parsed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

impl fmt::Display for Parsed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

fn parse(i18n: &Arc<I18n>, name: &'static str, args: FilterArguments) -> Result<Box<dyn Filter>> {
    let keyword = args.keyword.map(|(k, e)| (k.to_string(), e)).collect();
    Ok(Box::new(Parsed {
        i18n: i18n.clone(),
        name,
        positional: args.positional.collect(),
        keyword,
    }))
}

impl ParseFilter for T {
    fn parse(&self, args: FilterArguments) -> Result<Box<dyn Filter>> {
        parse(&self.0, "t", args)
    }
    fn reflection(&self) -> &dyn FilterReflection {
        &T_REFLECTION
    }
}

impl ParseFilter for LangUrl {
    fn parse(&self, args: FilterArguments) -> Result<Box<dyn Filter>> {
        parse(&self.0, "lang_url", args)
    }
    fn reflection(&self) -> &dyn FilterReflection {
        &LANG_URL_REFLECTION
    }
}

impl ParseFilter for InLang {
    fn parse(&self, args: FilterArguments) -> Result<Box<dyn Filter>> {
        parse(&self.0, "in_lang", args)
    }
    fn reflection(&self) -> &dyn FilterReflection {
        &IN_LANG_REFLECTION
    }
}

impl Filter for Parsed {
    fn evaluate(&self, value: &dyn ValueView, runtime: &dyn Runtime) -> Result<Value> {
        let input = value.to_kstr();
        let mut vars = Vec::new();
        for (k, e) in &self.keyword {
            vars.push((k.clone(), e.evaluate(runtime)?.to_kstr().to_string()));
        }
        let positional_lang = match self.positional.first() {
            Some(e) => Some(e.evaluate(runtime)?.to_kstr().to_string()),
            None => None,
        };
        let keyword_lang = vars
            .iter()
            .find(|(k, _)| k == "lang")
            .map(|(_, v)| v.clone());
        let lang = positional_lang
            .or(keyword_lang)
            .unwrap_or_else(|| self.i18n.current());
        let out = match self.name {
            "t" => self.i18n.t(&input, &lang, &vars).map_err(Error::with_msg)?,
            "in_lang" => {
                let translations = value
                    .as_object()
                    .and_then(|o| o.get("translations"))
                    .and_then(|t| t.as_array())
                    .ok_or_else(|| {
                        Error::with_msg("in_lang expects a document with translations")
                    })?;
                let lang_of = |v: &dyn ValueView| {
                    v.as_object()
                        .and_then(|o| o.get("lang"))
                        .map(|l| l.to_kstr().to_string())
                };
                let pick = translations
                    .values()
                    .find(|v| lang_of(*v).as_deref() == Some(&lang));
                return Ok(pick
                    .or_else(|| translations.first())
                    .map_or(Value::Nil, |v| v.to_value()));
            }
            _ => self.i18n.lang_url(&input, &lang),
        };
        Ok(Value::scalar(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> I18n {
        let languages =
            serde_yaml::from_str("es: { name: Español }\npt: { name: Português, locale: pt-BR }")
                .unwrap();
        let mut i = I18n::new("en".into(), languages);
        i.strings.insert("en".into(), serde_yaml::from_str("nav: { pricing: Pricing }\nhi: Hi {{ name }}\nitems: { one: '{{ count }} item', other: '{{ count }} items' }").unwrap());
        i.strings.insert(
            "es".into(),
            serde_yaml::from_str("nav: { pricing: Precios }\nhi:").unwrap(),
        );
        i.register_page("es", "/es/pricing/");
        i.register_page("es", "/es/");
        i
    }

    #[test]
    fn translations_merge_nested_frontmatter_by_id_or_position() {
        let base: Yaml = serde_yaml::from_str("sections: [{id: a, title: A, shot: x.png, bullets: [{title: B1, icon: i1}, {title: B2, icon: i2}]}, {id: b, title: B, shot: y.png}]\ntags: [one, two]").unwrap();
        let mut own: Yaml = serde_yaml::from_str("sections: [{id: b, title: Be}, {id: a, title: Ah, bullets: [{title: Be1}]}]\ntags: [uno]").unwrap();
        inherit_frontmatter(&base, &mut own);
        let want: Yaml = serde_yaml::from_str("sections: [{id: b, title: Be, shot: y.png}, {id: a, title: Ah, bullets: [{title: Be1, icon: i1}, {title: B2, icon: i2}], shot: x.png}]\ntags: [uno]").unwrap();
        assert_eq!(own, want);
    }

    #[test]
    fn localizes_links_except_language_switchers() {
        let i = site();
        let html = r#"<a href="/pricing/">p</a> <a href='/pricing/#faq'>q</a> <a class="x" href="/blog/">b</a> <a href="/" hreflang="en">English</a> <a href="https://x.com/">x</a>"#;
        assert_eq!(
            i.localize_links(html, "es"),
            r#"<a href="/es/pricing/">p</a> <a href='/es/pricing/#faq'>q</a> <a class="x" href="/blog/">b</a> <a href="/" hreflang="en">English</a> <a href="https://x.com/">x</a>"#
        );
        assert_eq!(i.localize_links(html, "en"), html);
    }

    #[test]
    fn translations_inherit_missing_frontmatter() {
        let base: Yaml = serde_yaml::from_str("title: Pricing\nhero: { a: 1 }").unwrap();
        let mut own: Yaml = serde_yaml::from_str("title: Precios").unwrap();
        inherit_frontmatter(&base, &mut own);
        assert_eq!(
            own,
            serde_yaml::from_str::<Yaml>("title: Precios\nhero: { a: 1 }").unwrap()
        );
        let mut empty = Yaml::Null;
        inherit_frontmatter(&base, &mut empty);
        assert_eq!(empty, base);
    }

    #[test]
    fn splits_language_suffixes() {
        let i = site();
        for (path, neutral, lang) in [
            ("./pricing/index.es.md", "./pricing/index.md", "es"),
            ("./about.pt.md", "./about.md", "pt"),
            ("./pricing/index.md", "./pricing/index.md", "en"),
            ("./notes.de.md", "./notes.de.md", "en"),
            ("./feed.xml.liquid", "./feed.xml.liquid", "en"),
            ("./docs/.es.md", "./docs/.es.md", "en"),
        ] {
            assert_eq!(i.split_lang(path), (neutral.into(), lang.into()), "{path}");
        }
    }

    #[test]
    fn localizes_urls_only_when_a_translation_exists() {
        let i = site();
        for (url, lang, want) in [
            ("/pricing/", "es", "/es/pricing/"),
            ("/pricing", "es", "/es/pricing"),
            ("/pricing/#faq", "es", "/es/pricing/#faq"),
            ("/", "es", "/es/"),
            ("/blog/", "es", "/blog/"),
            ("/pricing/", "pt", "/pricing/"),
            ("/pricing/", "en", "/pricing/"),
            ("https://x.com/pricing/", "es", "https://x.com/pricing/"),
        ] {
            assert_eq!(i.lang_url(url, lang), want, "{url} {lang}");
        }
    }

    #[test]
    fn translates_with_fallback_plurals_and_variables() {
        let i = site();
        let v = |k: &str, s: &str| vec![(k.to_string(), s.to_string())];
        assert_eq!(i.t("nav.pricing", "es", &[]).unwrap(), "Precios");
        assert_eq!(i.t("nav.pricing", "pt", &[]).unwrap(), "Pricing");
        assert_eq!(i.t("hi", "es", &v("name", "Ana")).unwrap(), "Hi Ana");
        assert_eq!(
            i.t(
                "nope",
                "en",
                &[
                    ("default".into(), "{n} of {{ m }}".into()),
                    ("n".into(), "1".into()),
                    ("m".into(), "2".into())
                ]
            )
            .unwrap(),
            "1 of 2"
        );
        assert_eq!(i.t("items", "en", &v("count", "1")).unwrap(), "1 item");
        assert_eq!(i.t("items", "en", &v("count", "3")).unwrap(), "3 items");
        assert!(i.t("nav", "en", &[]).is_err());
        assert!(i.t("nope", "es", &[]).is_err());
        assert_eq!(i.t("nope", "es", &v("default", "Docs")).unwrap(), "Docs");
        assert_eq!(
            i.t("nav.pricing", "es", &v("default", "x")).unwrap(),
            "Precios"
        );
        assert_eq!(i.locale("pt"), "pt-BR");
        assert_eq!(i.locale("es"), "es");
    }
}
