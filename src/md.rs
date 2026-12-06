//! Minimal Markdown / HTML-ish renderer for project descriptions (headings, lists, quotes, code, rules).
use crate::theme::*;
use eframe::egui::{self, Frame, Margin, RichText, Rounding, Ui};

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
}

/// `[text](url)` starting at `cs[i] == '['`: (text, end index after ')').
fn link_at(cs: &[char], i: usize) -> Option<(String, usize)> {
    let close = (i + 1..cs.len()).find(|&j| cs[j] == ']')?;
    if cs.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = (close + 2..cs.len()).find(|&j| cs[j] == ')')?;
    Some((cs[i + 1..close].iter().collect(), end + 1))
}

fn skip_paren(cs: &[char], i: usize) -> Option<usize> {
    // cs[i] == ']' and cs[i+1] == '(' -> index after ')'
    (i + 2..cs.len()).find(|&j| cs[j] == ')').map(|e| e + 1)
}

fn inline(s: &str) -> String {
    let cs: Vec<char> = strip_tags(s).chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '!' && cs.get(i + 1) == Some(&'[') {
            // image: drop it entirely
            if let Some((_, end)) = link_at(&cs, i + 1) {
                i = end;
                continue;
            }
        }
        if c == '[' && cs.get(i + 1) == Some(&'!') {
            i += 1; // badge link wrapping an image
            continue;
        }
        if c == '[' {
            if let Some((text, end)) = link_at(&cs, i) {
                out.push_str(&text);
                i = end;
                continue;
            }
        }
        if c == ']' && cs.get(i + 1) == Some(&'(') {
            if let Some(end) = skip_paren(&cs, i) {
                i = end;
                continue;
            }
        }
        if (c == '*' || c == '_') && cs.get(i + 1) == Some(&c) {
            i += 2;
            continue;
        }
        if c == '`' {
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.trim().to_string()
}

pub fn render(ui: &mut Ui, src: &str) {
    let mut in_code = false;
    let mut code = String::new();
    for raw in src.lines().take(700) {
        let t = raw.trim();
        if t.starts_with("```") {
            if in_code {
                Frame::none().fill(BG).rounding(Rounding::same(8.0)).inner_margin(Margin::same(10.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(code.trim_end()).monospace().size(12.5).color(MUTED));
                });
                code.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code.push_str(raw);
            code.push('\n');
            continue;
        }
        if t.is_empty() {
            ui.add_space(2.0);
            continue;
        }
        if t.starts_with("---") || t.starts_with("***") {
            ui.separator();
            continue;
        }
        if t.starts_with('|') {
            if t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                continue;
            }
            ui.label(RichText::new(inline(t)).size(12.5).color(MUTED));
            continue;
        }
        let hashes = t.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            let size = [0.0, 22.0, 19.0, 17.0, 15.5, 15.0, 14.0][hashes];
            ui.add_space(6.0);
            ui.label(RichText::new(inline(&t[hashes..])).size(size).color(TEXT).strong());
            continue;
        }
        let body = inline(t);
        if body.is_empty() {
            continue;
        }
        if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ ")) {
            ui.label(RichText::new(format!("•  {}", inline(rest))).size(14.0).color(TEXT));
        } else if let Some(rest) = t.strip_prefix('>') {
            ui.label(RichText::new(inline(rest)).size(14.0).italics().color(MUTED));
        } else {
            ui.label(RichText::new(body).size(14.0).color(TEXT));
        }
    }
    let _ = egui::Id::NULL;
}
