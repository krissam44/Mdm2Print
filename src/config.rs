//! Réglages mémorisés entre deux lancements (fichier texte clé=valeur).

use crate::convert::{ConvertOptions, OutputKind, PageSize, Theme};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub last_dir: Option<PathBuf>,
    pub options: ConvertOptions,
    pub out_dir_custom: Option<PathBuf>,
    pub use_out_dir: bool,
    pub open_after: bool,
    pub only_markdown: bool,
    /// Largeur du panneau des dossiers (points).
    pub left_width: f32,
    /// Part de la hauteur donnée à la liste des fichiers (le reste va à l'aperçu).
    pub list_frac: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            last_dir: None,
            options: ConvertOptions::default(),
            out_dir_custom: None,
            use_out_dir: false,
            open_after: true,
            only_markdown: true,
            left_width: 200.0,
            list_frac: 0.55,
        }
    }
}

fn config_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("md2print").join("md2print.ini"))
}

/// Réglages de l'ancien nom (md2pdf), repris au premier lancement de md2print.
fn old_config_file() -> Option<PathBuf> {
    config_file().and_then(|p| Some(p.parent()?.parent()?.join("md2pdf").join("md2pdf.ini")))
}

impl Config {
    pub fn load() -> Self {
        let mut c = Config::default();
        let Some(path) = config_file() else { return c };
        let text = std::fs::read_to_string(&path).or_else(|_| match old_config_file() {
            Some(old) => std::fs::read_to_string(old),
            None => std::fs::read_to_string(&path),
        });
        let Ok(text) = text else { return c };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            let b = v == "1" || v.eq_ignore_ascii_case("true");
            match k.trim() {
                "last_dir" if !v.is_empty() => c.last_dir = Some(PathBuf::from(v)),
                "output" => c.options.output = OutputKind::from_key(v).unwrap_or(c.options.output),
                "theme" => c.options.theme = Theme::from_key(v).unwrap_or(c.options.theme),
                "toc" => c.options.toc = b,
                "page" => c.options.page = PageSize::from_key(v).unwrap_or(c.options.page),
                "landscape" => c.options.landscape = b,
                "margin_v" => c.options.margin_v_mm = v.parse().unwrap_or(c.options.margin_v_mm).clamp(0, 50),
                "margin_h" => c.options.margin_h_mm = v.parse().unwrap_or(c.options.margin_h_mm).clamp(0, 50),
                "left_width" => c.left_width = v.parse().unwrap_or(c.left_width),
                "list_frac" => c.list_frac = v.parse().unwrap_or(c.list_frac),
                "page_numbers" => c.options.page_numbers = b,
                "embed_fonts" => c.options.embed_fonts = b,
                "css" if !v.is_empty() => c.options.custom_css = Some(PathBuf::from(v)),
                "out_dir" if !v.is_empty() => c.out_dir_custom = Some(PathBuf::from(v)),
                "use_out_dir" => c.use_out_dir = b,
                "open_after" => c.open_after = b,
                "only_markdown" => c.only_markdown = b,
                _ => {}
            }
        }
        c
    }

    pub fn save(&self) {
        let Some(path) = config_file() else { return };
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let p = |o: &Option<PathBuf>| o.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let o = &self.options;
        let text = format!(
            "last_dir={}\noutput={}\ntheme={}\ntoc={}\npage={}\nlandscape={}\nmargin_v={}\nmargin_h={}\npage_numbers={}\nembed_fonts={}\nleft_width={}\nlist_frac={}\ncss={}\nout_dir={}\nuse_out_dir={}\nopen_after={}\nonly_markdown={}\n",
            p(&self.last_dir),
            o.output.key(),
            o.theme.key(),
            o.toc as u8,
            o.page.label(),
            o.landscape as u8,
            o.margin_v_mm,
            o.margin_h_mm,
            o.page_numbers as u8,
            o.embed_fonts as u8,
            self.left_width.round(),
            (self.list_frac * 100.0).round() / 100.0,
            p(&o.custom_css),
            p(&self.out_dir_custom),
            self.use_out_dir as u8,
            self.open_after as u8,
            self.only_markdown as u8,
        );
        let _ = std::fs::write(path, text);
    }
}
