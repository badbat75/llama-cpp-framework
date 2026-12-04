//! M5a: the bff's POST config (`bff_curl_post_config`). Failure path first.
//! The config is text: the caller pipes it on stdin, so no argv is asserted.

use super::*;

const FORM: &str = "application/x-www-form-urlencoded";

#[test]
fn post_url_with_a_control_character_is_refused() {
    let url = "https://huggingface.co/oauth/token\nurl = \"https://evil.example/\"";
    assert!(bff_curl_post_config(url, &[], FORM).is_err());
}

#[test]
fn post_body_is_percent_encoded_on_one_data_raw_line() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("device_code", "a b&c\"d")],
        FORM,
    )
    .expect("a valid post config");
    assert!(
        config
            .lines()
            .any(|l| l == r#"data-raw = "device_code=a%20b%26c%22d""#),
        "the body rides one data-raw line, values encoded: {config}"
    );
}

#[test]
fn post_config_is_https_only_and_names_no_redirect() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("client_id", "abc-123")],
        FORM,
    )
    .expect("a valid post config");
    assert!(
        config.lines().any(|l| l == r#"proto = "=https""#),
        "the bff's fixed profile: https only: {config}"
    );
    assert!(
        !config.to_ascii_lowercase().contains("location"),
        "no redirect is followed: {config}"
    );
}

