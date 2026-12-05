//! Polices : Verdana (texte) et Consolas (code) quand elles sont installées, sinon
//! DejaVu Sans / DejaVu Sans Mono intégrées au programme (dessin proche de Verdana,
//! librement redistribuables, voir assets/fonts/LICENSE-DejaVu.txt).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Versions TrueType (fenêtre egui) et WOFF2 (pages HTML) des polices intégrées.
pub mod embedded {
    pub const SANS_TTF: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");
    pub const SANS_BOLD_TTF: &[u8] = include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf");
    pub const MONO_TTF: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono.ttf");
    pub const SANS_WOFF2: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.woff2");
    pub const SANS_BOLD_WOFF2: &[u8] = include_bytes!("../assets/fonts/DejaVuSans-Bold.woff2");
    pub const MONO_WOFF2: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono.woff2");
    pub const MONO_BOLD_WOFF2: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono-Bold.woff2");
}

#[derive(Default, Debug, Clone)]
pub struct Fonts {
    pub regular: Option<PathBuf>,
    pub bold: Option<PathBuf>,
    pub mono: Option<PathBuf>,
}

impl Fonts {
    pub fn found(&self) -> bool {
        self.regular.is_some()
    }
}

fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(win) = std::env::var_os("WINDIR") {
        dirs.push(PathBuf::from(win).join("Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".fonts"));
        dirs.push(home.join(".local/share/fonts"));
        dirs.push(home.join("Library/Fonts"));
    }
    dirs.push(PathBuf::from("/Library/Fonts"));
    // Linux : paquets ttf-mscorefonts-installer (Debian/Ubuntu), msttcore-fonts (Fedora), ttf-ms-fonts (Arch).
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/msttcorefonts"));
    dirs.push(PathBuf::from("/usr/share/fonts/msttcore"));
    dirs.push(PathBuf::from("/usr/share/fonts/TTF"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype"));
    dirs.push(PathBuf::from("/usr/local/share/fonts"));
    dirs
}

/// Premier fichier trouvé parmi `names` (sans tenir compte des majuscules).
fn find(dirs: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        let files: Vec<(String, PathBuf)> =
            rd.flatten().map(|e| (e.file_name().to_string_lossy().to_ascii_lowercase(), e.path())).collect();
        for n in names {
            if let Some((_, p)) = files.iter().find(|(f, _)| f == n) {
                return Some(p.clone());
            }
        }
    }
    None
}

fn scan() -> Fonts {
    let dirs = font_dirs();
    Fonts {
        regular: find(&dirs, &["verdana.ttf"]),
        bold: find(&dirs, &["verdanab.ttf", "verdana_bold.ttf"]),
        mono: find(&dirs, &["consola.ttf", "cascadiamono.ttf"]),
    }
}

pub fn verdana() -> &'static Fonts {
    static CELL: OnceLock<Fonts> = OnceLock::new();
    CELL.get_or_init(scan)
}

pub fn read(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Règles @font-face des polices de repli « md2print Sans » et « md2print Mono ».
/// Le navigateur ne les charge que si Verdana / Consolas manquent.
pub fn font_face_css() -> &'static str {
    static CSS: OnceLock<String> = OnceLock::new();
    CSS.get_or_init(|| {
        use embedded::*;
        [
            ("md2print Sans", 400, SANS_WOFF2),
            ("md2print Sans", 700, SANS_BOLD_WOFF2),
            ("md2print Mono", 400, MONO_WOFF2),
            ("md2print Mono", 700, MONO_BOLD_WOFF2),
        ]
        .iter()
        .map(|(family, weight, data)| {
            format!(
                "@font-face{{font-family:\"{family}\";font-weight:{weight};font-style:normal;font-display:swap;\
                 src:url(data:font/woff2;base64,{}) format(\"woff2\")}}\n",
                base64(data)
            )
        })
        .collect()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn embedded_fonts_are_valid() {
        use super::embedded::*;
        for f in [SANS_TTF, SANS_BOLD_TTF, MONO_TTF] {
            assert_eq!(&f[..4], &[0, 1, 0, 0], "TrueType attendu");
        }
        for f in [SANS_WOFF2, SANS_BOLD_WOFF2, MONO_WOFF2, MONO_BOLD_WOFF2] {
            assert_eq!(&f[..4], b"wOF2");
        }
    }
}
