use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode_str;
use url::Url;

pub const ASSET_SCHEME: &str = "sampcef";
pub const ASSET_HOST: &str = "assets";
pub const WEBVIEW_ASSET_SCHEME: &str = "https";
pub const WEBVIEW_ASSET_HOST: &str = "sampcef.assets";
const BLANK_URL: &str = "about:blank";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ContentType {
    pub mime_type: &'static str,
    pub charset: Option<&'static str>,
}

const TEXT_PLAIN_UTF8: ContentType = ContentType {
    mime_type: "text/plain",
    charset: Some("utf-8"),
};

#[derive(Debug, Clone, PartialEq)]
pub struct AssetResponse {
    pub status_code: i32,
    pub status_text: &'static str,
    pub path: Option<PathBuf>,
    pub relative: String,
    pub content_type: ContentType,
}

impl AssetResponse {
    fn error(status_code: i32, status_text: &'static str) -> AssetResponse {
        AssetResponse {
            status_code,
            status_text,
            path: None,
            relative: String::new(),
            content_type: TEXT_PLAIN_UTF8,
        }
    }

    pub fn encode(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}",
            self.status_code,
            self.status_text,
            self.path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            self.relative,
            self.content_type.mime_type,
            self.content_type.charset.unwrap_or("")
        )
    }
}

pub fn resolve_browser_url(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return BLANK_URL.to_string();
    }

    if let Some((local_path, query, fragment)) = parse_file_url(value) {
        return file_path_to_asset_url(&local_path, query.as_deref(), fragment.as_deref())
            .unwrap_or_else(|| {
                tracing::warn!(url = %value, "blocked file URL outside assets directory");
                BLANK_URL.to_string()
            });
    }

    if let Some((query, fragment, path)) = parse_local_path_input(value) {
        return file_path_to_asset_url(&path, query.as_deref(), fragment.as_deref())
            .unwrap_or_else(|| {
                tracing::warn!(path = %value, "blocked local path outside assets directory");
                BLANK_URL.to_string()
            });
    }

    if is_valid_asset_url(value) || has_url_scheme(value) {
        return value.to_string();
    }

    BLANK_URL.to_string()
}

pub fn to_webview_url(value: &str) -> String {
    let Ok(mut url) = Url::parse(value) else {
        return value.to_string();
    };

    if url.scheme() != ASSET_SCHEME || url.host_str() != Some(ASSET_HOST) {
        return value.to_string();
    }

    let path = url.path().to_owned();
    let query = url.query().map(str::to_owned);
    let fragment = url.fragment().map(str::to_owned);

    let Ok(mapped) = Url::parse(&format!("{WEBVIEW_ASSET_SCHEME}://{WEBVIEW_ASSET_HOST}/")) else {
        return value.to_string();
    };

    url = mapped;
    url.set_path(&path);
    url.set_query(query.as_deref());
    url.set_fragment(fragment.as_deref());
    url.into()
}

pub fn resolve_webview_url(value: &str) -> String {
    to_webview_url(&resolve_browser_url(value))
}

pub fn is_asset_request(value: &str) -> bool {
    Url::parse(value)
        .ok()
        .map(|url| is_asset_location(&url))
        .unwrap_or(false)
}

pub fn resolve_asset_request(method: &str, value: &str) -> AssetResponse {
    let method = method.to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "HEAD") {
        return AssetResponse::error(405, "Method Not Allowed");
    }

    let parsed = match Url::parse(value) {
        Ok(url) => url,
        Err(_) => return AssetResponse::error(400, "Bad Request"),
    };

    let Some(relative) = asset_relative_path(&parsed) else {
        return AssetResponse::error(403, "Forbidden");
    };

    let relative_text = relative_to_text(&relative);
    let not_found = AssetResponse {
        relative: relative_text.clone(),
        content_type: content_type_for_path(&relative),
        ..AssetResponse::error(404, "Not Found")
    };

    let Ok(root) = fs::canonicalize(crate::utils::assets_dir()) else {
        return not_found;
    };

    let Some(secured) = normalize_path(&root.join(&relative))
        .and_then(|candidate| canonicalize_with_missing_tail(&candidate))
    else {
        return AssetResponse::error(403, "Forbidden");
    };

    if secured.strip_prefix(&root).is_err() {
        return AssetResponse::error(403, "Forbidden");
    }

    match fs::metadata(&secured) {
        Ok(metadata) if metadata.is_file() => AssetResponse {
            status_code: 200,
            status_text: "OK",
            content_type: content_type_for_path(&secured),
            path: Some(secured),
            relative: relative_text,
        },

        Ok(_) => not_found,

        Err(err) if err.kind() == std::io::ErrorKind::NotFound => not_found,

        Err(_) => AssetResponse::error(500, "Internal Server Error"),
    }
}

