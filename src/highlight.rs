//! Coloration des blocs de code, sur le modèle de md2html.py `highlight_code` (l.36).
//!
//! Le texte est découpé par la grammaire du langage, puis chaque morceau reçoit la même
//! classe courte que Pygments (`k`, `s`, `c`, `m`, `nf`…), que la feuille de style de
//! l'original colore avec ses variables `--t-*`.

use std::sync::OnceLock;
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// md2html.py LANG_FALLBACK (l.30) : langages inconnus ramenés au plus proche.
fn fallback(lang: &str) -> &str {
    match lang {
        "razor" | "cshtml" => "csharp",
        "vue" | "svelte" => "html",
        other => other,
    }
}

fn find_syntax(lang: &str) -> Option<&'static SyntaxReference> {
    let ss = syntaxes();
    let alias = match lang {
        "csharp" | "c#" => "cs",
        "javascript" | "node" => "js",
        "typescript" | "ts" => "js",
        "python3" | "py3" => "py",
        "shell" | "bash" | "zsh" | "console" => "sh",
        "powershell" | "ps1" | "pwsh" => "sh",
        "yml" => "yaml",
        "c++" => "cpp",
        "golang" => "go",
        "rs" => "rust",
        other => other,
    };
    ss.find_syntax_by_token(alias).filter(|s| s.name != "Plain Text")
}

/// Classe Pygments pour une portée de grammaire (la première qui correspond l'emporte).
fn class_for(scope: &str) -> Option<&'static str> {
    const RULES: &[(&str, &str)] = &[
        ("comment", "c"),
        ("invalid", "err"),
        ("keyword.operator", "o"),
        ("keyword", "k"),
        ("storage.type", "kt"),
        ("storage", "k"),
        ("constant.character.escape", "se"),
        ("string", "s"),
        ("constant.numeric", "m"),
        ("constant.language", "kc"),
        ("constant", "no"),
        ("variable.language", "bp"),
        ("meta.annotation", "nd"),
        ("entity.name.function", "nf"),
        ("support.function", "nf"),
        ("variable.function", "nf"),
        ("entity.name.tag", "nt"),
        ("entity.other.attribute-name", "na"),
        ("entity.name.class", "nc"),
        ("entity.name.type", "nc"),
        ("entity.name.namespace", "nn"),
        ("entity.other.inherited-class", "nc"),
        ("support.class", "nc"),
        ("support.type", "nc"),
        ("entity.name.label", "nl"),
    ];
    RULES.iter().find(|(prefix, _)| scope.starts_with(prefix)).map(|(_, c)| *c)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn colour(code: &str, syntax: &SyntaxReference) -> Option<String> {
    let ss = syntaxes();
    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut out = String::new();
    let mut pending: (Option<&'static str>, String) = (None, String::new());
    let flush = |out: &mut String, cls: Option<&'static str>, text: &str| {
        if text.is_empty() {
            return;
        }
        match cls {
            Some(c) => out.push_str(&format!("<span class=\"{c}\">{}</span>", escape(text))),
            None => out.push_str(&escape(text)),
        }
    };
    let current = |stack: &ScopeStack| {
        stack.as_slice().iter().rev().find_map(|s| class_for(&s.build_string()))
    };
    for line in LinesWithEndings::from(code) {
        let ops = state.parse_line(line, ss).ok()?;
        let mut last = 0;
        for (i, op) in ops {
            let i = i.min(line.len());
            if i > last {
                let cls = current(&stack);
                if cls != pending.0 {
                    flush(&mut out, pending.0, &pending.1);
                    pending = (cls, String::new());
                }
                pending.1.push_str(&line[last..i]);
                last = i;
            }
            stack.apply(&op).ok()?;
        }
        if last < line.len() {
            let cls = current(&stack);
            if cls != pending.0 {
                flush(&mut out, pending.0, &pending.1);
                pending = (cls, String::new());
            }
            pending.1.push_str(&line[last..]);
        }
    }
    flush(&mut out, pending.0, &pending.1);
    Some(out)
}

/// Bloc `<pre><code class="language-xx">…</code></pre>` comme highlight_code : coloré si le
/// langage est connu, sinon le texte tel quel.
pub fn code_block(code: &str, info: &str) -> String {
    let lang = info.split_whitespace().next().unwrap_or("").to_lowercase();
    let lang = fallback(&lang).to_string();
    let body = if lang.is_empty() {
        None
    } else {
        find_syntax(&lang).and_then(|s| colour(code, s))
    };
    let body = body.unwrap_or_else(|| escape(code));
    let cls = if lang.is_empty() { String::new() } else { format!(" class=\"language-{}\"", escape(&lang).replace('"', "&quot;")) };
    format!("<pre><code{cls}>{body}</code></pre>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_is_coloured() {
        let h = code_block("fn main() { let x = 42; // ok\n}\n", "rust");
        assert!(h.starts_with("<pre><code class=\"language-rust\">"));
        assert!(h.contains("<span class=\"k\">") || h.contains("<span class=\"kt\">"), "{h}");
        assert!(h.contains("<span class=\"c\">"), "{h}");
        assert!(h.contains("<span class=\"m\">42</span>"), "{h}");
    }

    #[test]
    fn unknown_language_is_plain() {
        let h = code_block("a < b\n", "inconnu");
        assert_eq!(h, "<pre><code class=\"language-inconnu\">a &lt; b\n</code></pre>\n");
        assert_eq!(code_block("x\n", ""), "<pre><code>x\n</code></pre>\n");
    }

    #[test]
    fn razor_falls_back_to_csharp() {
        assert!(code_block("var x = 1;\n", "razor").contains("class=\"language-csharp\""));
    }
}
