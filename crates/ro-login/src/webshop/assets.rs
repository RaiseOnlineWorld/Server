//! The shop's design files, read at run time from a configured local folder (K203: the official
//! shop's HTML, styles and pictures never enter the repository). The folder is the layout of the
//! local copy `docs/research/shop` (its README): `design/pages/home.html` (whose `<style>` blocks
//! are the shop's `/shop.css`), `design/site/assets/…` and `design/site/imgs/…` (the site's pictures and
//! scripts' styles), `images/products/…` (the product pictures).
//!
//! The pictures are large (up to 30 MB): a reduced copy in `images/products/small/` is served in
//! place of its original, a file is read in chunks as the client takes it, and none above
//! [`MAX_FILE_BYTES`] is served (area review C-1).
//!
//! A missing folder or file is no error of the server: the page renders with our own minimal
//! styles and the picture answers 404.

use std::path::{Path, PathBuf};

use axum::body::Body;
use tokio::io::AsyncReadExt as _;
use tokio_util::io::ReaderStream;

/// The file of the official page whose styles the shop serves.
const STYLE_PAGE: &str = "design/pages/home.html";
/// The folder of the site's own files (`/assets/…`, `/imgs/…`).
const SITE_DIR: &str = "design/site";
/// The folder of the product pictures (`/images/…`).
const PRODUCT_IMAGE_DIR: &str = "images/products";
/// The folder beside the originals that holds their reduced copies, `<name>.webp`
/// (`tools/cash-shop/reduce_pictures.py`).
const REDUCED_DIR: &str = "small";
/// The largest file served; a larger one answers 404 until it has a reduced copy. 8 MiB (`guessed`):
/// 39 of the official shop's 449 pictures are larger, up to 30 MB.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// The bytes of a file read and sent at a time.
pub const CHUNK_BYTES: usize = 64 * 1024;
/// The longest file name served.
const MAX_NAME_CHARS: usize = 128;

/// How long a client may keep a design file: a day (`guessed`). The files are public and change only
/// when the operator renews the folder.
pub const CACHE_CONTROL: &str = "public, max-age=86400";

/// Where a request path is served from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    /// `/assets/<path>` and `/imgs/<path>`: the site's files.
    Site,
    /// `/images/<file>`: a product picture.
    ProductImage,
}

/// The local design folder.
#[derive(Debug, Clone)]
pub struct ShopAssets {
    root: PathBuf,
    styles: String,
}

impl ShopAssets {
    /// The folder `root`; the official styles are read once now (a missing file: none).
    pub fn load(root: PathBuf) -> Self {
        let styles = std::fs::read_to_string(root.join(STYLE_PAGE))
            .map(|page| style_blocks(&page))
            .unwrap_or_default();
        if styles.is_empty() {
            tracing::warn!(dir = %root.display(), "web shop design folder has no styles; the page uses its own");
        }
        let unserved = unserved_pictures(&root.join(PRODUCT_IMAGE_DIR));
        if unserved > 0 {
            tracing::warn!(
                unserved,
                limit_bytes = MAX_FILE_BYTES,
                "web shop pictures above the size limit without a reduced copy; run tools/cash-shop/reduce_pictures.py"
            );
        }
        Self { root, styles }
    }

    /// No folder: our own styles only (tests).
    pub fn none() -> Self {
        Self {
            root: PathBuf::new(),
            styles: String::new(),
        }
    }

    /// The text of the official page's `<style>` blocks.
    pub fn styles(&self) -> &str {
        &self.styles
    }

    /// The file a request path names, if it is a safe relative path inside its folder.
    pub fn file(&self, kind: AssetKind, path: &str) -> Option<PathBuf> {
        if self.root.as_os_str().is_empty() || !safe_relative(path) {
            return None;
        }
        let base = match kind {
            AssetKind::Site => self.root.join(SITE_DIR),
            AssetKind::ProductImage => self.root.join(PRODUCT_IMAGE_DIR),
        };
        Some(base.join(path))
    }

    /// Opens the file a request path names: its reduced copy when there is one, else the original.
    /// `None` for a path outside the folder, no file, and a file above [`MAX_FILE_BYTES`].
    pub async fn open(&self, kind: AssetKind, path: &str) -> Option<OpenAsset> {
        let original = self.file(kind, path)?;
        if kind == AssetKind::ProductImage
            && let Some(reduced) = reduced_copy(&original)
            && let Some(found) = open_bounded(&reduced).await
        {
            return Some(found);
        }
        open_bounded(&original).await
    }
}

/// A file to send: its length is fixed when it is opened, its bytes are read as they are sent.
#[derive(Debug)]
pub struct OpenAsset {
    file: tokio::fs::File,
    /// Its size in bytes, at most [`MAX_FILE_BYTES`].
    pub length: u64,
    /// Its content type.
    pub content_type: &'static str,
}

impl OpenAsset {
    /// The bytes in chunks of at most [`CHUNK_BYTES`], so a client costs one chunk of memory and not
    /// the file.
    pub fn into_body(self) -> Body {
        Body::from_stream(ReaderStream::with_capacity(
            self.file.take(self.length),
            CHUNK_BYTES,
        ))
    }
}

