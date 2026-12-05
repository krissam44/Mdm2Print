//! Conversion Markdown -> HTML, HTML -> PDF (via Edge/Chrome sans fenêtre) et impression.
//!
//! Règles reprises de md2html.py / md2pdf.py (voir MECHANICS.md) : Markdown CommonMark avec
//! tableaux et texte barré, HTML brut affiché tel quel, ancres de titres façon GitHub, feuille
//! de style GitHub (clair / sombre / auto), réglages d'impression et numéros de page.

use pulldown_cmark::{html, CodeBlockKind, CowStr, Event, HeadingLevel, Options as MdOptions, Parser, Tag, TagEnd};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutputKind {
    Html,
    Pdf,
    Both,
}

impl OutputKind {
    pub fn wants_html(self) -> bool {
        matches!(self, OutputKind::Html | OutputKind::Both)
    }
    pub fn wants_pdf(self) -> bool {
        matches!(self, OutputKind::Pdf | OutputKind::Both)
    }
    pub fn key(self) -> &'static str {
        match self {
            OutputKind::Html => "html",
            OutputKind::Pdf => "pdf",
            OutputKind::Both => "both",
        }
    }
    pub fn from_key(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "html" => Some(OutputKind::Html),
            "pdf" => Some(OutputKind::Pdf),
            "both" | "les2" | "tous" | "all" => Some(OutputKind::Both),
            _ => None,
        }
    }
}

/// Thèmes de md2html.py `build_css` (light / dark / auto), plus une variante justifiée.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Clair,
    Sombre,
    Auto,
    Document,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Clair, Theme::Sombre, Theme::Auto, Theme::Document];
    pub fn label(self) -> &'static str {
        match self {
            Theme::Clair => "Clair",
            Theme::Sombre => "Sombre",
            Theme::Auto => "Auto (suit le système)",
            Theme::Document => "Clair justifié",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Theme::Clair => "light",
            Theme::Sombre => "dark",
            Theme::Auto => "auto",
            Theme::Document => "document",
        }
    }
    pub fn from_key(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "clair" | "light" => Some(Theme::Clair),
            "sombre" | "dark" => Some(Theme::Sombre),
            "auto" => Some(Theme::Auto),
            "document" | "justifie" | "justifié" => Some(Theme::Document),
            _ => None,
        }
    }
}

/// Formats de page de md2pdf.py `--format` (« A4, Letter, A3… »).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageSize {
    A4,
    A3,
    A5,
    Letter,
    Legal,
}

impl PageSize {
    pub const ALL: [PageSize; 5] = [PageSize::A4, PageSize::A3, PageSize::A5, PageSize::Letter, PageSize::Legal];
    pub fn label(self) -> &'static str {
        match self {
            PageSize::A4 => "A4",
            PageSize::A3 => "A3",
            PageSize::A5 => "A5",
            PageSize::Letter => "Letter",
            PageSize::Legal => "Legal",
        }
    }
    pub fn from_key(s: &str) -> Option<Self> {
        PageSize::ALL.into_iter().find(|p| p.label().eq_ignore_ascii_case(s))
    }
}

#[derive(Clone, Debug)]
pub struct ConvertOptions {
    pub output: OutputKind,
    pub theme: Theme,
    pub toc: bool,
    pub page: PageSize,
    pub landscape: bool,
    /// Marges haut et bas (mm).
    pub margin_v_mm: u32,
    /// Marges gauche et droite (mm).
    pub margin_h_mm: u32,
    /// Numéros de page « n / total » dans le PDF (md2pdf.py : actifs sauf --no-numbers).
    pub page_numbers: bool,
    /// Titre du document (md2pdf.py --title) ; sinon le premier titre « # ».
    pub title: Option<String>,
    pub custom_css: Option<PathBuf>,
    /// None = à côté du fichier source.
    pub out_dir: Option<PathBuf>,
    /// Intègre les polices de repli (DejaVu) dans le HTML produit. Toujours fait pour le PDF,
    /// l'aperçu et l'impression.
    pub embed_fonts: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            output: OutputKind::Pdf,
            // md2pdf.py --theme : clair par défaut, « plus adapté à l'impression ».
            theme: Theme::Clair,
            toc: false,
            page: PageSize::A4,
            landscape: false,
            margin_v_mm: 12,
            margin_h_mm: 16,
            page_numbers: true,
            title: None,
            custom_css: None,
            out_dir: None,
            embed_fonts: true,
        }
    }
}