fn relative_to_text(relative: &Path) -> String {
    relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(segment) => Some(segment.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn is_asset_location(url: &Url) -> bool {
    (url.scheme() == ASSET_SCHEME && url.host_str() == Some(ASSET_HOST))
        || (url.scheme() == WEBVIEW_ASSET_SCHEME && url.host_str() == Some(WEBVIEW_ASSET_HOST))
}

fn parse_local_path_input(value: &str) -> Option<(Option<String>, Option<String>, PathBuf)> {
    if has_url_scheme(value) {
        return None;
    }

    let (path_part, query, fragment) = split_local_suffix(value);
    let path = Path::new(path_part);

    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        resolve_relative_local_path(path)?
    };

    Some((query, fragment, resolved))
}

fn parse_file_url(value: &str) -> Option<(PathBuf, Option<String>, Option<String>)> {
    let url = Url::parse(value).ok()?;
    if url.scheme() != "file" {
        return None;
    }

    let path = url.to_file_path().ok()?;
    Some((
        path,
        url.query().map(str::to_owned),
        url.fragment().map(str::to_owned),
    ))
}

fn resolve_relative_local_path(path: &Path) -> Option<PathBuf> {
    let mut components = path.components();
    let first = components.next();
    let second = components.next();

    match (first, second) {
        (Some(Component::Normal(first)), Some(Component::Normal(second)))
            if component_eq(first, "cef") && component_eq(second, "assets") =>
        {
            Some(crate::utils::assets_dir().join(components.as_path()))
        }

        (Some(Component::Normal(first)), _) if component_eq(first, "cef") => None,
        _ => Some(crate::utils::assets_dir().join(path)),
    }
}

fn assets_root() -> Option<PathBuf> {
    let root = crate::utils::assets_dir();

    fs::canonicalize(&root)
        .ok()
        .or_else(|| normalize_path(&root))
}

fn file_path_to_asset_url(
    path: &Path, query: Option<&str>, fragment: Option<&str>,
) -> Option<String> {
    let root = assets_root()?;
    let normalized = normalize_path(path)?;
    let secured = canonicalize_with_missing_tail(&normalized)?;
    let relative = secured.strip_prefix(&root).ok()?;

    let mut url = Url::parse(&format!("{ASSET_SCHEME}://{ASSET_HOST}/")).ok()?;
    {
        let mut segments = url.path_segments_mut().ok()?;
        segments.clear();

        for component in relative.components() {
            if let Component::Normal(segment) = component {
                let segment = segment.to_string_lossy();
                segments.push(segment.as_ref());
            }
        }
    }

    url.set_query(query);
    url.set_fragment(fragment);
    Some(url.into())
}

fn asset_relative_path(url: &Url) -> Option<PathBuf> {
    if !is_asset_location(url) {
        return None;
    }

    let mut relative = PathBuf::new();

    for segment in url.path().split('/') {
        if segment.is_empty() {
            continue;
        }

        let decoded = percent_decode_str(segment).decode_utf8().ok()?;
        if decoded == "." {
            continue;
        }

        if decoded == ".." || decoded.contains('/') || decoded.contains('\\') || decoded.contains('\0') {
            return None;
        }

        relative.push(decoded.as_ref());
    }

    if relative.as_os_str().is_empty() || url.path().ends_with('/') {
        relative.push("index.html");
    }

    Some(relative)
}

fn normalize_path(path: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}

            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }

            Component::Normal(segment) => normalized.push(segment),
        }
    }

    Some(normalized)
}

fn canonicalize_with_missing_tail(path: &Path) -> Option<PathBuf> {
    let normalized = normalize_path(path)?;
    let mut missing = Vec::<OsString>::new();
    let mut current = normalized.as_path();

    loop {
        if current.exists() {
            let mut canonical = fs::canonicalize(current).ok()?;

            for component in missing.iter().rev() {
                canonical.push(component);
            }

            return Some(canonical);
        }

        let Some(name) = current.file_name() else {
            let mut rebuilt = current.to_path_buf();

            for component in missing.iter().rev() {
                rebuilt.push(component);
            }

            return Some(rebuilt);
        };

        missing.push(name.to_os_string());
        current = current.parent()?;
    }
}

