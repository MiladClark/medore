//! Links: the addresses in pasted text, readable names for them, and the
//! files a web server lists on a folder page ("Index of /Series/Dark/"), as
//! download sites publish whole seasons. Text work only: the app fetches.

use std::path::PathBuf;

/// Network addresses MEDORE opens (what libmpv and FFmpeg can stream).
pub const SCHEMES: &[&str] = &["http", "https", "ftp", "rtmp", "rtmps", "rtsp", "rtsps", "rtp", "srt", "udp", "mms", "mmsh"];

/// Characters that end a sentence rather than a link.
const TRAILING: &str = ".,;:!?\"'>»،؛";

fn scheme_at(s: &str) -> Option<usize> {
    let low = s.get(..12.min(s.len())).unwrap_or(s).to_ascii_lowercase();
    SCHEMES.iter().find(|sc| low.starts_with(*sc) && low[sc.len()..].starts_with("://")).map(|sc| sc.len())
}

/// Where a link may start: line start, space, quote or bracket, or text in
/// another script written right before it ("لینک:https://…").
fn boundary(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => c.is_whitespace() || "\"'([{<>,;:|«»".contains(c) || (!c.is_ascii() && c.is_alphabetic()),
    }
}

fn starts_in(line: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    for (i, c) in line.char_indices() {
        if !c.is_ascii_alphabetic() {
            prev = Some(c);
            continue;
        }
        let rest = &line[i..];
        let www = rest.len() > 4 && rest.get(..4).is_some_and(|h| h.eq_ignore_ascii_case("www.")) && prev.map(|p| p.is_whitespace() || "\"'([<".contains(p)).unwrap_or(true);
        if (scheme_at(rest).is_some() || www) && boundary(prev) {
            out.push(i);
        }
        prev = Some(c);
    }
    out
}

fn has_wanted_ending(s: &str) -> bool {
    let name = file_name(s);
    let p = std::path::Path::new(&name);
    s.split(['?', '#']).next().unwrap_or(s).ends_with('/')
        || super::formats::is_media(p)
        || super::formats::is_subtitle(p)
        || super::formats::is_playlist(p)
        || super::formats::ext_of(p) == "zip"
}

fn trim_link(s: &str) -> &str {
    let mut s = s.trim().trim_start_matches(['"', '\'', '(', '[', '<', '«']);
    loop {
        let before = s.len();
        s = s.trim_end_matches(|c: char| TRAILING.contains(c) || c.is_whitespace());
        if s.ends_with(')') && s.matches('(').count() < s.matches(')').count() {
            s = &s[..s.len() - 1];
        }
        if s.ends_with(']') && s.matches('[').count() < s.matches(']').count() {
            s = &s[..s.len() - 1];
        }
        if s.len() == before {
            return s;
        }
    }
}

/// One link from a piece of text that starts with it. Download sites often
/// show links with raw spaces ("…/Movie Name 2020.mkv"): the spaces are kept
/// when that is what makes the link end like a file or a folder.
fn clean(piece: &str) -> Option<String> {
    let piece = trim_link(piece);
    let short = trim_link(piece.split(char::is_whitespace).next().unwrap_or(""));
    let chosen = if piece.contains(char::is_whitespace) && !has_wanted_ending(short) && has_wanted_ending(piece) { piece } else { short };
    let mut link = chosen.to_string();
    if link.len() > 4 && link.get(..4).is_some_and(|h| h.eq_ignore_ascii_case("www.")) {
        link = format!("https://{link}");
    }
    let n = scheme_at(&link)?;
    let host = link[n + 3..].split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    // the scheme in lower case, so "HTTPS://" is recognised everywhere
    let lower = link[..n].to_ascii_lowercase();
    link.replace_range(..n, &lower);
    Some(encode(&link))
}

/// The links in pasted text, in order, without repeats: one or several per
/// line, separated by spaces or not at all.
pub fn extract(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let starts = starts_in(line);
        for (k, &s) in starts.iter().enumerate() {
            let end = starts.get(k + 1).copied().unwrap_or(line.len());
            if let Some(l) = clean(&line[s..end]) {
                if !out.contains(&l) {
                    out.push(l);
                }
            }
        }
    }
    out
}

