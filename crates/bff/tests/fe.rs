//! The web UI the bff embeds: `fe/dist` (built by `npm run build` in `fe/`)
//! when it exists, else the fixture under `crates/bff/fe-fixture`, so
//! `cargo test -p pai-bff` never needs node. Each test reads the directory
//! the build embedded (`PAI_BFF_FE_DIR`, from `build.rs`) and checks the routes serve it, byte for byte, with
//! the content type of each file.

mod hermetic;
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use std::path::{Path, PathBuf};
use tower::ServiceExt;

struct Reply {
    status: StatusCode,
    content_type: String,
    /// Every header of the reply, the name lowercased as `http` stores it.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

async fn get(uri: &str) -> Reply {
    send(Method::GET, uri).await
}

async fn send(method: Method, uri: &str) -> Reply {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .expect("request");
    hermetic::redirect();
    let response = pai_bff::router()
        .oneshot(request)
        .await
        .expect("infallible");
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| v.to_str().expect("ascii content-type").to_string())
        .unwrap_or_default();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                String::from_utf8_lossy(value.as_bytes()).to_string(),
            )
        })
        .collect();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes()
        .to_vec();
    Reply {
        status,
        content_type,
        headers,
        body,
    }
}

impl Reply {
    /// The values the reply carries under `name`, in the order they came.
    fn values_of(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// The two headers that keep another site's page from framing this UI and
    /// from reading a body as a type it is not, each exactly once: the bff is
    /// reachable from the LAN over plain HTTP, so a page of anywhere else must
    /// not be able to show it, and no body may be sniffed into a script. No
    /// Content-Security-Policy here: that one is agreed with the web UI first.
    fn assert_security_headers(&self) {
        for (name, want) in [
            ("x-frame-options", "DENY"),
            ("x-content-type-options", "nosniff"),
        ] {
            assert_eq!(
                self.values_of(name),
                vec![want],
                "{name} exactly once: {:?}",
                self.headers
            );
        }
    }
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fe-fixture")
}

/// The directory the build embedded, absolute, as `build.rs` chose it
/// (`PRIVATE_AI_FE_DIST`, else `fe/dist`, else the fixture) and exported in
/// `PAI_BFF_FE_DIR`. Read from the build, not decided again here: a `fe/dist`
/// made after the build is not what the binary holds.
fn embedded() -> PathBuf {
    let dir = PathBuf::from(env!("PAI_BFF_FE_DIR"));
    assert!(
        dir.is_absolute(),
        "PAI_BFF_FE_DIR {} is relative",
        dir.display()
    );
    dir
}

/// The `/assets/...` paths the page names in a `src="..."` or `href="..."`.
fn asset_refs(index: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for attr in ["src=\"", "href=\""] {
        for (at, _) in index.match_indices(attr) {
            let rest = &index[at + attr.len()..];
            let value = &rest[..rest.find('"').expect("closing quote")];
            if value.starts_with("/assets/") {
                refs.push(value.to_string());
            }
        }
    }
    refs
}

// ── Failure paths first ─────────────────────────────────────────────────

/// A file the build did not produce is a 404 under `/assets/` too, and a
/// path cannot climb out of it to another embedded file.
#[tokio::test]
async fn an_unknown_asset_is_not_found() {
    for uri in [
        "/assets/no-such-file.js",
        "/assets/",
        "/assets",
        "/assets/../index.html",
        "/assets/%2e%2e/index.html",
        "/fe-fixture/index.html",
    ] {
        let r = get(uri).await;
        assert_eq!(
            r.status,
            StatusCode::NOT_FOUND,
            "GET {uri}: {}",
            String::from_utf8_lossy(&r.body)
        );
    }
}

/// The page and its assets are read-only.
#[tokio::test]
async fn the_page_refuses_another_method() {
    let index = std::fs::read_to_string(embedded().join("index.html")).expect("index.html");
    let js = asset_refs(&index)
        .into_iter()
        .find(|r| r.ends_with(".js"))
        .expect("a script");
    for uri in ["/", js.as_str()] {
        let r = send(Method::POST, uri).await;
        assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED, "POST {uri}");
    }
}

// ── What it serves ──────────────────────────────────────────────────────

/// Without `fe/dist` the fixture is embedded: it names a script and a
/// stylesheet, so both content types are checked without node.
#[test]
fn the_fixture_names_a_script_and_a_stylesheet() {
    let index = std::fs::read_to_string(fixture().join("index.html")).expect("fixture index");
    let refs = asset_refs(&index);
    assert!(refs.iter().any(|r| r.ends_with(".js")), "{refs:?}");
    assert!(refs.iter().any(|r| r.ends_with(".css")), "{refs:?}");
    for r in &refs {
        assert!(fixture().join(&r[1..]).is_file(), "fixture lacks {r}");
    }
}