fn split_local_suffix(value: &str) -> (&str, Option<String>, Option<String>) {
    let (without_fragment, fragment) = match value.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment.to_owned())),
        None => (value, None),
    };

    let (path, query) = match without_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query.to_owned())),
        None => (without_fragment, None),
    };

    (path, query, fragment)
}

fn has_url_scheme(value: &str) -> bool {
    let Some(idx) = value.find(':') else {
        return false;
    };

    if idx == 1 {
        let rest = &value[idx + 1..];

        if value.as_bytes()[0].is_ascii_alphabetic()
            && (rest.starts_with('/') || rest.starts_with('\\'))
        {
            return false;
        }
    }

    let mut chars = value[..idx].chars();
    matches!(chars.next(), Some(ch) if ch.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

fn is_valid_asset_url(value: &str) -> bool {
    Url::parse(value)
        .ok()
        .map(|url| is_asset_location(&url))
        .unwrap_or(false)
}

fn component_eq(component: &std::ffi::OsStr, expected: &str) -> bool {
    component.to_string_lossy().eq_ignore_ascii_case(expected)
}

pub fn content_type_for_path(path: &Path) -> ContentType {
    let binary = |mime_type| ContentType {
        mime_type,
        charset: None,
    };
    let text = |mime_type| ContentType {
        mime_type,
        charset: Some("utf-8"),
    };

    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("css") => text("text/css"),
        Some("csv") => text("text/csv"),
        Some("gif") => binary("image/gif"),
        Some("htm") | Some("html") => text("text/html"),
        Some("jpeg") | Some("jpg") => binary("image/jpeg"),
        Some("js") | Some("mjs") => text("text/javascript"),
        Some("json") => text("application/json"),
        Some("mp3") => binary("audio/mpeg"),
        Some("m4a") => binary("audio/mp4"),
        Some("mp4") => binary("video/mp4"),
        Some("ogg") => binary("audio/ogg"),
        Some("png") => binary("image/png"),
        Some("svg") => binary("image/svg+xml"),
        Some("txt") => TEXT_PLAIN_UTF8,
        Some("wasm") => binary("application/wasm"),
        Some("webm") => binary("video/webm"),
        Some("webp") => binary("image/webp"),
        Some("woff") => binary("font/woff"),
        Some("woff2") => binary("font/woff2"),
        Some("xml") => text("application/xml"),
        Some("ttf") => binary("font/ttf"),
        Some("otf") => binary("font/otf"),
        Some("ico") => binary("image/x-icon"),
        Some("wav") => binary("audio/wav"),
        Some("opus") => binary("audio/ogg"),
        Some("avif") => binary("image/avif"),
        _ => binary("application/octet-stream"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_scheme_maps_to_webview_origin() {
        assert_eq!(
            to_webview_url("sampcef://assets/ui/index.html?a=1#top"),
            "https://sampcef.assets/ui/index.html?a=1#top"
        );
        assert_eq!(to_webview_url("https://example.com/"), "https://example.com/");
    }

    #[test]
    fn both_asset_origins_are_recognized() {
        assert!(is_asset_request("sampcef://assets/index.html"));
        assert!(is_asset_request("https://sampcef.assets/index.html"));
        assert!(!is_asset_request("https://example.com/index.html"));
    }

    #[test]
    fn parent_segments_never_leave_the_assets_root() {
        let response = resolve_asset_request("GET", "https://sampcef.assets/a/%2E%2E/../../secret.txt");
        assert_eq!(response.relative, "secret.txt");
        assert!(response.path.is_none());
    }

    #[test]
    fn encoded_separators_are_rejected() {
        let response = resolve_asset_request("GET", "https://sampcef.assets/a%2F..%2Fb");
        assert_eq!(response.status_code, 403);
    }

    #[test]
    fn non_get_methods_are_rejected() {
        let response = resolve_asset_request("POST", "https://sampcef.assets/index.html");
        assert_eq!(response.status_code, 405);
    }

    #[test]
    fn text_types_keep_charset_separate_from_mime_type() {
        assert_eq!(
            content_type_for_path(Path::new("index.HTML")),
            ContentType {
                mime_type: "text/html",
                charset: Some("utf-8"),
            }
        );
    }
}
