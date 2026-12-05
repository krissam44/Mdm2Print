//! Mode console : md2print [options] fichiers.md|dossiers

use crate::convert::{self, ConvertOptions, OutputKind, PageSize, Theme};
use std::path::{Path, PathBuf};

pub const HELP: &str = "\
md2print - convertit des fichiers Markdown en HTML et/ou PDF
Copyright Via-Software

Utilisation :
  md2print                       ouvre la fenêtre
  md2print [options] <fichiers.md | dossiers>...

Type de sortie :
  -t, --type <html|pdf|both>     type de sortie (défaut : pdf)
      --html                     sortie HTML
      --pdf                      sortie PDF
      --both                     HTML et PDF

Options :
  -o, --out <dossier>            dossier de sortie (défaut : à côté du fichier)
  -r, --recursive                parcourt aussi les sous-dossiers
      --theme <light|dark|auto|document>  (défaut : light)
      --css <fichier.css>        feuille de style supplémentaire
      --toc                      ajoute une table des matières
      --page <A4|A3|A5|Letter|Legal>     (aussi --format)
      --landscape                orientation paysage
      --no-numbers               PDF sans numéros de page
      --no-embed-fonts           HTML sans les polices de repli intégrées (~120 Ko de moins)
      --title <texte>            titre du document (défaut : premier titre « # »)
      --margin-v <mm>            marges haut et bas (défaut : 12)
      --margin-h <mm>            marges gauche et droite (défaut : 16)
      --margin <mm>              les quatre marges à la fois
      --open                     ouvre les fichiers produits
      --print                    imprime sur l'imprimante par défaut
      --gui                      ouvre la fenêtre avec ces fichiers
  -h, --help                     affiche cette aide
  -V, --version                  affiche la version

Exemples :
  md2print notes.md
  md2print --both --toc -o sortie docs\\
  md2print --html --theme document rapport.md
";

pub enum Mode {
    Gui { files: Vec<PathBuf>, screenshot: Option<PathBuf> },
    Cli(CliArgs),
    Help,
    Version,
}

pub struct CliArgs {
    pub inputs: Vec<PathBuf>,
    pub options: ConvertOptions,
    pub recursive: bool,
    pub open: bool,
    pub print: bool,
}

pub fn parse(args: Vec<String>) -> Result<Mode, String> {
    let mut o = ConvertOptions::default();
    let mut inputs = Vec::new();
    let mut recursive = false;
    let mut open = false;
    let mut print = false;
    let mut gui = false;
    let mut screenshot = None;
    let mut flags = 0usize;

    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} attend une valeur"));
        match a.as_str() {
            "-h" | "--help" | "/?" => return Ok(Mode::Help),
            "-V" | "--version" => return Ok(Mode::Version),
            "--screenshot" => {
                screenshot = Some(PathBuf::from(val("--screenshot")?));
                gui = true;
            }
            "--gui" => gui = true,
            "-t" | "--type" => {
                let v = val("--type")?;
                o.output = OutputKind::from_key(&v).ok_or(format!("type inconnu : {v}"))?;
            }
            "--html" => o.output = OutputKind::Html,
            "--pdf" => o.output = OutputKind::Pdf,
            "--both" => o.output = OutputKind::Both,
            "-o" | "--out" => o.out_dir = Some(PathBuf::from(val("--out")?)),
            "-r" | "--recursive" => recursive = true,
            "--theme" => {
                let v = val("--theme")?;
                o.theme = Theme::from_key(&v).ok_or(format!("thème inconnu : {v}"))?;
            }
            "--css" => o.custom_css = Some(PathBuf::from(val("--css")?)),
            "--toc" => o.toc = true,
            "--page" | "--format" => {
                let v = val("--page")?;
                o.page = PageSize::from_key(&v).ok_or(format!("format inconnu : {v}"))?;
            }
            "--landscape" => o.landscape = true,
            "--no-numbers" => o.page_numbers = false,
            "--no-embed-fonts" => o.embed_fonts = false,
            "--title" => o.title = Some(val("--title")?),
            "--margin" | "--margin-v" | "--margin-h" | "--margin-side" => {
                let v = val(&a)?;
                let mm = parse_mm(&v)?;
                match a.as_str() {
                    "--margin" => {
                        o.margin_v_mm = mm;
                        o.margin_h_mm = mm;
                    }
                    "--margin-v" => o.margin_v_mm = mm,
                    _ => o.margin_h_mm = mm,
                }
            }
            "--open" => open = true,
            "--print" => print = true,
            s if s.starts_with('-') && s.len() > 1 => return Err(format!("option inconnue : {s}")),
            _ => {
                inputs.push(PathBuf::from(a));
                continue;
            }
        }
        flags += 1;
    }

    // Fichiers déposés sur l'icône sans option : on ouvre la fenêtre.
    if gui || (flags == 0 && !inputs.is_empty() && !crate::attach_parent_console()) {
        return Ok(Mode::Gui { files: inputs, screenshot });
    }
    if inputs.is_empty() {
        return Ok(Mode::Gui { files: Vec::new(), screenshot });
    }
    Ok(Mode::Cli(CliArgs { inputs, options: o, recursive, open, print }))
}