pub fn is_http(url: &str) -> bool {
    let l = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// Percent-encode what may not appear raw in an address (spaces, non-ASCII
/// letters…). Existing %XX escapes are kept.
pub fn encode(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for b in url.bytes() {
        if b <= b' ' || b >= 0x7f || b"\"<>\\^`{|}".contains(&b) {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
    }
    out
}

/// Undo %XX escapes (invalid UTF-8 is replaced, not refused).
pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(v) = hex {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// ("https://host:port", "/path/file.mkv", "?query#fragment")
fn parts(url: &str) -> Option<(&str, &str, &str)> {
    let n = url.find("://")?;
    let after = n + 3;
    let auth_end = url[after..].find(['/', '?', '#']).map(|i| after + i).unwrap_or(url.len());
    let path_end = url[auth_end..].find(['?', '#']).map(|i| auth_end + i).unwrap_or(url.len());
    Some((&url[..auth_end], &url[auth_end..path_end], &url[path_end..]))
}

/// The last part of a link's path, decoded: "Dark S01E02.mkv". For a folder
/// link, the folder's name; for a bare address, the host.
pub fn file_name(url: &str) -> String {
    let Some((origin, path, _)) = parts(url) else { return String::new() };
    match path.split('/').filter(|s| !s.is_empty()).last() {
        Some(seg) => decode(seg),
        None => origin.split("://").nth(1).unwrap_or("").to_string(),
    }
}

/// The link's path as a relative file path ("Series/Dark/S01/Dark.S01E02.mkv")
/// so the naming rules see folder names too, as they do for files on disk.
pub fn pseudo_path(url: &str) -> PathBuf {
    let Some((_, path, _)) = parts(url) else { return PathBuf::new() };
    let segs: Vec<String> = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| decode(s).chars().map(|c| if "/\\:".contains(c) { ' ' } else { c }).collect::<String>())
        .filter(|s| !s.trim().is_empty() && s != "." && s != "..")
        .collect();
    PathBuf::from(segs.join("/"))
}

/// The folder a link is in, with its trailing slash: ".../Dark/S01/".
pub fn dir_of(url: &str) -> String {
    let Some((origin, path, _)) = parts(url) else { return url.to_string() };
    let cut = path.rfind('/').map(|i| i + 1).unwrap_or(0);
    let dir = &path[..cut];
    format!("{origin}{}", if dir.is_empty() { "/" } else { dir })
}

fn unescape_html(s: &str) -> String {
    s.replace("&amp;", "&").replace("&#38;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'").replace("&lt;", "<").replace("&gt;", ">")
}

/// Remove "." and ".." segments from a path.
fn remove_dots(path: &str) -> String {
    let mut segs: Vec<&str> = Vec::new();
    let parts: Vec<&str> = path.split('/').collect();
    for (i, s) in parts.iter().enumerate() {
        let last = i == parts.len() - 1;
        match *s {
            "." => {
                if last {
                    segs.push("");
                }
            }
            ".." => {
                if segs.len() > 1 {
                    segs.pop();
                }
                if last {
                    segs.push("");
                }
            }
            s => segs.push(s),
        }
    }
    let joined = segs.join("/");
    if joined.starts_with('/') {
        joined
    } else {
        format!("/{joined}")
    }
}

/// Resolve a link found on page `base` (absolute, "//host/…", "/path" or
/// relative). Fragments are dropped; links to parts of the same page, sort
/// buttons and scripts give None.
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let href = unescape_html(href.trim());
    if href.is_empty() || href.starts_with('#') || href.starts_with('?') {
        return None;
    }
    let low = href.to_ascii_lowercase();
    if ["javascript:", "mailto:", "data:", "tel:"].iter().any(|p| low.starts_with(p)) {
        return None;
    }
    let (origin, path, _) = parts(base)?;
    let abs = if scheme_at(&href).is_some() {
        href.clone()
    } else if let Some(rest) = href.strip_prefix("//") {
        format!("{}://{rest}", &origin[..origin.find("://")?])
    } else if href.starts_with('/') {
        format!("{origin}{href}")
    } else if href.contains("://") {
        return None; // some other kind of address
    } else {
        let dir = &path[..path.rfind('/').map(|i| i + 1).unwrap_or(0)];
        format!("{origin}{}{href}", if dir.is_empty() { "/" } else { dir })
    };
    let abs = abs.split('#').next().unwrap_or(&abs).to_string();
    let (o, p, q) = parts(&abs)?;
    Some(encode(&format!("{o}{}{q}", remove_dots(if p.is_empty() { "/" } else { p }))))
}

/// The values of all href attributes in a page.
fn hrefs(html: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let low = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find("href") {
        let mut j = from + i + 4;
        from = j;
        let b = low.as_bytes();
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() || b[j] != b'=' {
            continue;
        }
        j += 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() {
            break;
        }
        let (start, end) = if b[j] == b'"' || b[j] == b'\'' {
            let q = b[j];
            match low[j + 1..].find(q as char) {
                Some(k) => (j + 1, j + 1 + k),
                None => break,
            }
        } else {
            let k = low[j..].find(|c: char| c.is_ascii_whitespace() || c == '>').unwrap_or(low.len() - j);
            (j, j + k)
        };
        if let Some(v) = html.get(start..end) {
            out.push(v);
        }
        from = end;
    }
    out
}

/// An entry of a folder page.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub url: String,
    /// Decoded file or folder name, without a trailing slash.
    pub name: String,
    pub is_dir: bool,
}

