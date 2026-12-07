//! Markdown / HTML renderer for project descriptions: headings, bold/italic/code, links,
//! lists, quotes, tables, code blocks, images and video cards (YouTube etc.).
use crate::icons::Icons;
use crate::theme::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Frame, Margin, Rect, RichText, CornerRadius, Sense, Stroke, Ui};

// ---------- HTML -> markdown ----------

fn attr(tag: &str, name: &str) -> String {
    let low = tag.to_lowercase();
    let Some(p) = low.find(&format!("{name}=")) else { return String::new() };
    let rest = &tag[p + name.len() + 1..];
    let mut ch = rest.chars();
    match ch.next() {
        Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or("").to_string(),
        Some(_) => rest.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").to_string(),
        None => String::new(),
    }
}

fn handle_tag(tag: &str, out: &mut String, links: &mut Vec<(usize, String)>) {
    let t = tag.trim();
    if t.starts_with("!--") {
        return;
    }
    let closing = t.starts_with('/');
    let body = t.trim_start_matches('/');
    let name: String = body.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    match name.as_str() {
        "br" => out.push('\n'),
        "hr" => out.push_str("\n---\n"),
        "p" | "div" | "tr" | "ul" | "ol" | "table" | "details" | "summary" | "center" | "section" | "blockquote" => out.push('\n'),
        "li" => out.push_str(if closing { "\n" } else { "\n- " }),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            if closing {
                out.push('\n');
            } else {
                let n = name[1..].parse::<usize>().unwrap_or(2);
                out.push('\n');
                out.push_str(&"#".repeat(n));
                out.push(' ');
            }
        }
        "b" | "strong" => out.push_str("**"),
        "i" | "em" => out.push('*'),
        "code" => out.push('`'),
        "td" | "th" => out.push_str(" | "),
        "a" if !closing => links.push((out.len(), attr(body, "href"))),
        "a" => {
            if let Some((pos, href)) = links.pop() {
                let inner = out.split_off(pos);
                if inner.contains("![](") || href.is_empty() {
                    out.push_str(&inner);
                } else {
                    let inner = inner.split_whitespace().collect::<Vec<_>>().join(" ");
                    out.push_str(&format!("[{inner}]({href})"));
                }
            }
        }
        "img" | "iframe" | "video" | "source" | "embed" if !closing => {
            let src = attr(body, "src");
            if !src.is_empty() {
                out.push_str(&format!("\n![]({src})\n"));
            }
        }
        _ => {}
    }
}