/// `GET /` serves the embedded `index.html` as HTML.
#[tokio::test]
async fn root_serves_the_embedded_index() {
    let dir = embedded();
    let expected = std::fs::read(dir.join("index.html")).expect("index.html");
    let r = get("/").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.content_type.starts_with("text/html"),
        "content-type {:?}",
        r.content_type
    );
    assert_eq!(
        String::from_utf8_lossy(&r.body),
        String::from_utf8_lossy(&expected),
        "GET / is not {}",
        dir.display()
    );
}

/// Every asset the page names is served at its path, byte for byte, as
/// `text/javascript` (RFC 9239), `text/css` or `font/woff2` (RFC 9239).
#[tokio::test]
async fn the_assets_the_page_names_are_served_with_their_type() {
    let dir = embedded();
    let index = std::fs::read_to_string(dir.join("index.html")).expect("index.html");
    let refs = asset_refs(&index);
    assert!(
        refs.iter().any(|r| r.ends_with(".js")),
        "{} names no script: {refs:?}",
        dir.display()
    );
    for uri in &refs {
        let expected = std::fs::read(dir.join(&uri[1..])).expect("the named file");
        let r = get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "GET {uri}");
        let wanted = if uri.ends_with(".js") {
            "text/javascript"
        } else if uri.ends_with(".css") {
            "text/css"
        } else if uri.ends_with(".woff2") {
            "font/woff2"
        } else {
            panic!("no content type pinned for {uri}")
        };
        assert!(
            r.content_type.starts_with(wanted),
            "GET {uri}: content-type {:?}, wanted {wanted}",
            r.content_type
        );
        assert!(r.body == expected, "GET {uri}: not the embedded bytes");
    }
}

/// The page, every asset it names and the 404 of an asset the build did not
/// produce are answers of the same router, so each carries the framing and the
/// sniffing header exactly once too: the embedded files are bytes a browser
/// renders and sniffs, and the refusal of a path under `/assets/` is a reply
/// built by no route.
#[tokio::test]
async fn the_page_and_its_assets_carry_the_framing_and_sniffing_headers() {
    let index = std::fs::read_to_string(embedded().join("index.html")).expect("index.html");
    let refs = asset_refs(&index);
    assert!(
        refs.iter().any(|r| r.ends_with(".js")),
        "the page names no script: {refs:?}"
    );
    let missing = get("/assets/no-such-file.js").await;
    assert_eq!(
        missing.status,
        StatusCode::NOT_FOUND,
        "the asset is not there: {}",
        String::from_utf8_lossy(&missing.body)
    );
    let mut uris = vec!["/", "/assets/no-such-file.js"];
    uris.extend(refs.iter().map(String::as_str));
    for uri in uris {
        get(uri).await.assert_security_headers();
    }
}

// ── Caching ─────────────────────────────────────────────────────────────

/// The page is the one unhashed file, so a browser must ask again each time:
/// `GET /` answers `Cache-Control: no-cache`, and no other value.
#[tokio::test]
async fn the_root_page_is_revalidated_on_every_load() {
    let r = get("/").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.values_of("cache-control"), vec!["no-cache"], "GET /");
}

/// The assets carry a content hash in their names, so each one is cached for a
/// year and never revalidated: `public, max-age=31536000, immutable`.
#[tokio::test]
async fn every_asset_the_page_names_is_cached_as_immutable() {
    let index = std::fs::read_to_string(embedded().join("index.html")).expect("index.html");
    let refs = asset_refs(&index);
    assert!(!refs.is_empty(), "the page names no asset");
    for uri in &refs {
        let r = get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "GET {uri}");
        assert_eq!(
            r.values_of("cache-control"),
            vec!["public, max-age=31536000, immutable"],
            "GET {uri}"
        );
    }
}

/// A missing asset is not the hashed file, so the immutable header never
/// goes on its 404: a browser would keep the refusal for a year.
#[tokio::test]
async fn a_missing_asset_is_not_cached_as_immutable() {
    let r = get("/assets/no-such-file-0000.js").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert!(
        r.values_of("cache-control")
            .iter()
            .all(|v| !v.contains("immutable")),
        "the 404 carries {:?}",
        r.values_of("cache-control")
    );
}
