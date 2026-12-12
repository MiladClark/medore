//! Opening links. The folder page of a download site ("Index of /Series/Dark/")
//! becomes a queue of its videos in natural order (a show's folder: every
//! season in turn). Subtitle links given with the videos, and subtitles the
//! server keeps beside them, are matched to the right video by name and
//! downloaded into the cache when that video starts.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ureq::ResponseExt;

use crate::core::subtitles::{self, Candidate, VideoName, SUB_DIR_NAMES};
use crate::core::{fnv64, formats, links, naming, natsort};
use crate::paths;

/// Folder pages read while opening one set of links (a show with eight
/// seasons is nine pages).
const MAX_PAGES: usize = 40;
const MAX_PAGE_BYTES: u64 = 4 << 20;
const MAX_SUB_BYTES: u64 = 30 << 20;
const MAX_SUBS_PER_VIDEO: usize = 8;
/// Time for reading folder pages when opening links, and for downloading a
/// video's subtitles before it starts: a slow server never holds things up
/// for long (each request also gives up after 15 seconds).
const TIME_TO_LOOK: Duration = Duration::from_secs(20);

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build();
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent(concat!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) MEDORE/", env!("CARGO_PKG_VERSION")))
        .tls_config(tls)
        .build()
        .into()
}

fn is_subtitle_name(name: &str) -> bool {
    let p = Path::new(name);
    formats::is_subtitle(p) || formats::ext_of(p) == "zip"
}

/// A video or song, not a sample or trailer.
fn is_main_media(name: &str) -> bool {
    let p = Path::new(name);
    formats::is_media(p) && !naming::parse(p).extra
}

/// A subtitle link to try for a video.
#[derive(Debug, Clone)]
pub struct SubLink {
    pub url: String,
    pub score: i32,
    /// For an archive of a whole season: keep only the files inside whose
    /// names match the video.
    pub strict: bool,
}

/// What a set of links turned into.
#[derive(Default)]
pub struct Plan {
    /// What to play, in order.
    pub media: Vec<String>,
    /// Subtitles for each of them, best first.
    pub subs: HashMap<String, Vec<SubLink>>,
    /// Subtitle links given without any video: for what is playing.
    pub loose: Vec<String>,
    /// Folder pages that held nothing to play.
    pub empty_folders: usize,
}

#[derive(Default)]
struct Folder {
    videos: usize,
    subs: Vec<String>,
}

struct Crawl {
    agent: ureq::Agent,
    until: Instant,
    pages: usize,
    folders: HashMap<String, Folder>,
}

impl Crawl {
    /// The entries of a folder page, or None when the address is something
    /// else (a video, a web page): then the player gets it as it is.
    fn read(&mut self, url: &str) -> Option<(String, Vec<links::Entry>)> {
        if !links::is_http(url) || self.pages >= MAX_PAGES || Instant::now() > self.until {
            return None;
        }
        self.pages += 1;
        let mut resp = match self.agent.get(url).call() {
            Ok(r) => r,
            Err(e) => {
                log::info!("link {url}: {e}");
                return None;
            }
        };
        let html = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(|v| v.to_ascii_lowercase().contains("text/html")).unwrap_or(false);
        if !html {
            return None;
        }
        let page = resp.get_uri().to_string();
        let mut reader = resp.body_mut().as_reader().take(MAX_PAGE_BYTES);
        // the start is enough to tell a folder page from any other page
        let mut buf = Vec::new();
        (&mut reader).take(16 * 1024).read_to_end(&mut buf).ok()?;
        if !links::is_folder_page(&page, &String::from_utf8_lossy(&buf)) {
            return None;
        }
        reader.read_to_end(&mut buf).ok()?;
        let entries = links::folder_entries(&String::from_utf8_lossy(&buf), &page);
        let dir = links::dir_of(&page);
        let videos = entries.iter().filter(|e| !e.is_dir && is_main_media(&e.name)).count();
        let mut subs: Vec<String> = entries.iter().filter(|e| !e.is_dir && is_subtitle_name(&e.name)).map(|e| e.url.clone()).collect();
        // a Subs folder beside the videos
        for d in entries.iter().filter(|e| e.is_dir && SUB_DIR_NAMES.contains(&e.name.to_lowercase().as_str())) {
            if let Some((_, inner)) = self.read(&d.url) {
                subs.extend(inner.into_iter().filter(|e| !e.is_dir && is_subtitle_name(&e.name)).map(|e| e.url));
            }
        }
        let asked = links::dir_of(url);
        if asked != dir {
            self.folders.insert(asked, Folder { videos, subs: subs.clone() });
        }
        self.folders.insert(dir, Folder { videos, subs });
        Some((page, entries))
    }