pub fn html_to_md(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut links: Vec<(usize, String)> = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '<' && cs.get(i + 1).map_or(false, |c| c.is_ascii_alphabetic() || *c == '/' || *c == '!') {
            if let Some(j) = (i + 1..cs.len()).find(|&j| cs[j] == '>') {
                let tag: String = cs[i + 1..j].iter().collect();
                handle_tag(&tag, &mut out, &mut links);
                i = j + 1;
                continue;
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// Converts HTML outside fenced code blocks.
fn normalize(src: &str) -> String {
    let mut out = String::new();
    let mut chunk = String::new();
    let mut in_code = false;
    for line in src.lines() {
        if line.trim_start().starts_with("```") {
            if !in_code {
                out.push_str(&html_to_md(&chunk));
                chunk.clear();
            }
            in_code = !in_code;
            out.push_str(line);
            out.push('\n');
        } else if in_code {
            out.push_str(line);
            out.push('\n');
        } else {
            chunk.push_str(line);
            chunk.push('\n');
        }
    }
    out.push_str(&html_to_md(&chunk));
    out
}

// ---------- inline ----------

#[derive(Clone)]
enum Tok {
    Text(String, bool, bool, bool), // text, bold, italic, code
    Link(String, String),
    Img(String),
}

/// `[text](url)` at cs[i] == '[': (text, url, end index after ')').
fn link_at(cs: &[char], i: usize) -> Option<(String, String, usize)> {
    let close = (i + 1..cs.len()).find(|&j| cs[j] == ']')?;
    if cs.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = (close + 2..cs.len()).find(|&j| cs[j] == ')')?;
    let raw: String = cs[close + 2..end].iter().collect();
    let url = raw.split_whitespace().next().unwrap_or("").to_string();
    Some((cs[i + 1..close].iter().collect(), url, end + 1))
}

fn at(cs: &[char], i: usize, pat: &str) -> bool {
    pat.chars().enumerate().all(|(k, c)| cs.get(i + k) == Some(&c))
}

fn tokenize(s: &str) -> Vec<Tok> {
    let cs: Vec<char> = s.chars().collect();
    let mut toks: Vec<Tok> = Vec::new();
    let mut buf = String::new();
    let (mut b, mut it, mut cd) = (false, false, false);
    let mut i = 0;
    fn flush(toks: &mut Vec<Tok>, buf: &mut String, b: bool, it: bool, cd: bool) {
        if !buf.is_empty() {
            toks.push(Tok::Text(std::mem::take(buf), b, it, cd));
        }
    }
    while i < cs.len() {
        let c = cs[i];
        if cd && c != '`' {
            buf.push(c);
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < cs.len() {
            buf.push(cs[i + 1]);
            i += 2;
            continue;
        }
        if c == '!' && cs.get(i + 1) == Some(&'[') {
            if let Some((_, url, end)) = link_at(&cs, i + 1) {
                flush(&mut toks, &mut buf, b, it, cd);
                toks.push(Tok::Img(url));
                i = end;
                continue;
            }
        }
        if c == '[' && cs.get(i + 1) == Some(&'!') {
            i += 1; // link wrapping an image
            continue;
        }
        if c == '[' {
            if let Some((text, url, end)) = link_at(&cs, i) {
                flush(&mut toks, &mut buf, b, it, cd);
                let text: String = text.replace("**", "").replace('`', "");
                if url.is_empty() {
                    toks.push(Tok::Text(text, b, it, cd));
                } else {
                    toks.push(Tok::Link(text, url));
                }
                i = end;
                continue;
            }
        }
        if c == ']' && cs.get(i + 1) == Some(&'(') {
            if let Some(e) = (i + 2..cs.len()).find(|&j| cs[j] == ')') {
                i = e + 1;
                continue;
            }
        }
        if (c == '*' || c == '_') && cs.get(i + 1) == Some(&c) {
            flush(&mut toks, &mut buf, b, it, cd);
            b = !b;
            i += 2;
            continue;
        }
        if c == '*' && (it || cs.get(i + 1).map_or(false, |n| !n.is_whitespace())) {
            flush(&mut toks, &mut buf, b, it, cd);
            it = !it;
            i += 1;
            continue;
        }
        if c == '`' {
            flush(&mut toks, &mut buf, b, it, cd);
            cd = !cd;
            i += 1;
            continue;
        }
        if c == 'h' && (at(&cs, i, "https://") || at(&cs, i, "http://")) && (i == 0 || !cs[i - 1].is_alphanumeric()) {
            let end = (i..cs.len()).find(|&j| cs[j].is_whitespace() || matches!(cs[j], ')' | ']' | '<' | '>')).unwrap_or(cs.len());
            let url: String = cs[i..end].iter().collect::<String>().trim_end_matches(['.', ',', ';', ':', '!']).to_string();
            flush(&mut toks, &mut buf, b, it, cd);
            let n = url.chars().count();
            toks.push(Tok::Link(url.clone(), url));
            i += n.max(1);
            continue;
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut toks, &mut buf, b, it, cd);
    toks
}

fn plain(toks: &[Tok]) -> String {
    toks.iter()
        .map(|t| match t {
            Tok::Text(s, ..) => s.clone(),
            Tok::Link(s, _) => s.clone(),
            Tok::Img(_) => String::new(),
        })
        .collect()
}

// ---------- media ----------

pub fn youtube_id(u: &str) -> Option<String> {
    let take = |rest: &str| -> Option<String> {
        let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        (!id.is_empty()).then_some(id)
    };
    for pat in ["youtube.com/embed/", "youtube-nocookie.com/embed/", "youtu.be/", "youtube.com/shorts/"] {
        if let Some(p) = u.find(pat) {
            if let Some(id) = take(&u[p + pat.len()..]) {
                return Some(id);
            }
        }
    }
    if u.contains("youtube.com/watch") {
        if let Some(p) = u.find("v=") {
            return take(&u[p + 2..]);
        }
    }
    None
}

fn is_video(u: &str) -> bool {
    let l = u.to_lowercase();
    l.contains("vimeo.com/") || l.contains("twitch.tv/") || [".mp4", ".webm", ".mov", ".mkv"].iter().any(|e| l.split('?').next().unwrap_or("").ends_with(e))
}

fn video_card(ui: &mut Ui, ctx: &egui::Context, icons: &Icons, url: &str) {
    let yt = youtube_id(url);
    let link = match &yt {
        Some(id) => format!("https://www.youtube.com/watch?v={id}"),
        None => url.to_string(),
    };
    let key = yt.clone().unwrap_or_else(|| url.to_string());
    let w = ui.available_width().min(640.0);
    let size = vec2(w, w * 9.0 / 16.0);
    if crate::player::inline_active().as_deref() == Some(key.as_str()) {
        // Playing inline: the WebView child sits exactly on this rect while it is fully visible.
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(10), Color32::BLACK);
        let clip = ui.clip_rect();
        let layer = ui.layer_id();
        let uncovered = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom(), rect.center()]
            .iter()
            .all(|p| ctx.layer_id_at(*p).map(|l| l == layer).unwrap_or(true));
        if clip.contains_rect(rect) && uncovered {
            crate::player::inline_place(&key, rect);
        } else {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Paused", FontId::proportional(14.0), MUTED);
        }
        ui.horizontal(|ui| {
            if ui.small_button("✕ Close video").clicked() {
                crate::player::inline_stop();
            }
            if ui.small_button("Open in browser").clicked() {
                crate::player::inline_stop();
                crate::store::open_url(&link);
            }
        });
        return;
    }
    let thumb = yt.as_ref().and_then(|id| icons.url_px(ctx, &format!("https://img.youtube.com/vi/{id}/mqdefault.jpg"), 640));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hov = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), col_bg());
    if let Some(t) = &thumb {
        p.add(egui::epaint::RectShape::filled(rect, CornerRadius::same(10), Color32::WHITE).with_texture(t.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))));
    }
    p.rect_filled(rect, CornerRadius::same(10), Color32::from_black_alpha((60.0 * (1.0 - hov)) as u8));
    p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, col_card_hover()), egui::StrokeKind::Inside);
    let c = rect.center();
    if yt.is_some() {
        // YouTube-style play button
        let r = Rect::from_center_size(c, vec2(68.0, 48.0) * (1.0 + 0.08 * hov));
        p.rect_filled(r, CornerRadius::same(14), if hov > 0.5 { Color32::from_rgb(255, 0, 0) } else { Color32::from_black_alpha(200) });
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-9.0, -11.0), c + vec2(13.0, 0.0), c + vec2(-9.0, 11.0)], Color32::WHITE, Stroke::NONE));
    } else {
        p.circle_filled(c, 30.0, Color32::from_black_alpha(190));
        p.text(c, Align2::CENTER_CENTER, "▶", FontId::proportional(26.0), Color32::WHITE);
    }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        crate::player::inline_play(&key, yt.as_deref(), &link);
    }
}

