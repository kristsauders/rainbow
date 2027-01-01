//! media seam (G19, moved verbatim out of main.rs).

use crate::{data_dir, disk_writes_ok, err_exit, now, open_db};
use rainbow_core::esc;
use rainbow_fetch::{
    MAX_REDIRECTS, check_url, header_value, resolve_location, resolve_public_target,
    unique_temp_header,
};
use rusqlite::{Connection, params};

pub(crate) fn media_kind_for(url: &str) -> Option<&'static str> {
    let u = url.to_lowercase();
    let ext = u.split(['?', '#']).next()?.rsplit('.').next()?;
    match ext {
        "jpg" | "jpeg" | "png" | "webp" | "avif" => Some("still"),
        "mp4" | "webm" | "mov" => Some("video"),
        _ => None,
    }
}

/// Owner 2027-01-01: format sniffing for downloaded lead images. Magic
/// bytes beat URL extensions (which lie, or are missing): only jpeg, png,
/// webp and avif pass, so svg (scriptable) and anything else never reaches
/// the re-encode step.
pub(crate) fn image_magic(buf: &[u8]) -> Option<&'static str> {
    if buf.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpeg")
    } else if buf.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if buf.len() >= 12 && &buf[0..4] == b"RIFF" && &buf[8..12] == b"WEBP" {
        Some("webp")
    } else if buf.len() >= 12
        && &buf[4..8] == b"ftyp"
        && (&buf[8..12] == b"avif" || &buf[8..12] == b"avis")
    {
        Some("avif")
    } else {
        None
    }
}

pub(crate) fn valid_dimensions(w: i64, h: i64) -> bool {
    (16..=4096).contains(&w) && (16..=4096).contains(&h)
}

/// ffmpeg argv to re-encode an authorized local copy. Stills are capped at
/// 800px wide; video at 960px wide, H.264/AAC, faststart. Returns None for
/// unknown kinds, which callers must not serve.
pub(crate) fn encode_args(kind: &str, input: &str, output: &str) -> Option<Vec<String>> {
    // -hide_banner -loglevel error: ffmpeg's startup banner and its
    // "library configuration mismatch" warning (Ubuntu's shared-lib build)
    // printed ~10 journal lines per re-encode; real failures still log at
    // error level.
    match kind {
        "still" => Some(vec![
            "ffmpeg".into(),
            "-y".into(),
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-i".into(),
            input.into(),
            "-vf".into(),
            "scale=800:-1".into(),
            "-q:v".into(),
            "4".into(),
            output.into(),
        ]),
        "video" => Some(vec![
            "ffmpeg".into(),
            "-y".into(),
            "-hide_banner".into(),
            "-loglevel".into(),
            "error".into(),
            "-i".into(),
            input.into(),
            "-vf".into(),
            "scale=960:-2".into(),
            "-c:v".into(),
            "libx264".into(),
            "-c:a".into(),
            "aac".into(),
            "-movflags".into(),
            "+faststart".into(),
            output.into(),
        ]),
        _ => None,
    }
}

pub(crate) fn media_content_type(kind: &str) -> &'static str {
    match kind {
        "still" => "image/jpeg",
        "video" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// Record an asset only after re-encoding succeeded and dimensions probed
/// within bounds. Unlicensed or unencoded remote media is never recorded.
#[allow(clippy::too_many_arguments)]
pub(crate) fn register_local_asset(
    conn: &Connection,
    story_id: i64,
    kind: &str,
    path: &str,
    w: i64,
    h: i64,
    credit: &str,
    alt: &str,
    origin: &str,
) -> Result<i64, String> {
    if !valid_dimensions(w, h) {
        return Err(format!("asset dimensions {w}x{h} out of bounds"));
    }
    if encode_args(kind, "in", "out").is_none() {
        return Err(format!("unknown asset kind {kind}"));
    }
    conn.execute(
        "INSERT INTO assets(story_id,kind,path,width,height,credit,alt,origin_url,licensed,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,1,?9)",
        params![story_id, kind, path, w, h, credit, alt, origin, now()],
    ).map_err(|e| format!("store asset: {e}"))?;
    Ok(conn.last_insert_rowid())
}

pub(crate) fn probe_dimensions(path: &str) -> Option<(i64, i64)> {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0",
            path,
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.trim().split(',');
    let w: i64 = parts.next()?.trim().parse().ok()?;
    let h: i64 = parts.next()?.trim().parse().ok()?;
    if valid_dimensions(w, h) {
        Some((w, h))
    } else {
        None
    }
}

/// Asset rows are local files with generated flat names. Reject any
/// stored path that could escape the assets directory.
pub(crate) fn safe_asset_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains("..") && !rel.contains('/') && !rel.contains('\\')
}

