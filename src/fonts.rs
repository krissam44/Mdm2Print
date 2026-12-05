//! Recherche des polices Verdana (texte) et Consolas (code) installées avec Windows.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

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
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/msttcorefonts"));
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