fn image_block(ui: &mut Ui, ctx: &egui::Context, icons: &Icons, url: &str, shown: &mut usize) {
    if youtube_id(url).is_some() || is_video(url) {
        video_card(ui, ctx, icons, url);
        return;
    }
    if *shown >= 40 {
        return;
    }
    *shown += 1;
    if let Some(t) = icons.url_px(ctx, url, 900) {
        let sz = t.size_vec2();
        let scale = (ui.available_width() / sz.x).min(1.0);
        ui.add(egui::Image::new(&t).fit_to_exact_size(sz * scale).corner_radius(CornerRadius::same(8)));
    }
}

// ---------- blocks ----------

struct Ctx<'a> {
    ctx: &'a egui::Context,
    icons: &'a Icons,
    shown: usize,
    tables: usize,
}

fn draw_run(ui: &mut Ui, run: &[Tok], size: f32, color: Color32, indent: f32, prefix: Option<&str>) {
    if run.is_empty() && prefix.is_none() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if indent > 0.0 {
            ui.add_space(indent);
        }
        if let Some(p) = prefix {
            ui.label(RichText::new(p).size(size).color(MUTED));
        }
        for t in run {
            match t {
                Tok::Text(s, b, it, cd) => {
                    let mut rt = RichText::new(s).size(size).color(color);
                    if *b {
                        rt = rt.strong().color(Color32::WHITE);
                    }
                    if *it {
                        rt = rt.italics();
                    }
                    if *cd {
                        rt = rt.monospace().background_color(col_card_hover());
                    }
                    ui.label(rt);
                }
                Tok::Link(s, u) => {
                    ui.add(egui::Hyperlink::from_label_and_url(RichText::new(s).size(size).color(col_accent()).underline(), u.clone()));
                }
                Tok::Img(_) => {}
            }
        }
    });
}