#[test]
fn post_config_carries_the_content_type_header() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("client_id", "abc-123")],
        FORM,
    )
    .expect("a valid post config");
    assert!(
        config
            .lines()
            .any(|l| l == format!(r#"header = "Content-Type: {FORM}""#)),
        "the form content type rides a header: {config}"
    );
}

// ── Review M5a: the body's encoding ──────────────────────────────────────

fn data_raw(config: &str) -> Option<String> {
    config
        .lines()
        .find_map(|l| l.strip_prefix("data-raw = "))
        .map(str::to_string)
}

#[test]
fn post_two_pairs_are_joined_with_an_ampersand() {
    let config = bff_curl_post_config(
        "https://huggingface.co/oauth/token",
        &[("a", "1"), ("b", "2")],
        FORM,
    )
    .expect("a valid post config");
    assert_eq!(data_raw(&config).as_deref(), Some(r#""a=1&b=2""#));
}

#[test]
fn post_multi_byte_value_is_percent_encoded_byte_by_byte() {
    let config = bff_curl_post_config("https://huggingface.co/oauth/token", &[("k", "é")], FORM)
        .expect("a valid post config");
    assert_eq!(data_raw(&config).as_deref(), Some(r#""k=%C3%A9""#));
}

#[test]
fn post_key_that_needs_encoding_is_encoded() {
    let config = bff_curl_post_config("https://huggingface.co/oauth/token", &[("a b", "1")], FORM)
        .expect("a valid post config");
    assert_eq!(data_raw(&config).as_deref(), Some(r#""a%20b=1""#));
}

// ── 38H1: the search helpers, moved from pai-app ──

const FIXTURE: &str = r#"[
    {"id":"Qwen/Qwen3-0.6B-GGUF","gated":false,"private":false,"downloads":231589,"likes":120,"lastModified":"2026-10-27T12:34:56.000Z",
     "siblings":[{"rfilename":".gitattributes"},{"rfilename":"Qwen3-0.6B-Q8_0.gguf"},{"rfilename":"README.md"}]},
    {"id":"unsloth/Qwen3.6-35B-A3B-MTP-GGUF","gated":false,"private":false,"downloads":1251077,
     "siblings":[{"rfilename":"BF16/Qwen3.6-35B-A3B-BF16-00001-of-00002.gguf"},{"rfilename":"BF16/Qwen3.6-35B-A3B-BF16-00002-of-00002.gguf"},
                 {"rfilename":"Qwen3.6-35B-A3B-MXFP4_MOE.gguf"},{"rfilename":"Qwen3.6-35B-A3B-Q8_0.gguf"},{"rfilename":"Qwen3.6-35B-A3B-UD-IQ2_M.gguf"},
                 {"rfilename":"Qwen3.6-35B-A3B-UD-Q4_K_M.gguf"},{"rfilename":"Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf"},{"rfilename":"mmproj-BF16.gguf"}]},
    {"id":"google/gemma-3-4b-it-qat-q4_0-gguf","gated":"manual","private":false,"downloads":3330,
     "siblings":[{"rfilename":"gemma-3-4b-it-q4_0.gguf"},{"rfilename":"mmproj-model-f16-4B.gguf"}]},
    {"id":"ggml-org/tinygemma3-GGUF","gated":false,"downloads":73988,
     "siblings":[{"rfilename":"mmproj-tinygemma3.gguf"},{"rfilename":"tinygemma3-Q8_0.gguf"}]}
]"#;

fn hit(v: serde_json::Value) -> SearchHit {
    hits_from_search(&serde_json::json!([v])).unwrap().remove(0)
}

#[test]
fn a_search_answer_that_is_not_a_list_is_a_protocol_change() {
    let v = serde_json::json!({"error": "x"});
    assert!(matches!(
        hits_from_search(&v),
        Err(HfError::Http { status: 200, .. })
    ));
}

#[test]
fn a_bad_updated_is_none_and_a_good_one_is_kept() {
    for bad in ["yesterday", "2026-13-40T00:00:00Z", "", "2026-10-27"] {
        let h = hit(serde_json::json!({"id": "o/r", "lastModified": bad}));
        assert_eq!(h.updated, None, "{bad:?}");
    }
    let h = hit(serde_json::json!({"id": "o/r", "lastModified": 5}));
    assert_eq!(h.updated, None, "not a string");
    let h = hit(serde_json::json!({"id": "o/r"}));
    assert_eq!(h.updated, None, "absent");
    let h = hit(serde_json::json!({"id": "o/r", "lastModified": "2026-10-27T12:34:56.000Z"}));
    assert_eq!(h.updated.as_deref(), Some("2026-10-27T12:34:56.000Z"));
    let h = hit(serde_json::json!({"id": "o/r", "lastModified": "2026-10-27T12:34:56+02:00"}));
    assert_eq!(h.updated.as_deref(), Some("2026-10-27T12:34:56+02:00"));
}

#[test]
fn likes_read_as_u64_else_zero() {
    assert_eq!(hit(serde_json::json!({"id": "o/r", "likes": 42})).likes, 42);
    assert_eq!(hit(serde_json::json!({"id": "o/r"})).likes, 0);
    assert_eq!(hit(serde_json::json!({"id": "o/r", "likes": -3})).likes, 0);
    assert_eq!(hit(serde_json::json!({"id": "o/r", "likes": "9"})).likes, 0);
}

#[test]
fn the_search_url_carries_the_sort_and_one_expand_per_field() {
    let u = search_url(
        "https://hf.test/",
        "qwen3 8b/ü&x",
        30,
        SearchSort::Downloads,
    );
    assert_eq!(
        u,
        "https://hf.test/api/models?search=qwen3%208b%2F%C3%BC%26x&filter=gguf&sort=downloads&direction=-1\
         &limit=30&expand%5B%5D=downloads&expand%5B%5D=likes&expand%5B%5D=lastModified\
         &expand%5B%5D=gated&expand%5B%5D=private&expand%5B%5D=siblings&expand%5B%5D=gguf"
    );
    assert!(
        !u.contains('[') && !u.contains(' ') && !u.contains('"'),
        "nothing curl globs or the config quotes"
    );
    assert!(
        !u.contains("expand=") && !u.contains(','),
        "not a comma list"
    );
    for (sort, word) in [
        (SearchSort::Downloads, "downloads"),
        (SearchSort::Likes, "likes"),
        (SearchSort::LastModified, "lastModified"),
    ] {
        let u = search_url("e/", "q", 5, sort);
        assert!(
            u.contains(&format!("&sort={word}&direction=-1&limit=5&")),
            "{u}"
        );
    }
    assert!(search_url("e/", "q", 0, SearchSort::Downloads).contains("&limit=1&"));
}

#[test]
fn percent_encoding_keeps_only_the_unreserved() {
    assert_eq!(percent_encode("aZ09-._~"), "aZ09-._~");
    assert_eq!(
        percent_encode("a b+c/\u{fc}\n\""),
        "a%20b%2Bc%2F%C3%BC%0A%22"
    );
}

#[test]
fn a_query_is_trimmed_folded_and_bounded() {
    assert_eq!(parse_query("  qwen3 \t 8b ").unwrap(), "qwen3 8b");
    assert!(parse_query("   ").is_err());
    assert!(parse_query(&"x".repeat(201)).is_err());
    assert!(parse_query(&"x".repeat(200)).is_ok());
    assert!(parse_query("a\u{7}b").is_err());
}

#[test]
fn search_answers_parse_into_rows_with_quants_and_sidecars() {
    let v: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    let hits = hits_from_search(&v).unwrap();
    let repos: Vec<&str> = hits.iter().map(|h| h.repo.as_str()).collect();
    assert_eq!(
        repos,
        [
            "Qwen/Qwen3-0.6B-GGUF",
            "unsloth/Qwen3.6-35B-A3B-MTP-GGUF",
            "google/gemma-3-4b-it-qat-q4_0-gguf",
            "ggml-org/tinygemma3-GGUF"
        ],
        "the API's order is kept"
    );
    let q = &hits[0];
    assert_eq!(
        (q.downloads, q.likes, q.gated, q.private, q.mmproj),
        (231589, 120, false, false, false)
    );
    assert_eq!(q.updated.as_deref(), Some("2026-10-27T12:34:56.000Z"));
    assert_eq!(q.quants, ["Q8_0"]);
    let moe = &hits[1];
    assert_eq!(
        moe.quants,
        ["IQ2_M", "MXFP4_MOE", "Q4_K_M", "Q4_K_XL", "Q8_0", "BF16"]
    );
    assert!(moe.mmproj && moe.drafters.is_empty());
    assert_eq!((moe.likes, moe.updated.as_deref()), (0, None));
    assert!(hits[2].gated, "\"manual\" is gated");
    assert!(!hits[3].private, "a missing field is not private");

    let v = serde_json::json!([
        {"id": "o/r", "siblings": [{"rfilename": "m-Q4_K_M.gguf"}, {"rfilename": "mtp-Q8_0.gguf"}, {"rfilename": "x-dflash-Q4.gguf"}]},
        {"siblings": []}
    ]);
    let h = hits_from_search(&v).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].drafters, [Sidecar::Mtp, Sidecar::Dflash]);

    // Ids are the remote's data: one `parse_spec` would refuse is dropped.
    let v = serde_json::json!([
        {"id": "../evil", "siblings": []},
        {"id": "o/r\nx", "siblings": []},
        {"id": "a/b/c", "siblings": []},
        {"id": "o/ok", "siblings": []}
    ]);
    let h = hits_from_search(&v).unwrap();
    assert_eq!(
        h.iter().map(|h| h.repo.as_str()).collect::<Vec<_>>(),
        ["o/ok"]
    );
    assert_eq!(hits_from_search(&serde_json::json!([])).unwrap(), []);
}

#[test]
fn the_gguf_summary_gives_kind_and_parameter_count() {
    let v = serde_json::json!([
        {"id": "unsloth/Qwen3-30B-A3B-GGUF", "gguf": {"total": 30532122624u64, "architecture": "qwen3moe", "chat_template": "{%...%}"}},
        {"id": "Qwen/Qwen3-8B-GGUF", "gguf": {"total": 8190735360u64, "architecture": "qwen3"}},
        {"id": "bartowski/Meta-Llama-3.1-8B-Instruct-GGUF", "gguf": {"total": 8030261312u64, "architecture": "llama"}},
        {"id": "o/zero", "gguf": {"total": 0}},
        {"id": "o/no-summary"}
    ]);
    let h = hits_from_search(&v).unwrap();
    let got: Vec<(ModelKind, Option<u64>)> = h.iter().map(|h| (h.kind, h.params)).collect();
    assert_eq!(
        got,
        [
            (ModelKind::Moe, Some(30_532_122_624)),
            (ModelKind::Dense, Some(8_190_735_360)),
            (ModelKind::Unknown, Some(8_030_261_312)),
            (ModelKind::Unknown, None),
            (ModelKind::Unknown, None),
        ]
    );
}

#[test]
fn model_kind_trusts_the_arch_then_the_name_and_never_guesses() {
    assert_eq!(model_kind(Some("qwen3moe"), "o/x"), ModelKind::Moe);
    assert_eq!(model_kind(Some("deepseek2"), "o/x"), ModelKind::Moe);
    assert_eq!(model_kind(Some("gpt-oss"), "o/x"), ModelKind::Moe);
    assert_eq!(model_kind(Some("mistral-large4"), "o/x"), ModelKind::Moe);
    assert_eq!(model_kind(Some("qwen3"), "o/Qwen3-8B"), ModelKind::Dense);
    assert_eq!(model_kind(Some("gemma3"), "o/x"), ModelKind::Dense);
    assert_eq!(
        model_kind(Some("llama"), "o/Llama-3.1-8B"),
        ModelKind::Unknown
    );
    assert_eq!(
        model_kind(Some("llama"), "o/Mixtral-8x22B-v0.1"),
        ModelKind::Moe
    );
    assert_eq!(
        model_kind(None, "o/Qwen3-Coder-30B-A3B-Instruct-GGUF"),
        ModelKind::Moe
    );
    assert_eq!(model_kind(None, "o/Ling-A1.5B"), ModelKind::Moe);
    assert_eq!(model_kind(None, "o/Qwen3-8B"), ModelKind::Unknown);
    for name in ["o/alpha-b", "o/ab", "o/AWQ-8B", "o/x-7b", "o/max-8b"] {
        assert_eq!(
            model_kind(Some("llama"), name),
            ModelKind::Unknown,
            "{name}"
        );
    }
}

#[test]
fn quants_come_one_per_model_file_ordered_by_bits() {
    let paths = [
        "m-Q8_0.gguf",
        "m-Q4_K_M.gguf",
        "Q4_K_M/m-Q4_K_M.gguf",
        "BF16/m-BF16-00002-of-00002.gguf",
        "BF16/m-BF16-00001-of-00002.gguf",
        "mtp-Q8_0.gguf",
        "mmproj-F16.gguf",
        "model.gguf",
        "README.md",
    ];
    assert_eq!(quants_of(&paths), ["Q4_K_M", "Q8_0", "BF16", "model"]);
    assert!(quants_of(&["mmproj-F16.gguf"]).is_empty());
}

// ── 19c-K1: the projector and the drafter of a repository (ARCHITECTURE.md
// "(11) The projector and the draft from the main model's repo") ──────────

/// Failure path first: a repository id or a file that is not a plain one is
/// refused before any URL or path is built from it.
#[test]
fn k1_resolve_url_refuses_an_unsafe_repo_or_file() {
    for repo in [
        "",
        "org",
        "org/repo/extra",
        "../repo",
        "org/..",
        "org/repo?q=1",
        "org/re po",
        "org/rep:o",
        "org//repo",
        "org/.repo",
    ] {
        assert!(
            resolve_url(repo, "mmproj-F16.gguf").is_err(),
            "repo {repo:?} is refused"
        );
    }
    for file in [
        "",
        "../m.gguf",
        "sub/../m.gguf",
        "/m.gguf",
        "a//m.gguf",
        "a\\m.gguf",
        "C:m.gguf",
        "m.gguf\n",
    ] {
        assert!(
            resolve_url("org/repo", file).is_err(),
            "file {file:?} is refused"
        );
    }
}

/// The URL is the fixed host, the `resolve/main` branch and the two values,
/// each path segment percent-encoded with the RFC 3986 unreserved set kept.
#[test]
fn k1_resolve_url_is_the_fixed_resolve_main_url() {
    assert_eq!(
        resolve_url("org/repo", "mmproj-F16.gguf").ok().as_deref(),
        Some("https://huggingface.co/org/repo/resolve/main/mmproj-F16.gguf")
    );
    assert_eq!(
        resolve_url("org/repo", "a+b c.gguf").ok().as_deref(),
        Some("https://huggingface.co/org/repo/resolve/main/a%2Bb%20c.gguf")
    );
}

/// The shape `resolve_url` builds is the only one `parse_resolve_url` takes:
/// parsing what was built gives back the repository and the file.
#[test]
fn k1_parse_resolve_url_round_trips_what_resolve_url_builds() {
    for (repo, file) in [
        ("org/repo", "mmproj-F16.gguf"),
        ("org/repo", "sub dir/clip v2.gguf"),
    ] {
        let url = resolve_url(repo, file).expect("a safe pair builds");
        assert_eq!(
            parse_resolve_url(&url).expect("what resolve_url built parses"),
            (repo.to_string(), file.to_string()),
            "{url}"
        );
    }
}

/// A projector URL is refused unless it is exactly the shape `resolve_url`
/// builds: https, huggingface.co, no port, userinfo, query or fragment, no
/// dot segment, no encoded `/`, a `.gguf` file, and the canonical encoding.
#[test]
fn k1_parse_resolve_url_refuses_every_other_shape() {
    for url in [
        "http://huggingface.co/org/repo/resolve/main/m.gguf",
        "https://evil.example/org/repo/resolve/main/m.gguf",
        "https://huggingface.co:443/org/repo/resolve/main/m.gguf",
        "https://user@huggingface.co/org/repo/resolve/main/m.gguf",
        "https://huggingface.co/org/repo/resolve/main/m.gguf?x=1",
        "https://huggingface.co/org/repo/resolve/main/m.gguf#f",
        "https://huggingface.co/org/repo/resolve/main/../m.gguf",
        "https://huggingface.co/org/repo/resolve/main/a%2Fb.gguf",
        "https://huggingface.co/org/repo/resolve/main/m.bin",
        "https://huggingface.co/org/repo/resolve/main/m%41.gguf",
        "https://huggingface.co/org/repo/resolve/dev/m.gguf",
        "https://huggingface.co/org/repo/blob/main/m.gguf",
        "https://huggingface.co/org/repo/resolve/main/",
        " https://huggingface.co/org/repo/resolve/main/m.gguf",
    ] {
        assert!(parse_resolve_url(url).is_err(), "{url} is refused");
    }
}

/// The projector's own path: the models folder, then `mmprojs`, the org and
/// the repo, the file last, where `pai`'s download layout puts a projector.
#[test]
fn k1_projector_dest_is_under_mmprojs_by_org_and_repo() {
    let dest = projector_dest(
        std::path::Path::new("models"),
        "org/repo",
        "mmproj-F16.gguf",
    )
    .expect("a safe pair has a path");
    assert_eq!(
        dest,
        std::path::Path::new("models")
            .join("mmprojs")
            .join("org")
            .join("repo")
            .join("mmproj-F16.gguf")
    );
}

/// Two repositories' projectors of one file name get two paths: the flat name
/// llama.cpp's own `mmproj-url` download would give them is what this avoids.
#[test]
fn k1_projector_dest_keeps_two_repos_same_named_projectors_apart() {
    let models = std::path::Path::new("models");
    let a = projector_dest(models, "org/one", "mmproj-F16.gguf").expect("a path");
    let b = projector_dest(models, "org/two", "mmproj-F16.gguf").expect("a path");
    assert_ne!(a, b);
}

/// An unsafe pair has no projector path either.
#[test]
fn k1_projector_dest_refuses_an_unsafe_pair() {
    let models = std::path::Path::new("models");
    assert!(projector_dest(models, "../repo", "mmproj-F16.gguf").is_err());
    assert!(projector_dest(models, "org/repo", "../m.gguf").is_err());
}

/// Failure path first: a plain model file is no drafter at all.
#[test]
fn k1_drafter_kind_is_none_for_a_plain_model() {
    assert_eq!(drafter_kind("Qwen3-27B-Q8_0.gguf"), None);
}

/// Each drafter keyword gives its kind, and the kind its `--spec-type`:
/// the four drafter kinds of llama.cpp, Eagle3 included.
#[test]
fn k1_drafter_kind_maps_each_keyword_to_its_spec_type() {
    for (file, spec) in [
        ("mtp-Qwen3-27B.gguf", "draft-mtp"),
        ("dflash-Qwen3-27B.gguf", "draft-dflash"),
        ("dspark-Qwen3-27B.gguf", "draft-dspark"),
        ("eagle3-Qwen3-27B.gguf", "draft-eagle3"),
    ] {
        assert_eq!(
            drafter_kind(&format!("mtps/{file}")).map(DrafterKind::spec_type),
            Some(spec),
            "{file}"
        );
    }
}

/// The drafter's keyword is matched anywhere in the file name, as llama.cpp's
/// `is_model_file` and the `NOT_A_MODEL` list do, not only at its start.
#[test]
fn k1_drafter_kind_matches_the_keyword_anywhere_in_the_name() {
    assert_eq!(
        drafter_kind("Qwen3-27B-mtp-Q8_0.gguf").map(DrafterKind::spec_type),
        Some("draft-mtp")
    );
    assert_eq!(
        drafter_kind("Qwen3-27B-dflash-Q4_K_M.gguf").map(DrafterKind::spec_type),
        Some("draft-dflash")
    );
}