/// `<folder>/small/<name>.webp` for `<folder>/<name>`.
fn reduced_copy(original: &Path) -> Option<PathBuf> {
    let mut name = original.file_name()?.to_owned();
    name.push(".webp");
    Some(original.parent()?.join(REDUCED_DIR).join(name))
}

async fn open_bounded(path: &Path) -> Option<OpenAsset> {
    let file = tokio::fs::File::open(path).await.ok()?;
    let found = file.metadata().await.ok()?;
    if !found.is_file() {
        return None;
    }
    let length = found.len();
    if length > MAX_FILE_BYTES {
        tracing::debug!(file = %path.display(), length, "design file above the size cap, not served");
        return None;
    }
    Some(OpenAsset {
        file,
        length,
        content_type: content_type(path),
    })
}

/// The pictures of `folder` above [`MAX_FILE_BYTES`] without a reduced copy: they are not served.
fn unserved_pictures(folder: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > MAX_FILE_BYTES)
                && reduced_copy(&entry.path()).is_none_or(|copy| !copy.is_file())
        })
        .count()
}

/// Whether `path` is a relative path of plain names: no `..`, no root, no drive, no backslash, no
/// empty part, nothing but letters, digits, `.`, `_`, `-`.
pub fn safe_relative(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part.chars().count() <= MAX_NAME_CHARS
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
        && !Path::new(path).is_absolute()
}

/// The content type of a served file by its extension.
pub fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The text inside every `<style …>…</style>` block of `page`, joined.
fn style_blocks(page: &str) -> String {
    let mut out = String::new();
    let mut rest = page;
    while let Some(open) = rest.find("<style") {
        let Some(after_open) = rest.get(open..) else {
            break;
        };
        let Some(body_start) = after_open.find('>') else {
            break;
        };
        let Some(body) = after_open.get(body_start.saturating_add(1)..) else {
            break;
        };
        let Some(close) = body.find("</style>") else {
            break;
        };
        out.push_str(body.get(..close).unwrap_or_default());
        out.push('\n');
        rest = body.get(close..).unwrap_or_default();
    }
    // A style block never closes the page's own `<style>`, whatever the case of the tag (M-8).
    escape_closing_tags(&out)
}

/// `text` with every `</` as `<\/`, so no closing tag of any name is left and none can form
/// (re-review R1-M-6): CSS reads `\/` as `/`, so a picture written inside a style keeps its text.
fn escape_closing_tags(text: &str) -> String {
    text.replace("</", "<\\/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_relative_paths_are_served() {
        for good in [
            "a7-6-min.png",
            "assets/img/logo.png",
            "js/toast/toastr.min.css",
        ] {
            assert!(safe_relative(good), "{good}");
        }
        let bad = [
            "",
            "../secret",
            "a/../../b",
            "/etc/passwd",
            "C:/x",
            "a\\b",
            "a//b",
            "./a",
            "a b.png",
            "%2e%2e/x",
        ];
        // Vacuum guard: every bad form is tried.
        assert_eq!(bad.len(), 10);
        for path in bad {
            assert!(!safe_relative(path), "{path}");
        }
        assert!(
            ShopAssets::none()
                .file(AssetKind::Site, "logo.png")
                .is_none()
        );
    }

    #[test]
    fn a_picture_above_the_cap_needs_a_reduced_copy() {
        let dir = tempfile::tempdir().unwrap();
        let sized = |name: &str, bytes: u64| {
            let file = std::fs::File::create(dir.path().join(name)).unwrap();
            file.set_len(bytes).unwrap();
        };
        sized("small-enough.png", MAX_FILE_BYTES);
        sized("large.png", MAX_FILE_BYTES + 1);
        sized("large.gif", MAX_FILE_BYTES + 1);
        assert_eq!(unserved_pictures(dir.path()), 2);
        std::fs::create_dir(dir.path().join(REDUCED_DIR)).unwrap();
        sized("small/large.gif.webp", 1);
        assert_eq!(unserved_pictures(dir.path()), 1);
        assert_eq!(unserved_pictures(&dir.path().join("none")), 0);
    }

    #[test]
    fn the_style_blocks_of_a_page_are_joined() {
        let page = "<html><style>a{b:c}</style><p>x</p><style media=\"all\">d{e:f}</style></html>";
        assert_eq!(style_blocks(page), "a{b:c}\nd{e:f}\n");
        assert_eq!(style_blocks("<p>no style</p>"), "");
        // A closing tag in any case inside a block never closes the page's own `<style>`.
        let sneaky = "<style>a{}</StYlE ><script>x</script><style>b{}</style>";
        let joined = style_blocks(sneaky);
        assert!(!joined.to_ascii_lowercase().contains("</style"), "{joined}");
        // Taking the tag out must not build it again from what stood around it (R1-M-6).
        let nested = "<style>a{}</sty</stylele><p>x</p></style>";
        let joined = style_blocks(nested);
        assert!(joined.contains("a{}"), "vacuum guard: {joined}");
        assert!(!joined.to_ascii_lowercase().contains("</style"), "{joined}");
        assert_eq!(content_type(Path::new("x.png")), "image/png");
        assert_eq!(content_type(Path::new("x.css")), "text/css; charset=utf-8");
    }
}