/// Text runs and pictures of one line / paragraph.
fn draw_inline(ui: &mut Ui, k: &mut Ctx, text: &str, size: f32, color: Color32, indent: f32, prefix: Option<&str>) {
    let toks = tokenize(text);
    // a lone video link becomes a video card
    if let [Tok::Link(_, u)] = toks.as_slice() {
        if youtube_id(u).is_some() {
            video_card(ui, k.ctx, k.icons, u);
            return;
        }
    }
    let mut run: Vec<Tok> = Vec::new();
    let mut first = true;
    for t in toks {
        if let Tok::Img(u) = &t {
            draw_run(ui, &run, size, color, indent, if first { prefix } else { None });
            if !run.is_empty() {
                first = false;
            }
            run.clear();
            image_block(ui, k.ctx, k.icons, u, &mut k.shown);
        } else {
            run.push(t);
        }
    }
    draw_run(ui, &run, size, color, indent, if first { prefix } else { None });
}

fn flush_para(ui: &mut Ui, k: &mut Ctx, para: &mut String) {
    if !para.trim().is_empty() {
        draw_inline(ui, k, para.trim(), 14.0, TEXT, 0.0, None);
        ui.add_space(4.0);
    }
    para.clear();
}

fn flush_table(ui: &mut Ui, k: &mut Ctx, rows: &mut Vec<Vec<String>>) {
    if rows.is_empty() {
        return;
    }
    k.tables += 1;
    egui::Grid::new(("md_table", k.tables)).striped(true).spacing(vec2(18.0, 6.0)).show(ui, |ui| {
        for (ri, r) in rows.iter().enumerate() {
            for c in r {
                let text = plain(&tokenize(c));
                let mut rt = RichText::new(text).size(13.0).color(if ri == 0 { Color32::WHITE } else { TEXT });
                if ri == 0 {
                    rt = rt.strong();
                }
                ui.label(rt);
            }
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    rows.clear();
}

pub fn render(ui: &mut Ui, ctx: &egui::Context, icons: &Icons, src: &str) {
    let src = normalize(src);
    let mut k = Ctx { ctx, icons, shown: 0, tables: 0 };
    let mut para = String::new();
    let mut table: Vec<Vec<String>> = Vec::new();
    let mut in_code = false;
    let mut code = String::new();
    for raw in src.lines().take(1500) {
        let t = raw.trim();
        if t.starts_with("```") {
            flush_para(ui, &mut k, &mut para);
            if in_code {
                Frame::NONE.fill(col_bg()).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(code.trim_end()).monospace().size(12.5).color(MUTED));
                });
                ui.add_space(4.0);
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
        if t.starts_with('|') {
            flush_para(ui, &mut k, &mut para);
            let cells: Vec<String> = t.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            if !cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':'))) {
                table.push(cells);
            }
            continue;
        }
        flush_table(ui, &mut k, &mut table);
        if t.is_empty() {
            flush_para(ui, &mut k, &mut para);
            continue;
        }
        if t.starts_with("---") || t.starts_with("***") || t.starts_with("___") {
            flush_para(ui, &mut k, &mut para);
            ui.separator();
            continue;
        }
        let hashes = t.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            flush_para(ui, &mut k, &mut para);
            let size = [0.0, 30.0, 25.0, 21.0, 18.0, 16.0, 15.0][hashes];
            ui.add_space(8.0);
            draw_inline(ui, &mut k, t[hashes..].trim(), size, Color32::WHITE, 0.0, None);
            if hashes <= 2 {
                ui.separator();
            }
            ui.add_space(2.0);
            continue;
        }
        let indent = (raw.len() - raw.trim_start().len()) as f32 * 7.0;
        let bullet = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ "));
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        let ordered = (digits > 0 && t[digits..].starts_with(". ")).then(|| (&t[..digits + 1], &t[digits + 2..]));
        if let Some(rest) = bullet {
            flush_para(ui, &mut k, &mut para);
            draw_inline(ui, &mut k, rest, 14.0, TEXT, indent + 6.0, Some("•  "));
        } else if let Some((num, rest)) = ordered {
            flush_para(ui, &mut k, &mut para);
            draw_inline(ui, &mut k, rest, 14.0, TEXT, indent + 6.0, Some(&format!("{num}  ")));
        } else if let Some(rest) = t.strip_prefix('>') {
            flush_para(ui, &mut k, &mut para);
            Frame::NONE.fill(col_panel()).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                draw_inline(ui, &mut k, rest.trim(), 14.0, MUTED, 0.0, None);
            });
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(t);
        }
    }
    flush_table(ui, &mut k, &mut table);
    flush_para(ui, &mut k, &mut para);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_headings_links_media() {
        let m = html_to_md("<h2>Install</h2><p>See <a href=\"https://a.b/c\">docs</a></p><a href=\"x\"><img src=\"https://i/p.png\"></a><iframe src=\"https://www.youtube.com/embed/abc_123\"></iframe>");
        assert!(m.contains("## Install"));
        assert!(m.contains("[docs](https://a.b/c)"));
        assert!(m.contains("![](https://i/p.png)"));
        assert!(m.contains("![](https://www.youtube.com/embed/abc_123)"));
    }

    #[test]
    fn inline_tokens() {
        let t = tokenize("a **b** [l](https://x.y) ![i](https://p/q.png) https://z.w.");
        assert!(t.iter().any(|t| matches!(t, Tok::Text(s, true, ..) if s == "b")));
        assert!(t.iter().any(|t| matches!(t, Tok::Link(s, u) if s == "l" && u == "https://x.y")));
        assert!(t.iter().any(|t| matches!(t, Tok::Img(u) if u == "https://p/q.png")));
        assert!(t.iter().any(|t| matches!(t, Tok::Link(_, u) if u == "https://z.w")));
        let badge = tokenize("[![b](https://i/b.png)](https://t)");
        assert_eq!(badge.len(), 1);
    }

    #[test]
    fn youtube() {
        assert_eq!(youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_id("https://youtu.be/abc-1").as_deref(), Some("abc-1"));
        assert!(youtube_id("https://example.com").is_none());
    }
}
