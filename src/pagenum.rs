//! Numéros de page « n / total » en bas de chaque page d'un PDF déjà produit.
//!
//! Reprend le pied de page de md2pdf.py (`FOOTER`) : centré, police sans empattement de 8 px
//! (6 pt). Position et couleur relevées dans un PDF produit par l'original (widgets.pdf) :
//! ligne de base à 16,4 pt du bas pour une marge basse de 12 mm, texte gris foncé.

use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use std::path::Path;

/// Taille du texte : 8 px CSS = 6 pt.
const SIZE_PT: f32 = 6.0;
/// Ligne de base / marge basse, mesuré sur widgets.pdf (16,4 pt pour 12 mm = 34 pt).
const BASELINE_RATIO: f32 = 0.48;
/// Couleur relevée dans widgets.pdf (0,1412 0,1529 0,1725).
const COLOR: [f32; 3] = [0.1412, 0.1529, 0.1725];
const FONT_KEY: &str = "FMd2pdfNum";

/// Largeurs Helvetica (millièmes d'em) pour les chiffres, l'espace et la barre.
fn text_width(s: &str) -> f32 {
    let units: u32 = s.chars().map(|c| if c.is_ascii_digit() { 556 } else { 278 }).sum();
    units as f32 / 1000.0 * SIZE_PT
}

fn find_inherited(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page_id;
    for _ in 0..32 {
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(v) = dict.get(key) {
            return Some(v.clone());
        }
        id = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

fn number(o: &Object) -> Option<f32> {
    match o {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

/// Ajoute la police aux ressources de la page (héritées ou propres, directes ou référencées).
fn add_font(doc: &mut Document, page_id: ObjectId, font_id: ObjectId) -> Result<(), String> {
    let has_own = doc.get_dictionary(page_id).map(|d| d.has(b"Resources")).unwrap_or(false);
    if !has_own {
        // Ressources héritées : on les recopie sur la page avant d'y ajouter la police.
        let inherited = match find_inherited(doc, page_id, b"Resources") {
            Some(Object::Reference(r)) => doc.get_object(r).cloned().unwrap_or(Object::Dictionary(Default::default())),
            Some(o) => o,
            None => Object::Dictionary(Default::default()),
        };
        doc.get_object_mut(page_id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?
            .set("Resources", inherited);
    }
    let fonts_ref = {
        let res = doc.get_or_create_resources(page_id).and_then(Object::as_dict_mut).map_err(|e| e.to_string())?;
        match res.get(b"Font") {
            Ok(Object::Reference(r)) => Some(*r),
            Ok(Object::Dictionary(_)) => None,
            _ => {
                res.set("Font", lopdf::Dictionary::new());
                None
            }
        }
    };
    let fonts = match fonts_ref {
        Some(r) => doc.get_object_mut(r).and_then(Object::as_dict_mut),
        None => doc
            .get_or_create_resources(page_id)
            .and_then(Object::as_dict_mut)
            .and_then(|res| res.get_mut(b"Font"))
            .and_then(Object::as_dict_mut),
    }
    .map_err(|e| e.to_string())?;
    fonts.set(FONT_KEY, Object::Reference(font_id));
    Ok(())
}

/// Écrit « n / total » sur chaque page. `margin_bottom_mm` sert à placer le texte dans la marge.
pub fn stamp(pdf: &Path, margin_bottom_mm: u32) -> Result<(), String> {
    let mut doc = Document::load(pdf).map_err(|e| format!("lecture du PDF : {e}"))?;
    let pages = doc.get_pages();
    let total = pages.len();
    if total == 0 {
        return Ok(());
    }
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let margin_pt = margin_bottom_mm as f32 * 72.0 / 25.4;
    let baseline = (margin_pt * BASELINE_RATIO).max(SIZE_PT);

    for (n, page_id) in pages {
        let width = find_inherited(&doc, page_id, b"MediaBox")
            .and_then(|o| match o {
                Object::Array(a) if a.len() == 4 => Some(number(&a[2])? - number(&a[0])?),
                _ => None,
            })
            .unwrap_or(595.0);
        let text = format!("{n} / {total}");
        let x = (width - text_width(&text)) / 2.0;
        add_font(&mut doc, page_id, font_id)?;

        // L'original laisse sa matrice de page active : on isole son contenu entre q et Q.
        let before = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
        let after = format!(
            "Q\nq\n{} {} {} rg\nBT\n/{FONT_KEY} {SIZE_PT} Tf\n{x:.2} {baseline:.2} Td\n({text}) Tj\nET\nQ\n",
            COLOR[0], COLOR[1], COLOR[2]
        );
        let after = doc.add_object(Stream::new(dictionary! {}, after.into_bytes()));
        let mut contents: Vec<Object> = vec![Object::Reference(before)];
        contents.extend(doc.get_page_contents(page_id).into_iter().map(Object::Reference));
        contents.push(Object::Reference(after));
        doc.get_object_mut(page_id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?
            .set("Contents", Object::Array(contents));
    }
    doc.save(pdf).map_err(|e| format!("écriture du PDF : {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn widths() {
        assert!((super::text_width("1 / 8") - (556.0 * 2.0 + 278.0 * 3.0) / 1000.0 * 6.0).abs() < 1e-4);
    }
}
