<div align="center">
  
# QuickStatic 🚀🦀🔥

The first static site generator built in Rust specifically for [Djot](https://djot.net?utm_source=https://github.com/tonyalaribe/quickstatic) (a more powerful but strict markdown dialect).

</div>

---

## Table of Contents

- [Priorities](#priorities)
- [Installation](#installation)
- [Basic Usage](#basic-usage)
- [Themes and Templates](#themes-and-templates)
- [Multilingual Sites](#multilingual-sites)
- [Repo Activity](#repo-activity)
- [Contributors Guide](#contributors-guide)
- [License](#license)

---

## Priorities 

A QuickStatic site should show the content first, and hide themes or configuration details. We spend more time writing content than editing website templates and configs. We should lean into features in markdown, such as directives and custom attributes, for adding features and components to markdown, instead of supporting MDX. QuickStatic generates static websites and focuses on doing that in a flexible and fast way. This project prioritizes the following tenets:

- Simplicity.
- Stability (few features—and should not change very much).
- Content first. 
- Super flexible markdown, via extended markdown specifications.
- Never support MDX (React in markdown). Instead, depend on markdown directives and the markdown attributes extended spec.
- No asset management or SCSS or LESS or any other automated transpiler support. 
- Build on top of Shopify liquid templates. 
- Prioritize productivity.

## Installation

QuickStatic can be installed (and updated) using the `cargo` command below (if you don't have Rust Cargo installed already, you should read the [Cargo Installation Guide](https://doc.rust-lang.org/cargo/getting-started/installation.html) and install it).

```
cargo install quickstatic
```

## Basic Usage

Some quick tips to note:

- Quickstatic themes should be under `_quickstatic/themes/` directory.
- Quickstatic public or build directory is `quickstatic/public`.
- Everything in the root directory gets copied into the output directory in that order, while markdown files are compiled into HTML files.
- Anything with a `.liquid` extension is executed as a template and the `.liquid` extension is striped. For example, `sitemap.xml.liquid` would be evaluated and become `sitemap.xml`.

<br />

To build the site, kindly run the command below:

```
quickstatic build
```

To watch for changes and continuously rebuild the site, kindly run the command below:

```
quickstatic serve
```

For all options and commands, kindly run the command below:

```
quickstatic --help
```

## Themes and Templates 

QuickStatic themes can be written using the [Shopify liquid templating language](https://github.com/Shopify/liquid/wiki/Liquid-for-Designers). To use any given template file for a particular page, simply reference the template file from the frontmatter. For example:

```markdown
---
title: Page title
layout: themeName/blog/index.liquid
---

Page Content.
```

This is flexible and allows you to reference multiple themes from one QuickStatic site.

> [!TIP]
> 
> All themes exist in the `_quickstatic/themes/` folder and your QuickStatic site comes with a default theme named `default`.

## Multilingual Sites

Content translations follow Hugo and Zola; UI strings follow Shopify themes and Rails. Declare the languages in `quickstatic.yaml`:

```yaml
default_language: en
languages:
  en: { name: English, locale: en }
  es: { name: Español, locale: es }
  pt: { name: Português, locale: pt-BR }
```

**Pages.** A translation sits next to its page with the language before the extension: `pricing/index.es.md` renders to `/es/pricing/`. It uses the same layout as `pricing/index.md`, and when its body is empty it reuses the original body. Its frontmatter is merged onto the original's at any depth: keys it leaves out are inherited, and lists of objects merge item by item (matched by `id`, else by position), so a translation can carry only its text fields while images, links and other structure come from the original. Pages in the default language keep their URLs. Site-relative links in a translated page's HTML point at the translated page when one exists (language-switcher links, which carry `hreflang`, are left alone).

Headings keep stable anchors across languages with an explicit id: `{#install-the-sdk}` on the line above `## Instala el SDK`. Table-of-contents entries use the heading text.

**Strings.** Put UI strings in `_quickstatic/i18n/<lang>.yaml` (nested keys) and read them with the `t` filter. A missing key falls back to the default language, then to the `default:` argument, and the build prints each fallback with its text, which doubles as a translation to-do list:

```liquid
{{ "nav.pricing" | t }}
{{ "cta.start" | t: default: "Start for free" }}
{{ "compare.title" | t: default: "monoscope vs {name}", name: page.name }}
{{ "cart.items" | t: count: 3 }}   {% comment %}picks the zero/one/other form{% endcomment %}
```

Placeholders can be written `{name}` or `{{ name }}`. `lang:` picks another language.

**Template variables.** Each page gets `this.lang`, `this.locale` and `this.translations`, a list of `{lang, locale, name, permalink}` for every language version of the page, default language first. Use them for `<html lang>`, `hreflang` links, sitemaps and language switchers:

```liquid
<html lang="{{ this.locale }}">
{% if this.translations.size > 1 %}{% for tr in this.translations %}
<link rel="alternate" hreflang="{{ tr.locale }}" href="{{ config.base_url }}{{ tr.permalink }}">{% endfor %}{% endif %}
```

Each page also gets `this.translation_key`, the default-language page's permalink, shared by all its translations; use it to compare pages across languages (active menu items, breadcrumbs). `{% assign p = page | in_lang %}` gives any page's entry for the current language (`title`, `permalink`, ...), falling back to the default language, which lets a menu built from default-language pages show translated titles.

`{{ "/pricing/" | lang_url }}` points a link at the current language's version of a page when that page exists, and leaves it unchanged otherwise.

## Repo Activity

![GitHub Repo Statistics](https://repobeats.axiom.co/api/embed/60636255c8698ca8c0651e8bf9045ab48adb0a58.svg "Repobeats analytics image")

## Contributors Guide

1. Fork the repository ([learn how to do this](https://help.github.com/articles/fork-a-repo)).

2. Clone the forked repository like so:

```bash
git clone https://github.com/<your username>/quickstatic.git && cd quickstatic
```

3. Install the required dependencies and configurations.

4. Create a new branch like so:

```bash
git checkout -b <new-branch-name>
```

5. Make your change(s), add tests, and ensure the tests still pass.

6. Push your commit(s) to your fork and create a pull request ([learn how to do this](https://docs.github.com/en/github/collaborating-with-issues-and-pull-requests/creating-a-pull-request)).

7. Well done! Someone will attend to your pull request, provide some feedback, or merge it.

## License

This repository is published under the [MIT](LICENSE) license.
