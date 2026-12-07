//! HTML -> markdown conversion for project descriptions (UI-free).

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