    /// The videos of a folder page in natural order. A folder without videos
    /// of its own (a show's folder of seasons) gives its folders' videos.
    fn folder(&mut self, url: &str, depth: usize) -> Option<Vec<String>> {
        let (_, entries) = self.read(url)?;
        let mut files: Vec<&links::Entry> = entries.iter().filter(|e| !e.is_dir && is_main_media(&e.name)).collect();
        files.sort_by(|a, b| natsort::compare(&a.name, &b.name));
        let mut out: Vec<String> = files.iter().map(|e| e.url.clone()).collect();
        if out.is_empty() && depth < 2 {
            let mut dirs: Vec<&links::Entry> = entries.iter().filter(|e| e.is_dir && !SUB_DIR_NAMES.contains(&e.name.to_lowercase().as_str())).collect();
            dirs.sort_by(|a, b| natsort::compare(&a.name, &b.name));
            for d in dirs {
                if let Some(v) = self.folder(&d.url, depth + 1) {
                    out.extend(v);
                }
            }
        }
        Some(out)
    }

    /// Look at the folder a video link is in, for subtitles beside it.
    fn look_beside(&mut self, video: &str) {
        let dir = links::dir_of(video);
        if self.folders.contains_key(&dir) || !formats::is_media(Path::new(&links::file_name(video))) {
            return;
        }
        if self.read(&dir).is_none() {
            self.folders.insert(dir, Folder::default());
        }
    }
}

/// Work out what to play from links (already cleaned by `core::links::extract`).
/// `find_subs`: also look for subtitles on the server.
pub fn plan(inputs: Vec<String>, find_subs: bool) -> Plan {
    let mut c = Crawl { agent: agent(), until: Instant::now() + TIME_TO_LOOK, pages: 0, folders: HashMap::new() };
    let mut plan = Plan::default();
    let mut given: Vec<String> = Vec::new();
    // links to single videos, in natural order within each run of them
    let mut run: Vec<String> = Vec::new();
    let flush = |run: &mut Vec<String>, media: &mut Vec<String>| {
        run.sort_by(|a, b| natsort::compare(&links::file_name(a), &links::file_name(b)));
        media.append(run);
    };
    for link in inputs {
        let name = links::file_name(&link);
        let p = Path::new(&name);
        if is_subtitle_name(&name) {
            given.push(link);
        } else if formats::is_media(p) || formats::is_playlist(p) || !links::is_http(&link) {
            run.push(link);
        } else {
            match c.folder(&link, 0) {
                Some(v) if !v.is_empty() => {
                    flush(&mut run, &mut plan.media);
                    plan.media.extend(v);
                }
                Some(_) => plan.empty_folders += 1,
                None => run.push(link),
            }
        }
    }
    flush(&mut run, &mut plan.media);
    plan.media.dedup();
    if plan.media.is_empty() {
        plan.loose = given;
        return plan;
    }

    if find_subs {
        for m in &plan.media {
            c.look_beside(m);
        }
    }
    let names: Vec<VideoName> = plan.media.iter().map(|m| VideoName::new(&links::pseudo_path(m))).collect();
    let mut found: Vec<Vec<SubLink>> = vec![Vec::new(); plan.media.len()];
    if find_subs {
        for (i, m) in plan.media.iter().enumerate() {
            let Some(f) = c.folders.get(&links::dir_of(m)) else { continue };
            for sub in &f.subs {
                let zip = is_zip(sub);
                let (score, strict) = match names[i].score(&links::pseudo_path(sub)) {
                    s if s > 0 => (s, false),
                    // the only video in its folder: every subtitle there is its own
                    _ if f.videos <= 1 => (if zip { 35 } else { 40 }, false),
                    // an archive for the whole season: look inside for this episode
                    _ if zip => (20, true),
                    _ => continue,
                };
                found[i].push(SubLink { url: sub.clone(), score, strict });
            }
        }
    }
    // Subtitle links given with the videos go to the video they name; a
    // season's archive to every episode (each takes its own files from it);
    // otherwise one each in order, or all to the first video.
    for (k, s) in given.iter().enumerate() {
        let sp = links::pseudo_path(s);
        let best = names.iter().enumerate().map(|(i, n)| (n.score(&sp), i)).filter(|(sc, _)| *sc > 0).max_by_key(|(sc, i)| (*sc, std::cmp::Reverse(*i)));
        let link = |score: i32, strict: bool| SubLink { url: s.clone(), score, strict };
        match best {
            Some((score, i)) => found[i].push(link(score.max(50), false)),
            None if plan.media.len() == 1 => found[0].push(link(50, false)),
            None if is_zip(s) => found.iter_mut().for_each(|f| f.push(link(45, true))),
            None if given.len() == plan.media.len() => found[k].push(link(50, false)),
            None => found[0].push(link(50, false)),
        }
    }
    for (m, mut subs) in plan.media.iter().zip(found) {
        subs.sort_by(|a, b| b.score.cmp(&a.score));
        let mut seen = Vec::new();
        subs.retain(|s| {
            let fresh = !seen.contains(&s.url);
            seen.push(s.url.clone());
            fresh
        });
        subs.truncate(MAX_SUBS_PER_VIDEO);
        if !subs.is_empty() {
            plan.subs.insert(m.clone(), subs);
        }
    }
    plan
}

