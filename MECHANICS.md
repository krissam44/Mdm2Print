# md2pdf — réglages et règles relevés dans l'original

## Ce qu'est l'original
`D:\Md2Html\md2pdf.py` et `md2html.py` sont des **scripts Python en clair**, pas un programme
compilé : il n'y a pas de code machine à décompiler (les outils natifs refusent un fichier texte).
Le cache compilé `__pycache__\md2html.cpython-312.pyc` contient les mêmes 8 fonctions, aux mêmes
lignes, et les mêmes textes CSS que le source : le source lu en entier est bien ce qui s'exécute.
Les « adresses » ci-dessous sont donc `fichier:fonction` avec leur numéro de ligne.

## Markdown (md2html.py)
| Règle | Valeur | Adresse |
|---|---|---|
| Analyseur | CommonMark + tableaux + texte barré, rien d'autre | `make_parser` l.196 |
| HTML brut dans le Markdown | désactivé (`"html": False`) : affiché comme du texte | `make_parser` l.197 |
| Nettoyage du texte | BOM retiré, fins de ligne `\r\n` / `\r` → `\n` | `convert` l.204 |
| Ancre de titre | minuscules ; on retire tout sauf lettres/chiffres/`_`/`-`/espace ; chaque espace → `-` ; accents gardés | `slugify` l.56 |
| Ancre calculée sur | le texte source du titre (avec `*`, `[...]`…, retirés par la règle ci-dessus) | `add_heading_ids` l.62 |
| Doublons d'ancre | `titre`, `titre-1`, `titre-2`… ; vide → `section` | `add_heading_ids` l.66-71 |
| Titre du document | `--title`, sinon 1re ligne `# texte` (sans `*`, `_`, `` ` ``), sinon « Document » | `convert` l.209-211 |
| Page | `<article class="markdown-body">` dans `<html lang="fr">` | `PAGE` l.176 |

## Style (md2html.py)
| Règle | Valeur | Adresse |
|---|---|---|
| Couleurs clair | fg #1f2328, muted #59636e, fond #fff, bordure #d1d9e0, code #f6f8fa, lien #0969da… | `LIGHT` l.77 |
| Couleurs sombre | fg #f0f6fc, fond #0d1117, bordure #3d444d, code #151b23, lien #4493f8… | `DARK` l.85 |
| Thèmes | light, dark, auto (suit le système) ; auto par défaut pour le HTML | `build_css` l.165, `main` l.220 |
| Texte | 16 px, interligne 1,5 | `CSS_BODY` l.94 |
| Largeur | 980 px max, marges 32 px 30 px 64 px (16 px sous 767 px) | `CSS_BODY` |
| Titres | h1 2em, h2 1,5em (soulignés), h3 1,25em, h4 1em, h5 0,875em, h6 0,85em ; marges 24/16 px | `CSS_BODY` |
| Code | 85 %, fond arrondi 6 px, blocs 16 px de marge, interligne 1,45 | `CSS_BODY` |
| Tableaux | cellules 6 px 13 px, une ligne sur deux #f6f8fa | `CSS_BODY` |
| Police | **Verdana** (demande de la personne) au lieu de Segoe UI ; code en Consolas | `CSS_BODY` (liste d'origine : Segoe UI…, Consolas) |

## PDF (md2pdf.py)
| Règle | Valeur | Adresse |
|---|---|---|
| Moteur | Edge, puis Chrome (puis Chromium de Playwright) | `launch` l.49 |
| Thème par défaut | light (« plus adapté à l'impression ») | `main` l.71 |
| Format par défaut | A4 (A4, Letter, A3…) | `main` l.73 |
| Marges d'origine | haut 10 mm, bas 12 mm, côtés 16 mm | `main` l.75-78 |
| Marges ici | 2 réglages demandés : haut/bas **12 mm** (la plus grande des deux, place pour le numéro), gauche/droite **16 mm** | demande + l.76-78 |
| Réglages d'impression | texte 11 pt, pas de largeur max ni de marge interne, pas de coupure après un titre ni dans code/citation/ligne/image, code qui passe à la ligne, tableaux pleine largeur, liens couleur du texte, fonds imprimés | `PRINT_CSS` l.28 |
| Numéros de page | « n / total », centré, 8 px (6 pt), actifs sauf `--no-numbers` | `FOOTER` l.42, `main` l.74, `page.pdf` l.107 |
| Position mesurée | ligne de base à 16,4 pt du bas (marge basse 12 mm), couleur 0,141 0,153 0,173 | mesuré dans `D:\Md2Html\widgets.pdf` |
| Ici | ligne de base = 0,48 × marge basse (16,3 pt à 12 mm, vérifié sur un PDF de 26 pages) | `pagenum.rs` |

## Fenêtre (ajouts de cette version)
- Poignée verticale entre dossiers et liste (140 px min., double-clic = 200 px) ; poignée horizontale entre liste et aperçu (10–90 %, double-clic = 55 %). Mémorisées.
- Case « Numéros de page (PDF) » ; deux curseurs de marge.

## Console
`--type/--html/--pdf/--both`, `--theme light|dark|auto|document`, `--page`/`--format`, `--margin-v`, `--margin-h` (`--margin-side`), `--margin`, `--no-numbers`, `--title`, `--toc`, `--css`, `-o`, `-r`, `--open`, `--print`.

## Coloration du code (md2html.py)
| Règle | Valeur | Adresse |
|---|---|---|
| Bloc produit | `<pre><code class="language-xx">…</code></pre>` ; classe seulement si un langage est donné | `highlight_code` l.36-50 |
| Langage | 1er mot après les ``` en minuscules | `highlight_code` l.38 |
| Repli | razor, cshtml → csharp ; vue, svelte → html | `LANG_FALLBACK` l.30 |
| Langage inconnu | texte non coloré | `highlight_code` l.44-47 |
| Couleurs clair | commentaire #59636e, mot-clé #cf222e, texte #0a3069, nombre #0550ae, fonction #8250df, type #953800, constante #0550ae, balise #116329, opérateur #cf222e, décorateur #8250df | `LIGHT` l.77 |
| Couleurs sombre | #9198a1, #ff7b72, #a5d6ff, #79c0ff, #d2a8ff, #ffa657, #79c0ff, #7ee787, #ff7b72, #d2a8ff | `DARK` l.85 |
| Classes | classes courtes Pygments (c, k, kt, s, se, m, nf, nc, nn, no, bp, nt, na, nd, o, nl, err) → couleurs ci-dessus | `CSS_BODY` (fin) |
| Ici | découpage par les grammaires de syntect (au lieu de Pygments), chaque morceau reçoit la classe Pygments équivalente | `highlight.rs` |

## Pas repris
- Normalisation Unicode NFKC dans `slugify` (sans effet sur du texte français courant).
- `-o fichier` de l'original (nom de sortie précis) : ici `-o` choisit un dossier.