/// « 12 », « 12mm » ou « 1.5cm » -> millimètres.
fn parse_mm(v: &str) -> Result<u32, String> {
    let s = v.trim().to_ascii_lowercase();
    let (num, factor) = if let Some(n) = s.strip_suffix("mm") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix("cm") {
        (n, 10.0)
    } else {
        (s.as_str(), 1.0)
    };
    num.trim()
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|n| *n >= 0.0 && *n <= 100.0)
        .map(|n| (n * factor).round() as u32)
        .ok_or_else(|| format!("marge invalide : {v}"))
}

fn collect(path: &Path, recursive: bool, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let Ok(rd) = std::fs::read_dir(path) else { return };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if recursive {
                    collect(&p, recursive, out);
                }
            } else if convert::is_markdown(&p) {
                out.push(p);
            }
        }
    } else {
        out.push(path.to_path_buf());
    }
}

pub fn run(args: CliArgs) -> i32 {
    let mut files = Vec::new();
    for p in &args.inputs {
        if !p.exists() {
            eprintln!("introuvable : {}", p.display());
            continue;
        }
        collect(p, args.recursive, &mut files);
    }
    if files.is_empty() {
        eprintln!("Aucun fichier Markdown à convertir.");
        return 2;
    }
    let browser = if args.options.output.wants_pdf() { convert::find_browser() } else { None };
    if args.options.output.wants_pdf() {
        match &browser {
            Some(b) => println!("Moteur PDF : {}", convert::browser_name(b)),
            None => eprintln!("Attention : aucun moteur PDF trouvé (Microsoft Edge ou Google Chrome)."),
        }
    }
    let mut errors = 0;
    for (i, f) in files.iter().enumerate() {
        println!("[{}/{}] {}", i + 1, files.len(), f.display());
        match convert::convert_file(f, &args.options, browser.as_deref()) {
            Ok(outs) => {
                for out in outs {
                    println!("   -> {}", out.display());
                    if args.open {
                        if let Err(e) = convert::open_path(&out) {
                            eprintln!("   ! {e}");
                        }
                    }
                    let is_pdf = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
                    if args.print && (is_pdf || !args.options.output.wants_pdf()) {
                        match convert::print_output(&out, f, &args.options) {
                            Ok(()) => println!("   impression envoyée"),
                            Err(e) => eprintln!("   ! impression : {e}"),
                        }
                    }
                }
            }
            Err(e) => {
                errors += 1;
                eprintln!("   ! erreur : {e}");
            }
        }
    }
    println!("Terminé : {} réussi(s), {} erreur(s).", files.len() - errors, errors);
    if errors > 0 { 1 } else { 0 }
}