/// Whether a fetched page is a server's folder listing.
pub fn is_folder_page(page_url: &str, html: &str) -> bool {
    let low = html.get(..html.len().min(8000)).unwrap_or("").to_ascii_lowercase();
    parts(page_url).map(|(_, p, _)| p.ends_with('/') || p.is_empty()).unwrap_or(false) || low.contains("<title>index of") || low.contains("<h1>index of")
}

/// The files and folders directly inside the folder a page lists: links to
/// parent folders, other sites and sort buttons are left out.
pub fn folder_entries(html: &str, page_url: &str) -> Vec<Entry> {
    let dir = dir_of(page_url);
    let dir_dec = decode(&dir);
    let mut out: Vec<Entry> = Vec::new();
    for h in hrefs(html) {
        let Some(url) = resolve(page_url, h) else { continue };
        let dec = decode(&url);
        let Some(rest) = dec.strip_prefix(&dir_dec) else { continue };
        let rest = rest.split(['?', '#']).next().unwrap_or("");
        let is_dir = rest.ends_with('/');
        let name = rest.trim_end_matches('/');
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            continue;
        }
        if out.iter().any(|e| e.url == url) {
            continue;
        }
        out.push(Entry { url, name: name.to_string(), is_dir });
    }
    out
}

/// A name Windows accepts for a downloaded file, keeping its extension;
/// `fallback` when nothing usable is left.
pub fn disk_name(name: &str, fallback: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']).to_string();
    let p = std::path::Path::new(&clean);
    let ext = super::formats::ext_of(p);
    let stem: String = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default().chars().take(100).collect();
    let stem = stem.trim();
    if stem.is_empty() {
        return fallback.to_string();
    }
    if ext.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}.{ext}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_links_in_text() {
        assert_eq!(extract("https://a.com/x.mkv"), vec!["https://a.com/x.mkv"]);
        assert_eq!(
            extract("  https://a.com/1.mkv\nhttps://a.com/2.mkv https://a.com/3.mkv,\n\nnot a link\nhttps://a.com/1.mkv"),
            vec!["https://a.com/1.mkv", "https://a.com/2.mkv", "https://a.com/3.mkv"]
        );
        assert_eq!(extract("https://a.com/1.mkvhttps://a.com/2.mkv").len(), 1, "glued inside a word: one link");
        assert_eq!(extract("Watch: www.site.com/Movie.mp4."), vec!["https://www.site.com/Movie.mp4"]);
        assert_eq!(extract("لینک دانلود:https://dl.site.ir/Film.mkv"), vec!["https://dl.site.ir/Film.mkv"]);
        assert_eq!(extract("(see https://a.com/wiki/Film_(2020).mkv)"), vec!["https://a.com/wiki/Film_(2020).mkv"]);
        assert_eq!(extract("HTTPS://A.com/X.mkv"), vec!["https://A.com/X.mkv"]);
        assert!(extract("https:// nothing").is_empty());
        assert!(extract("C:\\Movies\\a.mkv and file:///c/a.mkv").is_empty());
    }

    #[test]
    fn a_redirect_link_stays_whole() {
        assert_eq!(extract("https://a.com/go?url=https://b.com/x.mkv"), vec!["https://a.com/go?url=https://b.com/x.mkv"]);
        assert_eq!(extract("https://www.youtube.com/watch?v=abc").len(), 1);
    }

    #[test]
    fn spaces_inside_a_file_link_are_kept() {
        assert_eq!(extract("http://dl.site.ir/Movies/The Matrix 1999.mkv"), vec!["http://dl.site.ir/Movies/The%20Matrix%201999.mkv"]);
        assert_eq!(extract("https://a.com/x.mkv is the link"), vec!["https://a.com/x.mkv"]);
        assert_eq!(extract("https://youtube.com/watch?v=x great video"), vec!["https://youtube.com/watch?v=x"]);
        assert_eq!(extract("https://dl.site/Series/Dark S01/"), vec!["https://dl.site/Series/Dark%20S01/"]);
    }

    #[test]
    fn non_ascii_is_encoded_and_decoded() {
        let l = extract("https://dl.site/فیلم/قسمت ۱.mkv");
        assert_eq!(l.len(), 1);
        assert!(l[0].is_ascii());
        assert_eq!(file_name(&l[0]), "قسمت ۱.mkv");
        assert_eq!(decode("100%25%20sure%2"), "100% sure%2");
    }

    #[test]
    fn names_and_paths() {
        let u = "https://dl.site.com/Series/Dark/S01/Dark.S01E02.720p.mkv?token=a%2Fb#t=3";
        assert_eq!(file_name(u), "Dark.S01E02.720p.mkv");
        assert_eq!(pseudo_path(u), PathBuf::from("Series/Dark/S01/Dark.S01E02.720p.mkv"));
        assert_eq!(dir_of(u), "https://dl.site.com/Series/Dark/S01/");
        assert_eq!(file_name("https://dl.site.com/Series/Dark/"), "Dark");
        assert_eq!(file_name("https://dl.site.com"), "dl.site.com");
        assert_eq!(dir_of("https://dl.site.com"), "https://dl.site.com/");
        assert_eq!(pseudo_path("https://h/a%2Fb/C%3A.mkv"), PathBuf::from("a b/C .mkv"));
        assert!(is_http("HTTPS://x") && !is_http("rtsp://x"));
    }

    #[test]
    fn resolves_like_a_browser() {
        let b = "https://h.com/Series/Dark/S01/";
        assert_eq!(resolve(b, "E01.mkv").unwrap(), "https://h.com/Series/Dark/S01/E01.mkv");
        assert_eq!(resolve(b, "./E01.mkv").unwrap(), "https://h.com/Series/Dark/S01/E01.mkv");
        assert_eq!(resolve(b, "../").unwrap(), "https://h.com/Series/Dark/");
        assert_eq!(resolve(b, "/x/E01.mkv").unwrap(), "https://h.com/x/E01.mkv");
        assert_eq!(resolve(b, "//cdn.h.com/E01.mkv").unwrap(), "https://cdn.h.com/E01.mkv");
        assert_eq!(resolve(b, "http://o.com/a.mkv#x").unwrap(), "http://o.com/a.mkv");
        assert_eq!(resolve(b, "E01 &amp; E02.mkv").unwrap(), "https://h.com/Series/Dark/S01/E01%20&%20E02.mkv");
        assert_eq!(resolve("https://h.com/a/page.html", "b.mkv").unwrap(), "https://h.com/a/b.mkv");
        assert_eq!(resolve("https://h.com", "b.mkv").unwrap(), "https://h.com/b.mkv");
        for bad in ["?C=N;O=D", "#top", "javascript:void(0)", "mailto:a@b.c", ""] {
            assert_eq!(resolve(b, bad), None, "{bad}");
        }
    }

    #[test]
    fn names_for_the_disk() {
        assert_eq!(disk_name("Dark.S01E02.fa.srt", "x.srt"), "Dark.S01E02.fa.srt");
        assert_eq!(disk_name("a:b?.srt", "x.srt"), "a_b_.srt");
        assert_eq!(disk_name("Movie.fa.srt. ", "x.srt"), "Movie.fa.srt");
        assert_eq!(disk_name("", "subtitle.srt"), "subtitle.srt");
        assert_eq!(disk_name("  ", "subtitle.srt"), "subtitle.srt");
        assert_eq!(disk_name(&"a".repeat(300), "x").len(), 100);
    }

    #[test]
    fn reads_folder_pages() {
        // nginx autoindex
        let nginx = r#"<html><head><title>Index of /Series/Dark/S01/</title></head><body><h1>Index of /Series/Dark/S01/</h1><hr><pre><a href="../">../</a>
<a href="Dark.S01E10.mkv">Dark.S01E10.mkv</a>   01-Jan-2020 00:00  1G
<a href="Dark.S01E02.mkv">Dark.S01E02.mkv</a>   01-Jan-2020 00:00  1G
<a href="Dark.S01E02.fa.srt">Dark.S01E02.fa.srt</a>
<a href="Subs/">Subs/</a>
<a href="https://other.site/ad.mkv">ad</a>
<a href="/Series/Dark/S01/Dark.S01E02.mkv">duplicate</a>
</pre></body></html>"#;
        let page = "https://dl.site/Series/Dark/S01/";
        assert!(is_folder_page(page, nginx));
        let e = folder_entries(nginx, page);
        let names: Vec<&str> = e.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, vec!["Dark.S01E10.mkv", "Dark.S01E02.mkv", "Dark.S01E02.fa.srt", "Subs"]);
        assert!(e[3].is_dir && !e[0].is_dir);
        assert_eq!(e[1].url, "https://dl.site/Series/Dark/S01/Dark.S01E02.mkv");

        // Apache, single quotes, sort links, encoded names
        let apache = "<title>Index of /m</title><a href='?C=N;O=D'>Name</a><a href='/'>Parent Directory</a> <A HREF = 'The%20Matrix%201999.mkv'>x</A> <a href=Up.mp4>y</a>";
        let e = folder_entries(apache, "http://h/m");
        assert!(is_folder_page("http://h/m", apache));
        assert_eq!(e.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["The Matrix 1999.mkv", "Up.mp4"]);
        assert_eq!(e[1].url, "http://h/Up.mp4");

        assert!(!is_folder_page("https://www.youtube.com/watch?v=x", "<title>Video</title>"));
    }
}
