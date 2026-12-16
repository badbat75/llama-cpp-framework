//! The pages of docs\: front matter, the checks of docs\AGENTS.md, and the
//! markdown rendered to HTML with charts drawn and citations linked.

use crate::chart::{self, Spec};
use crate::data::Db;
use crate::{esc, REPO};
use pulldown_cmark::{html, CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd};
use std::path::Path;

pub struct Page {
    /// The file name in docs\: `qwen3.8_27b.md`.
    pub file: String,
    /// The output name without `.html`: `index` for README.md.
    pub stem: String,
    pub meta: Vec<(String, String)>,
    pub body: String,
}

impl Page {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.meta.iter().find(|m| m.0 == k).map(|m| m.1.as_str())
    }

    /// A `[a, b]` list of the front matter (empty when absent).
    pub fn list(&self, k: &str) -> Vec<String> {
        let v = self
            .get(k)
            .unwrap_or("")
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        v.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    pub fn title(&self) -> &str {
        self.get("title").unwrap_or(&self.file)
    }

    /// The campaigns the text cites, as "campaign `name`", in order of first use.
    pub fn citations(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut rest = self.body.as_str();
        while let Some(i) = rest.find("campaign `") {
            rest = &rest[i + "campaign `".len()..];
            if let Some(j) = rest.find('`') {
                let name = &rest[..j];
                if !name.is_empty()
                    && !name.contains(char::is_whitespace)
                    && !out.iter().any(|n| n == name)
                {
                    out.push(name.to_string());
                }
            }
        }
        out
    }

    /// The source of every `bench-chart` block.
    pub fn charts(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur: Option<String> = None;
        for line in self.body.lines() {
            match &mut cur {
                None if line.trim_start().starts_with("```bench-chart") => {
                    cur = Some(String::new())
                }
                Some(_) if line.trim_start().starts_with("```") => out.push(cur.take().unwrap()),
                Some(c) => {
                    c.push_str(line);
                    c.push('\n');
                }
                None => {}
            }
        }
        out
    }
}

pub fn load_all(dir: &Path) -> Result<Vec<Page>, String> {
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".md") && f != "AGENTS.md")
        .collect();
    files.sort_by_key(|f| (f != "README.md", f.clone()));
    files
        .into_iter()
        .map(|file| {
            let text = std::fs::read_to_string(dir.join(&file))
                .map_err(|e| format!("docs/{file}: {e}"))?
                .replace("\r\n", "\n");
            let (meta, body) = split_front(&text);
            let stem = if file == "README.md" {
                "index".to_string()
            } else {
                file.trim_end_matches(".md").to_string()
            };
            Ok(Page {
                file,
                stem,
                meta,
                body: body.to_string(),
            })
        })
        .collect()
}

fn split_front(s: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = s.strip_prefix("---\n") else {
        return (Vec::new(), s);
    };
    let Some(end) = rest.find("\n---\n") else {
        return (Vec::new(), s);
    };
    let meta = rest[..end]
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| {
            (
                k.trim().to_string(),
                v.split(" #").next().unwrap_or("").trim().to_string(),
            )
        })
        .collect();
    (meta, rest[end + 5..].trim_start_matches('\n'))
}

const REQUIRED_GPU: [&str; 6] = [
    "Runtime prerequisites",
    "Device facts",
    "Settings",
    "Choices that look better than they measure",
    "Checking a configuration",
    "Not yet measured (placeholders)",
];
const REQUIRED_MODEL: [&str; 4] = [
    "Model facts",
    "Recommended settings",
    "Choices that look better than they measure",
    "Not yet measured (placeholders)",
];
const REQUIRED_ENGINE: [&str; 5] = [
    "Engine facts",
    "Settings",
    "Choices that look better than they measure",
    "Profiling",
    "Not yet measured (placeholders)",
];