pub fn is_markdown(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("md" | "markdown" | "mdown" | "mkd" | "mkdn")
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Ancre façon GitHub (md2html.py `slugify`) : minuscules, on garde lettres, chiffres, `_`, `-`
/// et espaces, puis chaque espace devient un tiret. Les accents sont conservés.
fn slugify(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Texte source d'un titre, comme `inline.content` de markdown-it : sans les `#` d'ouverture
/// et de fermeture (titre « # ») ou sans la ligne de soulignement (titre souligné).
fn heading_source(raw: &str) -> String {
    let raw = raw.trim_end_matches(['\n', '\r']);
    let t = raw.trim_start();
    if t.starts_with('#') {
        let rest = t.trim_start_matches('#').trim();
        let without_close = rest.trim_end_matches('#');
        if without_close.is_empty() || without_close.ends_with([' ', '\t']) {
            without_close.trim().to_string()
        } else {
            rest.to_string()
        }
    } else {
        let mut lines: Vec<&str> = raw.lines().collect();
        lines.pop();
        lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n")
    }
}

/// Titre du document (md2html.py `convert`) : premier `# titre`, sans `*`, `_` ni `` ` ``,
/// sinon « Document ».
fn find_title(text: &str) -> String {
    for line in text.lines() {
        let Some(rest) = line.strip_prefix('#') else { continue };
        if !rest.starts_with(|c: char| c.is_whitespace()) {
            continue;
        }
        let t = rest.trim().trim_end_matches('#').trim_end();
        if !t.is_empty() {
            return t.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
        }
    }
    "Document".to_string()
}

/// markdown-it `validateLink` : refuse javascript:, vbscript:, file: et data: (sauf images).
fn safe_url(url: &str) -> bool {
    let u: String = url.trim().chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_ascii_lowercase();
    if u.starts_with("data:") {
        return ["data:image/gif;", "data:image/png;", "data:image/jpeg;", "data:image/webp;"].iter().any(|p| u.starts_with(p));
    }
    !(u.starts_with("javascript:") || u.starts_with("vbscript:") || u.starts_with("file:"))
}

fn level_num(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

pub struct Rendered {
    pub title: String,
    pub body: String,
    pub toc: Vec<(u8, String, String)>,
}

/// Markdown -> fragment HTML, avec des ancres sur les titres (md2html.py `make_parser`,
/// `add_heading_ids`, `convert`).
#[cfg(test)]
pub fn render_markdown(src: &str) -> Rendered {
    render_markdown_ext(src, None)
}

/// Taille maximale d'une image intégrée à la page.
const MAX_INLINE_IMAGE: u64 = 25 * 1024 * 1024;

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Image locale (chemin relatif ou absolu, sans schéma) -> URL data:, pour que le navigateur
/// n'ait aucun fichier à lire lui-même (Chromium en snap ne voit ni /media ni /mnt).
fn inline_image(dest: &str, base: &Path) -> Option<String> {
    let d = dest.split(['?', '#']).next().unwrap_or("").trim();
    let colon = d.find(':');
    let slash = d.find('/').unwrap_or(d.len());
    // Un schéma (http:, data:…) sauf une lettre de lecteur Windows (C:/…).
    if matches!(colon, Some(c) if c < slash && c != 1) || d.is_empty() || d.starts_with("//") {
        return None;
    }
    let rel = percent_decode(d);
    let path = base.join(&rel);
    let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        _ => return None,
    };
    if fs::metadata(&path).ok()?.len() > MAX_INLINE_IMAGE {
        return None;
    }
    let data = fs::read(&path).ok()?;
    Some(format!("data:{mime};base64,{}", crate::fonts::base64(&data)))
}

/// Comme `render_markdown` ; avec `inline_images`, les images locales relatives à ce dossier
/// sont intégrées à la page.
pub fn render_markdown_ext(src: &str, inline_images: Option<&Path>) -> Rendered {
    let text = src.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    // CommonMark + tableaux + texte barré, comme make_parser().
    let mut opts = MdOptions::empty();
    opts.insert(MdOptions::ENABLE_TABLES);
    opts.insert(MdOptions::ENABLE_STRIKETHROUGH);

    let mut events: Vec<Event> = Vec::new();
    let mut toc = Vec::new();
    let mut seen = std::collections::HashMap::<String, u32>::new();
    let mut heading: Option<(HeadingLevel, String)> = None;
    let mut heading_events: Vec<Event> = Vec::new();
    let mut heading_text = String::new();
    // Bloc de code en cours : (info du bloc, texte).
    let mut code_block: Option<(String, String)> = None;

    for (ev, range) in Parser::new_ext(&text, opts).into_offset_iter() {
        // "html": False : le HTML brut est affiché comme du texte.
        let ev = match ev {
            Event::Html(s) | Event::InlineHtml(s) => Event::Text(s),
            // Liens dangereux neutralisés, comme validateLink de markdown-it.
            Event::Start(Tag::Link { link_type, dest_url, title, id }) if !safe_url(&dest_url) => {
                Event::Start(Tag::Link { link_type, dest_url: CowStr::from("#"), title, id })
            }
            Event::Start(Tag::Image { link_type, dest_url, title, id })
                if inline_images.is_some_and(|b| inline_image(&dest_url, b).is_some()) =>
            {
                let data = inline_image(&dest_url, inline_images.unwrap()).unwrap_or_default();
                Event::Start(Tag::Image { link_type, dest_url: CowStr::from(data), title, id })
            }
            Event::Start(Tag::Image { link_type, dest_url, title, id }) if !safe_url(&dest_url) => {
                Event::Start(Tag::Image { link_type, dest_url: CowStr::from(""), title, id })
            }
            other => other,
        };
        if let Some((level, raw)) = &heading {
            match ev {
                Event::End(TagEnd::Heading(_)) => {
                    let mut slug = slugify(raw);
                    if slug.is_empty() {
                        slug = "section".into();
                    }
                    let n = seen.entry(slug.clone()).or_insert(0);
                    let id = if *n == 0 { slug.clone() } else { format!("{slug}-{n}") };
                    *n += 1;
                    let mut inner = String::new();
                    html::push_html(&mut inner, heading_events.drain(..));
                    let lvl = level_num(*level);
                    events.push(Event::Html(CowStr::from(format!("<h{lvl} id=\"{}\">{inner}</h{lvl}>\n", escape(&id)))));
                    toc.push((lvl, heading_text.trim().to_string(), id));
                    heading_text.clear();
                    heading = None;
                }
                other => {
                    if let Event::Text(t) | Event::Code(t) = &other {
                        heading_text.push_str(t);
                    }
                    heading_events.push(other);
                }
            }
            continue;
        }
        if let Some((_, code)) = &mut code_block {
            match ev {
                Event::End(TagEnd::CodeBlock) => {
                    let (info, code) = code_block.take().unwrap();
                    events.push(Event::Html(CowStr::from(crate::highlight::code_block(&code, &info))));
                }
                Event::Text(t) => code.push_str(&t),
                _ => {}
            }
            continue;
        }
        match ev {
            Event::Start(Tag::Heading { level, .. }) => heading = Some((level, heading_source(&text[range]))),
            Event::Start(Tag::CodeBlock(kind)) => {
                let info = match kind {
                    CodeBlockKind::Fenced(i) => i.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                code_block = Some((info, String::new()));
            }
            other => events.push(other),
        }
    }

    let mut body = String::new();
    html::push_html(&mut body, events.into_iter());
    Rendered { title: find_title(&text), body, toc }
}

// md2html.py LIGHT / DARK / CSS_BODY, police remplacée par Verdana à la demande de la personne.
const LIGHT: &str = "
  --fg: #1f2328; --fg-muted: #59636e; --bg: #ffffff; --border: #d1d9e0;
  --border-muted: #d1d9e0b3; --code-bg: #f6f8fa; --inline-code-bg: #818b981f;
  --link: #0969da; --table-alt: #f6f8fa;
  --t-comment: #59636e; --t-keyword: #cf222e; --t-string: #0a3069;
  --t-number: #0550ae; --t-func: #8250df; --t-class: #953800;
  --t-const: #0550ae; --t-tag: #116329; --t-op: #cf222e; --t-deco: #8250df;
";

const DARK: &str = "
  --fg: #f0f6fc; --fg-muted: #9198a1; --bg: #0d1117; --border: #3d444d;
  --border-muted: #3d444db3; --code-bg: #151b23; --inline-code-bg: #656c7633;
  --link: #4493f8; --table-alt: #151b23;
  --t-comment: #9198a1; --t-keyword: #ff7b72; --t-string: #a5d6ff;
  --t-number: #79c0ff; --t-func: #d2a8ff; --t-class: #ffa657;
  --t-const: #79c0ff; --t-tag: #7ee787; --t-op: #ff7b72; --t-deco: #d2a8ff;
";

const CSS_BODY: &str = r#"
* { box-sizing: border-box; }
body {
  margin: 0; background: var(--bg); color: var(--fg);
  font-family: Verdana, "md2print Sans", "DejaVu Sans", "Bitstream Vera Sans", Geneva, Tahoma, sans-serif,
               "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji";
  font-size: 16px; line-height: 1.5; word-wrap: break-word;
}
.markdown-body { max-width: 980px; margin: 0 auto; padding: 32px 30px 64px; }
@media (max-width: 767px) { .markdown-body { padding: 16px; } }

.markdown-body > *:first-child { margin-top: 0 !important; }
.markdown-body > *:last-child  { margin-bottom: 0 !important; }

h1, h2, h3, h4, h5, h6 { margin-top: 24px; margin-bottom: 16px; font-weight: 600; line-height: 1.25; }
h1 { font-size: 2em;    padding-bottom: .3em; border-bottom: 1px solid var(--border-muted); }
h2 { font-size: 1.5em;  padding-bottom: .3em; border-bottom: 1px solid var(--border-muted); }
h3 { font-size: 1.25em; }
h4 { font-size: 1em; }
h5 { font-size: .875em; }
h6 { font-size: .85em; color: var(--fg-muted); }

p, blockquote, ul, ol, dl, table, pre, details { margin-top: 0; margin-bottom: 16px; }
strong { font-weight: 600; }
a { color: var(--link); text-decoration: none; }
a:hover { text-decoration: underline; }
hr { height: .25em; padding: 0; margin: 24px 0; background: var(--border); border: 0; }

blockquote { padding: 0 1em; color: var(--fg-muted); border-left: .25em solid var(--border); }
blockquote > :first-child { margin-top: 0; }
blockquote > :last-child  { margin-bottom: 0; }

ul, ol { padding-left: 2em; }
li { margin-top: 0; }
li + li { margin-top: .25em; }
li > p { margin-top: 16px; }
li > ul, li > ol { margin-top: 0; margin-bottom: 0; }

code, pre { font-family: Consolas, "Cascadia Mono", "md2print Mono", "DejaVu Sans Mono", "Liberation Mono", monospace; }
code { padding: .2em .4em; margin: 0; font-size: 85%; white-space: break-spaces;
       background: var(--inline-code-bg); border-radius: 6px; }
pre { padding: 16px; overflow: auto; font-size: 85%; line-height: 1.45;
      background: var(--code-bg); border-radius: 6px; }
pre code { padding: 0; margin: 0; font-size: 100%; white-space: pre; background: transparent; border: 0;
           word-break: normal; }

table { display: block; width: max-content; max-width: 100%; overflow: auto; border-spacing: 0;
        border-collapse: collapse; }
th, td { padding: 6px 13px; border: 1px solid var(--border); }
th { font-weight: 600; }
tr { background: var(--bg); border-top: 1px solid var(--border-muted); }
tr:nth-child(2n) { background: var(--table-alt); }
img { max-width: 100%; }

/* Coloration syntaxique (classes Pygments, md2html.py CSS_BODY) */
.c, .c1, .cm, .cp, .cs, .ch, .cpf { color: var(--t-comment); }
.k, .kc, .kd, .kn, .kp, .kr, .kt, .ow { color: var(--t-keyword); }
.s, .s1, .s2, .sa, .sb, .sc, .sd, .se, .sh, .si, .sx, .sr, .ss { color: var(--t-string); }
.m, .mb, .mf, .mh, .mi, .mo, .il { color: var(--t-number); }
.nf, .fm, .nx { color: var(--t-func); }
.nc, .nn, .ne { color: var(--t-class); }
.no, .bp, .nb { color: var(--t-const); }
.nt { color: var(--t-tag); }
.nd { color: var(--t-deco); }
.o { color: var(--t-op); }
.nl, .na { color: var(--t-number); }
.err { color: var(--t-keyword); }

nav.toc { border: 1px solid var(--border); border-radius: 6px; padding: 10px 18px; margin: 0 0 24px; background: var(--table-alt); }
nav.toc strong { display: block; margin-bottom: .3em; }
nav.toc ul { list-style: none; margin: 0; padding: 0; }
nav.toc li + li { margin-top: .15em; }
nav.toc .t2 { padding-left: 1.2em; } nav.toc .t3 { padding-left: 2.4em; } nav.toc .t4 { padding-left: 3.6em; }
nav.toc .t5, nav.toc .t6 { padding-left: 4.8em; }
"#;

/// Variante « Clair justifié » (ajout de cette version, pas dans l'original).
const CSS_JUSTIFIED: &str = "
.markdown-body p, .markdown-body li { text-align: justify; hyphens: auto; }
h1 { text-align: center; }
";

/// md2pdf.py PRINT_CSS : ajustements propres à l'impression.
const PRINT_CSS: &str = "
body { font-size: 11pt; }
.markdown-body { max-width: none; padding: 0; }
h1, h2, h3, h4, h5, h6 { break-after: avoid; page-break-after: avoid; }
pre, blockquote, tr, img { break-inside: avoid; page-break-inside: avoid; }
pre { white-space: pre-wrap; word-break: break-word; }
pre code { white-space: pre-wrap; }
table { display: table; width: 100%; }
a { color: inherit; }
* { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
";

/// md2html.py `build_css`.
fn theme_css(theme: Theme) -> String {
    match theme {
        Theme::Clair => format!(":root {{{LIGHT}}}\nhtml {{ color-scheme: light; }}\n"),
        Theme::Document => format!(":root {{{LIGHT}}}\nhtml {{ color-scheme: light; }}\n{CSS_JUSTIFIED}"),
        Theme::Sombre => format!(":root {{{DARK}}}\nhtml {{ color-scheme: dark; }}\n"),
        Theme::Auto => format!(
            ":root {{{LIGHT}}}\n@media (prefers-color-scheme: dark) {{ :root {{{DARK}}} }}\nhtml {{ color-scheme: light dark; }}\n"
        ),
    }
}

/// Format et marges de page (md2pdf.py `page.pdf(format=…, margin=…)`).
fn page_css(o: &ConvertOptions) -> String {
    format!(
        "@page{{size:{} {};margin:{}mm {}mm}}\n",
        o.page.label(),
        if o.landscape { "landscape" } else { "portrait" },
        o.margin_v_mm,
        o.margin_h_mm
    )
}

/// Chemin absolu, sans le préfixe \\?\ que les navigateurs refusent.
pub fn absolute(path: &Path) -> PathBuf {
    let p = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) => PathBuf::from(rest),
        None => p,
    }
}

pub fn file_url(path: &Path) -> String {
    let abs = absolute(path);
    let mut s = abs.to_string_lossy().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/UNC/") {
        s = format!("//{rest}");
    } else if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    }
    let mut out = String::from(if s.starts_with("//") { "file:" } else if s.starts_with('/') { "file://" } else { "file:///" });
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Document HTML complet (md2html.py PAGE). `base_dir` : dossier des images relatives quand le
/// HTML est écrit ailleurs. `for_print` ajoute PRINT_CSS et le format de page (PDF, impression).
pub fn build_html(md_path: &Path, o: &ConvertOptions, base_dir: Option<&Path>, auto_print: bool, for_print: bool) -> Result<String, String> {
    let bytes = fs::read(md_path).map_err(|e| format!("lecture impossible : {e}"))?;
    let src = String::from_utf8_lossy(&bytes);
    // PDF, aperçu et impression : images locales intégrées (le navigateur peut ne pas avoir
    // accès au dossier du fichier).
    let inline = if for_print || auto_print || base_dir.is_some() { md_path.parent() } else { None };
    let r = render_markdown_ext(&src, inline);
    let title = o.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or(r.title.clone());

    let mut css = String::new();
    if for_print || o.embed_fonts {
        css.push_str(crate::fonts::font_face_css());
    }
    css.push_str(&theme_css(o.theme));
    css.push_str(CSS_BODY);
    if for_print {
        css.push_str(PRINT_CSS);
        css.push_str(&page_css(o));
    }
    if let Some(p) = &o.custom_css {
        match fs::read_to_string(p) {
            Ok(c) => {
                css.push_str("\n/* CSS personnalisé */\n");
                css.push_str(&c);
            }
            Err(e) => return Err(format!("feuille de style {} illisible : {e}", p.display())),
        }
    }

    let mut doc = String::new();
    doc.push_str("<!DOCTYPE html>\n<html lang=\"fr\">\n<head>\n<meta charset=\"utf-8\">\n");
    doc.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    if let Some(b) = base_dir {
        let mut url = file_url(b);
        if !url.ends_with('/') {
            url.push('/');
        }
        doc.push_str(&format!("<base href=\"{}\">\n", escape(&url)));
    }
    doc.push_str(&format!("<title>{}</title>\n<style>{}</style>\n", escape(&title), css));
    if auto_print {
        doc.push_str("<script>window.addEventListener('load',function(){setTimeout(function(){window.print()},400)});</script>\n");
    }
    doc.push_str("</head>\n<body>\n<article class=\"markdown-body\">\n");
    if o.toc && r.toc.len() > 1 {
        doc.push_str("<nav class=\"toc\"><strong>Table des matières</strong><ul>\n");
        for (lvl, text, id) in &r.toc {
            doc.push_str(&format!("<li class=\"t{lvl}\"><a href=\"#{}\">{}</a></li>\n", escape(id), escape(text)));
        }
        doc.push_str("</ul></nav>\n");
    }
    doc.push_str(&r.body);
    doc.push_str("</article>\n</body>\n</html>\n");
    Ok(doc)
}

// ---------------------------------------------------------------- moteur PDF

pub fn find_browser() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("MD2PDF_BROWSER") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut cands: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        for var in ["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"] {
            if let Ok(base) = std::env::var(var) {
                let b = PathBuf::from(base);
                cands.push(b.join(r"Microsoft\Edge\Application\msedge.exe"));
                cands.push(b.join(r"Google\Chrome\Application\chrome.exe"));
                cands.push(b.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
                cands.push(b.join(r"Chromium\Application\chrome.exe"));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        cands.push("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
        cands.push("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into());
        cands.push("/Applications/Chromium.app/Contents/MacOS/Chromium".into());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for n in [
            "microsoft-edge",
            "microsoft-edge-stable",
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "brave-browser",
        ] {
            for d in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
                cands.push(Path::new(d).join(n));
            }
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

pub fn browser_name(p: &Path) -> String {
    let s = p.to_string_lossy().to_ascii_lowercase();
    if s.contains("edge") {
        "Microsoft Edge".into()
    } else if s.contains("brave") {
        "Brave".into()
    } else if s.contains("chromium") {
        "Chromium".into()
    } else {
        "Google Chrome".into()
    }
}

fn temp_path(stem: &str, ext: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let safe: String = stem.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(40).collect();
    std::env::temp_dir().join(format!("md2print_{}_{}_{}.{}", std::process::id(), n, safe, ext))
}

/// Linux : nom du snap quand le navigateur est un paquet snap (Chromium d'Ubuntu), lancé
/// directement (/snap/bin/…) ou par un script d'emballage (/usr/bin/chromium-browser).
fn snap_name(browser: &Path) -> Option<String> {
    if !cfg!(all(unix, not(target_os = "macos"))) {
        return None;
    }
    if let Ok(rest) = browser.strip_prefix("/snap/bin") {
        return rest.to_str().map(|s| s.split('.').next().unwrap_or(s).to_string());
    }
    if fs::metadata(browser).map(|m| m.len() > 64 * 1024).unwrap_or(true) {
        return None; // un vrai exécutable, pas un script
    }
    let text = String::from_utf8_lossy(&fs::read(browser).ok()?).into_owned();
    let start = text.find("/snap/bin/")? + "/snap/bin/".len();
    let name: String = text[start..].chars().take_while(|c| c.is_alphanumeric() || *c == '-').collect();
    (!name.is_empty()).then_some(name)
}

/// Dossier de travail lisible par le navigateur : un snap a son propre /tmp et ne voit pas
/// celui du système, on passe donc par ~/snap/<nom>/common.
fn browser_work_dir(browser: &Path) -> PathBuf {
    if let (Some(name), Some(home)) = (snap_name(browser), std::env::var_os("HOME")) {
        let dir = PathBuf::from(home).join("snap").join(name).join("common").join("md2print");
        if fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    std::env::temp_dir()
}

/// Imprime `html` en PDF dans `pdf` avec le navigateur sans fenêtre.
fn html_to_pdf(browser: &Path, html: &str, stem: &str, pdf: &Path) -> Result<(), String> {
    let work = browser_work_dir(browser);
    let in_work = |p: PathBuf| work.join(p.file_name().unwrap_or_default());
    let html_file = in_work(temp_path(stem, "html"));
    let tmp_pdf = in_work(temp_path(stem, "pdf"));
    fs::write(&html_file, html).map_err(|e| format!("fichier temporaire : {e}"))?;
    let res = print_with_browser(browser, &work, &html_file, &tmp_pdf).and_then(|()| {
        // rename échoue d'un disque à l'autre : copie en secours.
        fs::rename(&tmp_pdf, pdf)
            .or_else(|_| fs::copy(&tmp_pdf, pdf).map(|_| ()))
            .map_err(|e| format!("écriture de {} : {e}", pdf.display()))
    });
    let _ = fs::remove_file(&html_file);
    let _ = fs::remove_file(&tmp_pdf);
    res
}

fn print_with_browser(browser: &Path, work: &Path, html_file: &Path, pdf: &Path) -> Result<(), String> {
    let profile = work.join(temp_path("profile", "tmp").file_name().unwrap_or_default());
    let mut res = run_browser(browser, &profile, html_file, pdf, false);
    // Linux : Chromium refuse de démarrer sans bac à sable utilisable (compte root, conteneur,
    // noyau sans espaces de noms utilisateur). La page est produite localement et sans script
    // venant du Markdown : on réessaie sans bac à sable.
    if res.is_err() && cfg!(all(unix, not(target_os = "macos"))) {
        let _ = fs::remove_dir_all(&profile);
        res = run_browser(browser, &profile, html_file, pdf, true);
    }
    // Profil jetable du navigateur (quelques Mo) : supprimé, en laissant au navigateur le temps
    // de relâcher ses fichiers.
    for _ in 0..20 {
        if fs::remove_dir_all(&profile).is_ok() || !profile.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    res
}

fn run_browser(browser: &Path, profile: &Path, html_file: &Path, pdf: &Path, no_sandbox: bool) -> Result<(), String> {
    let _ = fs::remove_file(pdf);
    let mut cmd = Command::new(browser);
    if no_sandbox {
        cmd.arg("--no-sandbox");
    }
    cmd.arg("--headless")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--run-all-compositor-stages-before-draw")
        .arg("--no-pdf-header-footer")
        .arg("--print-to-pdf-no-header")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--print-to-pdf={}", pdf.display()))
        .arg(file_url(html_file));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("impossible de lancer {} : {e}", browser.display()))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(90) {
                    let _ = child.kill();
                    return Err("le moteur PDF ne répond pas (délai de 90 s dépassé)".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    // Le fichier peut apparaître juste après la fin du processus.
    for _ in 0..30 {
        if pdf.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("le PDF n'a pas été créé".into())
}

pub fn output_path(md: &Path, o: &ConvertOptions, ext: &str) -> PathBuf {
    let dir = o
        .out_dir
        .clone()
        .unwrap_or_else(|| md.parent().map(Path::to_path_buf).unwrap_or_default());
    let mut name = md.file_stem().map(|s| s.to_os_string()).unwrap_or_else(|| "document".into());
    name.push(".");
    name.push(ext);
    absolute(&dir).join(name)
}

/// Convertit un fichier et renvoie les fichiers produits.
pub fn convert_file(md: &Path, o: &ConvertOptions, browser: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    let md = absolute(md);
    let src_dir = md.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut produced = Vec::new();

    if let Some(d) = &o.out_dir {
        fs::create_dir_all(d).map_err(|e| format!("dossier de sortie {} : {e}", d.display()))?;
    }

    if o.output.wants_html() {
        let out = output_path(&md, o, "html");
        let same_dir = out.parent().map(|p| p.canonicalize().ok() == src_dir.canonicalize().ok()).unwrap_or(true);
        let html = build_html(&md, o, if same_dir { None } else { Some(&src_dir) }, false, false)?;
        fs::write(&out, html).map_err(|e| format!("écriture de {} : {e}", out.display()))?;
        produced.push(out);
    }

    if o.output.wants_pdf() {
        let browser = browser.ok_or_else(|| {
            "aucun moteur PDF trouvé : installez Microsoft Edge ou Google Chrome".to_string()
        })?;
        let html = build_html(&md, o, Some(&src_dir), false, true)?;
        let stem = md.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let out = output_path(&md, o, "pdf");
        html_to_pdf(browser, &html, &stem, &out)?;
        if o.page_numbers {
            crate::pagenum::stamp(&out, o.margin_v_mm).map_err(|e| format!("numéros de page : {e}"))?;
        }
        produced.push(out);
    }
    Ok(produced)
}

/// Prépare une page qui ouvre la boîte d'impression du navigateur.
pub fn print_markdown(md: &Path, o: &ConvertOptions) -> Result<(), String> {
    let md = absolute(md);
    let src_dir = md.parent().map(Path::to_path_buf).unwrap_or_default();
    let html = build_html(&md, o, Some(&src_dir), true, true)?;
    let stem = md.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = temp_path(&format!("impression_{stem}"), "html");
    fs::write(&tmp, html).map_err(|e| format!("fichier temporaire : {e}"))?;
    open_path(&tmp)
}

/// Aperçu dans le navigateur (sans rien écrire à côté du fichier).
pub fn preview_markdown(md: &Path, o: &ConvertOptions) -> Result<(), String> {
    let md = absolute(md);
    let src_dir = md.parent().map(Path::to_path_buf).unwrap_or_default();
    let html = build_html(&md, o, Some(&src_dir), false, false)?;
    let stem = md.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = temp_path(&format!("apercu_{stem}"), "html");
    fs::write(&tmp, html).map_err(|e| format!("fichier temporaire : {e}"))?;
    open_path(&tmp)
}

#[cfg(windows)]
fn shell_execute(verb: &str, path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let v = wide(std::ffi::OsStr::new(verb));
    let p = wide(path.as_os_str());
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), v.as_ptr(), p.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
    };
    if r as isize > 32 {
        Ok(())
    } else {
        Err(format!("impossible d'ouvrir {} (code {})", path.display(), r as isize))
    }
}

pub fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        shell_execute("open", path)
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Envoie un PDF ou HTML déjà produit à l'imprimante par défaut (verbe « print » de Windows),
/// sinon ouvre la boîte d'impression du navigateur.
pub fn print_output(path: &Path, md: &Path, o: &ConvertOptions) -> Result<(), String> {
    #[cfg(windows)]
    {
        if shell_execute("print", path).is_ok() {
            return Ok(());
        }
    }
    let _ = path;
    print_markdown(md, o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_get_ids() {
        let r = render_markdown("# Bonjour à tous\n\n## Détails\n\n## Détails\n");
        assert_eq!(r.title, "Bonjour à tous");
        assert!(r.body.contains("id=\"bonjour-à-tous\""));
        assert!(r.body.contains("id=\"détails\""));
        assert!(r.body.contains("id=\"détails-1\""));
    }

    #[test]
    fn slug_like_github() {
        assert_eq!(slugify("Hello, World! (v2)"), "hello-world-v2");
        assert_eq!(slugify("a  b"), "a--b");
        assert_eq!(heading_source("## Titre **gras** ##\n"), "Titre **gras**");
        assert_eq!(heading_source("Souligné\n===\n"), "Souligné");
    }

    #[test]
    fn title_rule() {
        assert_eq!(find_title("intro\n# Mon *beau* `titre` #\n"), "Mon beau titre");
        assert_eq!(find_title("## pas un h1\n#collé\n"), "Document");
    }

    #[test]
    fn raw_html_is_text() {
        let r = render_markdown("<b>gras</b>\n\nun <i>mot</i>\n");
        assert!(r.body.contains("&lt;b&gt;"));
        assert!(!r.body.contains("<i>"));
    }

    #[test]
    fn dangerous_links_are_neutralised() {
        let r = render_markdown("[a](javascript:alert(1)) [b](JavaScript&#58;x) [c](https://ok.fr) ![i](data:text/html,x)\n");
        assert!(!r.body.to_ascii_lowercase().contains("javascript:"), "{}", r.body);
        assert!(r.body.contains("href=\"https://ok.fr\""));
        assert!(!r.body.contains("data:text"));
    }

    #[test]
    fn fonts_embedded_when_asked() {
        let dir = std::env::temp_dir().join(format!("md2print_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let md = dir.join("t.md");
        fs::write(&md, "# T
").unwrap();
        let mut o = ConvertOptions::default();
        assert!(build_html(&md, &o, None, false, false).unwrap().contains("md2print Sans"));
        o.embed_fonts = false;
        let light = build_html(&md, &o, None, false, false).unwrap();
        assert!(!light.contains("@font-face") && light.contains("\"DejaVu Sans\""));
        assert!(build_html(&md, &o, None, false, true).unwrap().contains("@font-face"), "toujours pour le PDF");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_images_inlined_for_pdf() {
        let dir = std::env::temp_dir().join(format!("md2print_img_{}", std::process::id()));
        fs::create_dir_all(dir.join("docs dir")).unwrap();
        fs::write(dir.join("docs dir/a.png"), [0x89u8, b'P', b'N', b'G']).unwrap();
        let md = "![x](docs%20dir/a.png) ![y](https://e.fr/b.png) ![z](absente.png)\n";
        let r = render_markdown_ext(md, Some(&dir));
        assert!(r.body.contains("src=\"data:image/png;base64,iVBORw==\""), "{}", r.body);
        assert!(r.body.contains("src=\"https://e.fr/b.png\""));
        assert!(r.body.contains("src=\"absente.png\""));
        assert!(!render_markdown(md).body.contains("data:"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tables_render() {
        let r = render_markdown("|a|b|\n|-|-|\n|1|2|\n");
        assert!(r.body.contains("<table>"));
    }
}