pub(crate) fn assets_html(conn: &Connection, story_id: i64) -> String {
    let rows: Vec<(i64, String, i64, i64, String, String)> = match conn.prepare(
        "SELECT id,kind,width,height,credit,alt FROM assets WHERE story_id=?1 AND licensed=1 ORDER BY id",
    ) {
        Ok(mut st) => st.query_map([story_id], |r| {
            Ok((r.get::<usize, i64>(0)?, r.get::<usize, String>(1)?, r.get::<usize, i64>(2)?, r.get::<usize, i64>(3)?, r.get::<usize, String>(4)?, r.get::<usize, String>(5)?))
        }).map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    rows.iter().map(|(id, kind, w, h, credit, alt)| {
        let credit_html = if credit.is_empty() { String::new() } else { format!("<p class=\"credit\">{}</p>", esc(credit)) };
        match kind.as_str() {
            "video" => {
                let label = if alt.is_empty() { String::new() } else { format!(" aria-label=\"{}\"", esc(alt)) };
                format!("<figure><video controls preload=\"metadata\" width=\"{w}\" height=\"{h}\"{label}><source src=\"/media/{id}\" type=\"video/mp4\"></video>{credit_html}</figure>")
            }
            _ => format!("<figure><img src=\"/media/{id}\" width=\"{w}\" height=\"{h}\" alt=\"{}\" loading=\"lazy\">{credit_html}</figure>", esc(alt)),
        }
    }).collect()
}

#[allow(clippy::too_many_lines)]
pub(crate) fn cmd_media(args: &[String]) {
    // Low-disk order (architecture §9): media stops first, then
    // fetching; reads never stop. Refuse before any download.
    if !disk_writes_ok(&data_dir()) {
        eprintln!("low disk: refusing media writes; feed reads unaffected");
        return;
    }
    if args.first().is_none_or(|a| a != "import") || args.len() < 3 {
        err_exit(
            "usage: rainbow media import <story_id> <url> [credit] [alt]  (authorized media only; re-encoded locally; omit alt for decorative media)",
        );
    }
    let story_id: i64 = args[1]
        .parse()
        .unwrap_or_else(|_| err_exit("story_id must be an integer"));
    let url = &args[2];
    // A local file path is the owner's own authorized file (fixtures,
    // scans): no network involved, so the SSRF guards do not apply.
    // Anything that is not a local file still goes through check_url and
    // the pinned, redirect-rechecking fetch.
    let local_input = std::path::Path::new(url).is_file();
    if !local_input {
        check_url(url).unwrap_or_else(|e| err_exit(&format!("media URL refused: {e}")));
    }
    let Some(kind) = media_kind_for(url) else {
        err_exit("media URL extension is not a known still or video type");
    };
    let conn = open_db();
    let dir = data_dir().join("assets");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| err_exit(&format!("asset dir: {e}")));
    let out_name = format!(
        "{story_id}-{kind}.{}",
        if kind == "still" { "jpg" } else { "mp4" }
    );
    let out_path = dir.join(&out_name);
    let encoded = if local_input {
        // The owner's own file: re-encode straight from the path.
        match encode_args(kind, url, out_path.to_str().unwrap_or_default()) {
            Some(parts) => std::process::Command::new(&parts[0])
                .args(&parts[1..])
                .status()
                .is_ok_and(|st| st.success()),
            None => false,
        }
    } else {
        let tmp_in = dir.join(format!("tmp-{story_id}-{kind}"));
        // Same policy interface as fetch_hop_by_hop: no -L; each Location is
        // re-checked with check_url before the next request.
        let mut current_url = url.clone();
        let mut dl = Err(std::io::Error::other("no attempt"));
        for hop in 0..=MAX_REDIRECTS {
            let Ok((host, port, ip)) = resolve_public_target(&current_url) else {
                break;
            };
            let header_path = unique_temp_header("media-headers", hop);
            let addr = if ip.is_ipv6() {
                format!("[{ip}]")
            } else {
                ip.to_string()
            };
            let pin_arg = format!("{host}:{port}:{addr}");
            let status = std::process::Command::new("curl")
                .args([
                    "--max-time",
                    "30",
                    "--max-filesize",
                    "20971520",
                    "-sS",
                    "--proto",
                    "=http,https",
                    "--resolve",
                    &pin_arg,
                    "-D",
                ])
                .arg(&header_path)
                .args(["-o"])
                .arg(&tmp_in)
                .arg(&current_url)
                .status();
            let headers = std::fs::read_to_string(&header_path).unwrap_or_default();
            let _ = std::fs::remove_file(&header_path);
            let code: i32 = headers
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|c| c.parse().ok())
                .unwrap_or(0);
            if (300..400).contains(&code)
                && let Some(loc) = header_value(&headers, "location")
            {
                if hop == MAX_REDIRECTS {
                    dl = Err(std::io::Error::other("too many redirects"));
                    break;
                }
                current_url = resolve_location(&current_url, loc);
                continue;
            }
            dl = status;
            break;
        }
        let encoded = match (
            dl,
            encode_args(
                kind,
                tmp_in.to_str().unwrap_or_default(),
                out_path.to_str().unwrap_or_default(),
            ),
        ) {
            (Ok(downloaded), Some(parts)) if downloaded.success() => {
                std::process::Command::new(&parts[0])
                    .args(&parts[1..])
                    .status()
                    .is_ok_and(|st| st.success())
            }
            _ => false,
        };
        let _ = std::fs::remove_file(&tmp_in);
        encoded
    };
    if !encoded {
        println!("Could not re-encode {url}; link to publisher instead: {url}");
        err_exit("media re-encode failed; nothing stored");
    }
    let Some((w, h)) = probe_dimensions(out_path.to_str().unwrap_or_default()) else {
        let _ = std::fs::remove_file(&out_path);
        err_exit("re-encoded media failed dimension probe; nothing stored");
    };
    let credit = args.get(3).map_or("", String::as_str);
    let alt: String = args
        .get(4)
        .map_or("", String::as_str)
        .trim()
        .chars()
        .take(300)
        .collect();
    match register_local_asset(&conn, story_id, kind, &out_name, w, h, credit, &alt, url) {
        Ok(id) => println!("Asset {id}: local {kind} {w}x{h} for story {story_id}"),
        Err(e) => err_exit(&e),
    }
}