fn is_zip(url: &str) -> bool {
    formats::ext_of(Path::new(&links::file_name(url))) == "zip"
}

/// Download a subtitle link once (kept in the cache); an archive gives the
/// subtitle files inside it.
fn download(agent: &ureq::Agent, url: &str, until: Instant) -> Result<Vec<PathBuf>, String> {
    let dir = paths::cache_dir("links").join(format!("{:016x}", fnv64(url)));
    let file = dir.join(links::disk_name(&links::file_name(url), "subtitle.srt"));
    if !file.exists() {
        if Instant::now() > until {
            return Err("out of time".into());
        }
        let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
        let html = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).map(|v| v.to_ascii_lowercase().contains("text/html")).unwrap_or(false);
        if html {
            return Err("a web page, not a subtitle file".into());
        }
        let mut data = Vec::new();
        resp.body_mut().as_reader().take(MAX_SUB_BYTES + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
        if data.is_empty() || data.len() as u64 > MAX_SUB_BYTES {
            return Err("empty or too large".into());
        }
        paths::write_atomic(&file, &data).map_err(|e| e.to_string())?;
    }
    if formats::ext_of(&file) == "zip" {
        let inside = subtitles::subtitles_from_zips(&dir, &paths::cache_dir("subs"));
        if inside.is_empty() {
            return Err("no subtitles in the archive".into());
        }
        return Ok(inside);
    }
    Ok(vec![file])
}

/// Subtitle files for a video from links, best first, ready for the player.
/// `video` is the video's path, or its link's `pseudo_path`.
pub fn subtitles_for(video: &Path, wanted: &[SubLink]) -> Vec<Candidate> {
    if wanted.is_empty() {
        return vec![];
    }
    let vname = VideoName::new(video);
    let vstem = vname.stem().to_lowercase();
    let agent = agent();
    let until = Instant::now() + TIME_TO_LOOK;
    let mut out: Vec<Candidate> = Vec::new();
    for w in wanted {
        let files = match download(&agent, &w.url, until) {
            Ok(f) => f,
            Err(e) => {
                log::warn!("subtitle {}: {e}", w.url);
                continue;
            }
        };
        for f in files {
            let by_name = vname.score(&f);
            if w.strict && by_name == 0 {
                continue;
            }
            let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let prefix = if stem.to_lowercase().starts_with(&vstem) { Some(vname.stem()) } else { None };
            let (mut lang, forced, sdh) = subtitles::tags_from_name(&stem, prefix);
            if lang.is_none() {
                lang = subtitles::sniff_language(&f).map(str::to_string);
            }
            let label = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(Candidate { path: f.to_string_lossy().into_owned(), lang, forced, sdh, score: w.score.max(by_name), label });
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score));
    out
}
