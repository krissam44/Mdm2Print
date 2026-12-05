# md2print

Convertisseur **Markdown → HTML et PDF**, en un seul programme Rust : une fenêtre façon explorateur
pour choisir les fichiers et le type de sortie, ou la ligne de commande pour les scripts.

![Fenêtre de md2print](docs/screenshot.png)

## Fonctionnalités

- **Sorties** : HTML, PDF, ou les deux à la fois ; impression directe.
- **Mise en forme** façon GitHub : thèmes *Clair*, *Sombre*, *Auto* (suit le système) et *Clair justifié* ;
  police Verdana, code en Consolas ; feuille CSS personnelle en option.
- **Markdown** CommonMark + tableaux + texte barré ; ancres sur les titres ; table des matières optionnelle.
- **Coloration syntaxique** des blocs de code (Rust, C#, Python, JS/TS, SQL, YAML, shell…).
- **PDF** : formats A4, A3, A5, Letter, Legal, portrait ou paysage, marges réglables,
  numéros de page « n / total ».
- **Sécurité** : le HTML brut du Markdown est affiché comme du texte et les liens `javascript:`
  sont neutralisés.
- **Fenêtre** : arborescence des dossiers, aperçu du Markdown, glisser-déposer, réglages mémorisés.
- **Hors ligne** : rien n'est envoyé sur Internet.

## Installation

Téléchargez la dernière version dans [Releases](https://github.com/krissam44/Mdm2Print/releases).

### Windows

Lancez `md2print-<version>-windows-x64-setup.exe`. L'installateur propose :

- un raccourci sur le bureau ;
- l'ajout au `PATH` (pour utiliser `md2print` dans un terminal) ;
- l'entrée **« Convertir avec md2print »** dans le clic droit des fichiers `.md`.

L'installation peut se faire pour l'utilisateur seul (sans droits administrateur) ou pour tous.

### Linux

**Debian / Ubuntu** (`.deb`) :

```bash
sudo apt install ./md2print_<version>_amd64.deb
```

**Autres distributions** (archive `.tar.gz`) :

```bash
tar xzf md2print-<version>-linux-x86_64.tar.gz
cd md2print-<version>-linux-x86_64
./install.sh            # pour vous seul, dans ~/.local
sudo ./install.sh       # pour tout le système, dans /usr/local
./install.sh --uninstall
```

### Moteur PDF

La conversion en PDF utilise un navigateur de la famille Chromium **sans l'afficher** :
Microsoft Edge (déjà présent sous Windows), Google Chrome, Chromium ou Brave.
Sous Linux, installez par exemple `chromium`. Pour imposer un navigateur précis :
variable d'environnement `MD2PDF_BROWSER=/chemin/vers/le/navigateur`.

La sortie HTML ne demande rien de plus.

## Utilisation

### Fenêtre

Lancez `md2print` sans argument (ou depuis le menu Démarrer / des applications) :
naviguez jusqu'au dossier, cochez les fichiers, choisissez **HTML / PDF / HTML + PDF**,
le style et la page, puis **Convertir**. Les boutons **Aperçu** et **Imprimer…** ouvrent le
document dans le navigateur.

### Ligne de commande

```text
md2print [options] <fichiers.md | dossiers>...

  -t, --type <html|pdf|both>   type de sortie (défaut : pdf)
      --html | --pdf | --both
  -o, --out <dossier>          dossier de sortie (défaut : à côté du fichier)
  -r, --recursive              parcourt aussi les sous-dossiers
      --theme <light|dark|auto|document>   (défaut : light)
      --css <fichier.css>      feuille de style supplémentaire
      --toc                    ajoute une table des matières
      --page <A4|A3|A5|Letter|Legal>       (aussi --format)
      --landscape              orientation paysage
      --no-numbers             PDF sans numéros de page
      --title <texte>          titre du document (défaut : premier titre « # »)
      --margin-v <mm>          marges haut et bas (défaut : 12)
      --margin-h <mm>          marges gauche et droite (défaut : 16)
      --margin <mm>            les quatre marges à la fois
      --open                   ouvre les fichiers produits
      --print                  imprime sur l'imprimante par défaut
      --gui                    ouvre la fenêtre avec ces fichiers
  -h, --help | -V, --version
```

Exemples :

```bash
md2print notes.md                               # notes.pdf à côté de notes.md
md2print --both --toc -o sortie docs/           # tout un dossier, HTML + PDF
md2print --html --theme auto rapport.md         # HTML qui suit le thème clair/sombre
md2print -r --landscape --page A3 --margin 10 projets/
```

Le code de sortie vaut `0` si tout a réussi, `1` en cas d'erreur de conversion, `2` en cas
d'argument invalide ou d'absence de fichier.

## Compiler depuis les sources

Prérequis : [Rust](https://rustup.rs) 1.80 ou plus récent.

```bash
cargo build --release      # binaire dans target/release/
cargo test
```

### Installateur Windows

Prérequis : [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
cargo build --release
ISCC.exe /DAppVersion=1.0.0 packaging\windows\md2print.iss   # -> dist\
```

### Paquets Linux

Sur une machine Linux :

```bash
sh packaging/linux/build.sh      # -> dist/*.deb et dist/*.tar.gz
```

Ou depuis Windows/macOS avec Docker :

```bash
docker run --rm -v "$PWD":/src -w /src rust:1-bookworm sh packaging/linux/build.sh
```

### Publication automatique

Le workflow GitHub Actions [`release.yml`](.github/workflows/release.yml) compile et teste à chaque
push ; lorsqu'un tag `v*` est poussé (par ex. `git tag v1.0.1 && git push --tags`), il produit
l'installateur Windows, le `.deb` et le `.tar.gz` et les attache à une release GitHub.

## Organisation du code

| Fichier | Rôle |
|---|---|
| `src/main.rs` | point d'entrée : fenêtre ou console selon les arguments |
| `src/cli.rs` | options de la ligne de commande |
| `src/gui.rs` | fenêtre (egui / eframe) |
| `src/convert.rs` | Markdown → HTML, HTML → PDF via le navigateur, impression |
| `src/highlight.rs` | coloration syntaxique (syntect) |
| `src/pagenum.rs` | numéros de page ajoutés au PDF (lopdf) |
| `src/config.rs` | réglages mémorisés (`%APPDATA%\md2print` ou `~/.config/md2print`) |
| `packaging/` | icône, installateur Inno Setup, fichiers Linux |
| `MECHANICS.md` | règles reprises des scripts Python d'origine (`md2html.py`, `md2pdf.py`) |

## Licence

[MIT](LICENSE) — Copyright Via-Software.