/// The rules of docs\AGENTS.md a program can check; each problem names its page.
pub fn check(p: &Page, db: &Db) -> Vec<String> {
    let mut errs = Vec::new();
    let mut err = |m: String| errs.push(format!("docs/{}: {m}", p.file));
    if p.meta.is_empty() {
        err("no front matter".into());
        return errs;
    }
    let ty = p.get("type").unwrap_or("");
    for k in ["title", "type", "updated"] {
        if p.get(k).is_none_or(str::is_empty) {
            err(format!("front matter has no `{k}`"));
        }
    }
    let required: &[&str] = match ty {
        "gpu" => &REQUIRED_GPU,
        "model" => &REQUIRED_MODEL,
        "engine" => &REQUIRED_ENGINE,
        "reference" => &[],
        t => {
            err(format!(
                "unknown type `{t}` (gpu, model, engine or reference)"
            ));
            &[]
        }
    };
    let keys: &[&str] = match ty {
        "gpu" | "model" => &["status", "platforms", "llama-cpp"],
        "engine" => &["status", "platforms", "engine"],
        _ => &[],
    };
    for k in keys {
        if p.get(k).is_none_or(str::is_empty) {
            err(format!("front matter has no `{k}`"));
        }
    }
    for g in p.list("gpus") {
        if !db.gpus.contains(&g) {
            err(format!("gpus: no GPU named `{g}` in bench.db"));
        }
    }
    for m in p.list("models") {
        if !db.models.iter().any(|n| n.starts_with(&m)) {
            err(format!(
                "models: no model name in bench.db starts with `{m}`"
            ));
        }
    }
    let heads: Vec<(u32, String)> = p
        .body
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .filter_map(|h| h.split_once(". "))
        .filter_map(|(n, t)| Some((n.parse().ok()?, t.to_string())))
        .collect();
    if heads.iter().enumerate().any(|(i, h)| h.0 as usize != i + 1) {
        err(format!("sections are not numbered 1..{}", heads.len()));
    }
    for r in required {
        if !heads
            .iter()
            .any(|(_, t)| t == r || t.starts_with(&format!("{r} (")))
        {
            err(format!("no `## N. {r}` section"));
        }
    }
    for c in p.citations() {
        if db.campaign(&c).is_none() {
            err(format!(
                "cites campaign `{c}`, which bench.db does not hold"
            ));
        }
    }
    for (i, src) in p.charts().iter().enumerate() {
        if let Err(e) = Spec::parse(src).and_then(|s| chart::build(&s, db).map(|_| ())) {
            err(format!("bench-chart {}: {e}", i + 1));
        }
    }
    errs
}

/// The page body as HTML. `base` is the path back to the site root ("" or "../").
pub fn render(p: &Page, pages: &[Page], db: &Db, base: &str) -> String {
    let campaign_href = |c: &str| format!("{base}campaigns/{c}.html");
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    let mut out: Vec<Event> = Vec::new();
    let mut chart_src: Option<String> = None;
    let mut after_campaign = false;
    for ev in Parser::new_ext(&p.body, opts) {
        let next = matches!(&ev, Event::Text(t) if t.ends_with("campaign "));
        match ev {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref lang)))
                if lang.as_ref() == "bench-chart" =>
            {
                chart_src = Some(String::new());
            }
            Event::Text(t) if chart_src.is_some() => chart_src.as_mut().unwrap().push_str(&t),
            Event::End(TagEnd::CodeBlock) if chart_src.is_some() => {
                let src = chart_src.take().unwrap();
                let html =
                    match Spec::parse(&src).and_then(|s| chart::build(&s, db).map(|d| (s, d))) {
                        Ok((s, d)) => chart::svg(&s, &d, &campaign_href),
                        Err(e) => format!("<p class=\"bad\">chart: {}</p>", esc(&e)),
                    };
                out.push(Event::Html(html.into()));
            }
            Event::Code(c) if after_campaign && db.campaign(&c).is_some() => {
                out.push(Event::Html(
                    format!(
                        "<a href=\"{}\"><code>{}</code></a>",
                        campaign_href(&c),
                        esc(&c)
                    )
                    .into(),
                ));
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => out.push(Event::Start(Tag::Link {
                link_type,
                dest_url: link(&dest_url, pages, base).into(),
                title,
                id,
            })),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => out.push(Event::Start(Tag::Image {
                link_type,
                dest_url: link(&dest_url, pages, base).into(),
                title,
                id,
            })),
            ev => out.push(ev),
        }
        after_campaign = next;
    }
    contents(&mut out);
    let mut s = String::new();
    html::push_html(&mut s, out.into_iter());
    s
}

/// Gives every `##` and `###` heading the anchor GitHub gives it and inserts
/// the page index (those headings, nested) after the `#` title, or on top
/// when the page has none. A page with fewer than two `##` gets no index.
fn contents(out: &mut Vec<Event>) {
    let mut heads: Vec<(usize, u8, String)> = Vec::new(); // (event index, level, text)
    let mut cur: Option<(usize, u8, String)> = None;
    let mut title_end: Option<usize> = None;
    for (i, ev) in out.iter().enumerate() {
        match ev {
            Event::Start(Tag::Heading { level, .. })
                if (*level as u8) == 2 || (*level as u8) == 3 =>
            {
                cur = Some((i, *level as u8, String::new()))
            }
            Event::Text(t) | Event::Code(t) if cur.is_some() => cur.as_mut().unwrap().2.push_str(t),
            Event::Html(h) if cur.is_some() => cur.as_mut().unwrap().2.push_str(&strip_tags(h)),
            Event::End(TagEnd::Heading(l)) => match cur.take() {
                Some(h) => heads.push(h),
                None if (*l as u8) == 1 && title_end.is_none() => title_end = Some(i + 1),
                None => {}
            },
            _ => {}
        }
    }
    let mut used: Vec<String> = Vec::new();
    let mut items = String::new();
    let mut open_sub = false;
    for (i, level, text) in &heads {
        let base = slug(text);
        let mut id = base.clone();
        let mut n = 1;
        while used.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        used.push(id.clone());
        if let Event::Start(Tag::Heading { id: hid, .. }) = &mut out[*i] {
            *hid = Some(id.clone().into());
        }
        let link = format!("<a href=\"#{id}\">{}</a>", esc(text));
        if *level == 2 {
            if open_sub {
                items += "</ol>";
                open_sub = false;
            }
            if !items.is_empty() {
                items += "</li>";
            }
            items += &format!("<li>{link}");
        } else {
            if !open_sub {
                items += "<ol>";
                open_sub = true;
            }
            items += &format!("<li>{link}</li>");
        }
    }
    if heads.iter().filter(|h| h.1 == 2).count() < 2 {
        return;
    }
    if open_sub {
        items += "</ol>";
    }
    items += "</li>";
    let nav = format!("<nav class=\"toc\" aria-label=\"Contents\"><p class=\"toc-title\">Contents</p><ol>{items}</ol></nav>");
    out.insert(title_end.unwrap_or(0), Event::Html(nav.into()));
}

/// GitHub's heading anchor: lowercase, letters, digits, `-` and `_` kept,
/// spaces to `-`, everything else dropped.
fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn strip_tags(h: &str) -> String {
    let mut s = String::new();
    let mut tag = false;
    for c in h.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => s.push(c),
            _ => {}
        }
    }
    s
}

/// A link of the markdown, as the site serves it: a page of docs\ becomes its
/// HTML page, docs\assets\ stays relative, anything else in the repo goes to
/// GitHub.
fn link(dest: &CowStr, pages: &[Page], base: &str) -> String {
    let d = dest.as_ref();
    if d.contains("://") || d.starts_with('#') || d.starts_with("mailto:") {
        return d.to_string();
    }
    let (path, frag) = match d.split_once('#') {
        Some((p, f)) => (p, format!("#{f}")),
        None => (d, String::new()),
    };
    let mut parts: Vec<&str> = vec!["docs"];
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let full = parts.join("/");
    if let Some(f) = full.strip_prefix("docs/") {
        if let Some(pg) = pages.iter().find(|pg| pg.file == f) {
            return format!("{base}{}.html{frag}", pg.stem);
        }
        if f.starts_with("assets/") {
            return format!("{base}{f}{frag}");
        }
    }
    let kind = if path.ends_with('/') { "tree" } else { "blob" };
    format!("{REPO}/{kind}/main/{full}{frag}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINE_FRONT: &str = "title: Strata\ntype: engine\nstatus: draft\nplatforms: [linux]\nengine: strata\nupdated: 2026-12-16";

    const ENGINE_SECTIONS: [&str; 5] = [
        "Engine facts",
        "Settings",
        "Choices that look better than they measure",
        "Profiling",
        "Not yet measured (placeholders)",
    ];

    fn page(front: &str, body: &str) -> Page {
        let text = format!("---\n{front}\n---\n{body}");
        let (meta, body) = split_front(&text);
        Page {
            file: "strata.md".into(),
            stem: "strata".into(),
            meta,
            body: body.to_string(),
        }
    }

    fn engine_body(skip: Option<&str>) -> String {
        ENGINE_SECTIONS
            .iter()
            .enumerate()
            .filter(|(_, t)| Some(**t) != skip)
            .map(|(i, t)| format!("## {}. {t}\n\nText.\n\n", i + 1))
            .collect()
    }

    fn empty_db() -> Db {
        Db {
            campaigns: Vec::new(),
            runs: Vec::new(),
            models: Vec::new(),
            gpus: Vec::new(),
        }
    }

    #[test]
    fn an_engine_page_with_its_five_sections_and_front_matter_passes() {
        let errs = check(&page(ENGINE_FRONT, &engine_body(None)), &empty_db());
        assert!(errs.is_empty(), "a complete engine page passes: {errs:?}");
    }

    #[test]
    fn an_engine_page_without_the_engine_key_is_refused() {
        let front = ENGINE_FRONT.replace("engine: strata\n", "");
        let errs = check(&page(&front, &engine_body(None)), &empty_db());
        assert!(
            errs.iter()
                .any(|e| e.contains("front matter has no `engine`")),
            "a missing `engine:` key is named: {errs:?}"
        );
    }

    #[test]
    fn an_engine_page_missing_status_or_platforms_is_refused_as_a_model_page_is() {
        for key in ["status", "platforms"] {
            let front: String = ENGINE_FRONT
                .lines()
                .filter(|l| !l.starts_with(&format!("{key}:")))
                .collect::<Vec<_>>()
                .join("\n");
            let errs = check(&page(&front, &engine_body(None)), &empty_db());
            assert!(
                errs.iter()
                    .any(|e| e.contains(&format!("front matter has no `{key}`"))),
                "a missing `{key}` is named: {errs:?}"
            );
        }
    }

    #[test]
    fn an_engine_page_missing_any_required_section_is_refused_by_name() {
        for title in ENGINE_SECTIONS {
            let errs = check(&page(ENGINE_FRONT, &engine_body(Some(title))), &empty_db());
            assert!(
                errs.iter()
                    .any(|e| e.contains(&format!("no `## N. {title}` section"))),
                "a page without `{title}` is refused by name: {errs:?}"
            );
        }
    }

    #[test]
    fn an_engine_section_may_carry_a_qualifier_in_parentheses() {
        let body = engine_body(None).replace("## 2. Settings\n", "## 2. Settings (one card)\n");
        let errs = check(&page(ENGINE_FRONT, &body), &empty_db());
        assert!(
            errs.is_empty(),
            "`Settings (one card)` satisfies `Settings`: {errs:?}"
        );
    }

    #[test]
    fn an_engine_page_citing_a_campaign_bench_db_lacks_is_refused() {
        let body = engine_body(None) + "The value is measured (campaign `strata-missing`).\n";
        let errs = check(&page(ENGINE_FRONT, &body), &empty_db());
        assert!(
            errs.iter().any(
                |e| e.contains("cites campaign `strata-missing`, which bench.db does not hold")
            ),
            "a citation bench.db lacks is refused on an engine page: {errs:?}"
        );
    }

    #[test]
    fn a_gpu_page_without_llama_cpp_is_refused_and_asked_for_no_engine_key() {
        let front =
            "title: Card\ntype: gpu\nstatus: draft\nplatforms: [linux]\nupdated: 2026-12-16";
        let errs = check(&page(front, ""), &empty_db());
        assert!(
            errs.iter()
                .any(|e| e.contains("front matter has no `llama-cpp`")),
            "a gpu page without `llama-cpp` is refused: {errs:?}"
        );
        assert!(
            !errs.iter().any(|e| e.contains("`engine`")),
            "a gpu page is not asked for an `engine` key: {errs:?}"
        );
    }

    #[test]
    fn a_model_page_without_llama_cpp_is_refused_and_asked_for_no_engine_key() {
        let front =
            "title: Model\ntype: model\nstatus: draft\nplatforms: [linux]\nupdated: 2026-12-16";
        let errs = check(&page(front, ""), &empty_db());
        assert!(
            errs.iter()
                .any(|e| e.contains("front matter has no `llama-cpp`")),
            "a model page without `llama-cpp` is refused: {errs:?}"
        );
        assert!(
            !errs.iter().any(|e| e.contains("`engine`")),
            "a model page is not asked for an `engine` key: {errs:?}"
        );
    }

    #[test]
    fn an_unknown_page_type_names_engine_among_the_valid_types() {
        let front = ENGINE_FRONT.replace("type: engine", "type: nope");
        let errs = check(&page(&front, &engine_body(None)), &empty_db());
        assert!(
            errs.iter()
                .any(|e| e.contains("unknown type `nope`") && e.contains("engine")),
            "the unknown-type message lists `engine`: {errs:?}"
        );
    }
}
