use super::*;
use std::collections::HashMap;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn f(path: &str, size: u64) -> RepoFile {
    RepoFile {
        path: path.into(),
        size,
        oid: format!("oid-{path}"),
    }
}

fn spec(repo: &str, tag: Option<&str>) -> RepoSpec {
    RepoSpec {
        repo: repo.into(),
        tag: tag.map(str::to_string),
        file: None,
    }
}

// ── spec ──

#[test]
fn spec_parses_the_three_forms() {
    assert_eq!(
        parse_spec(" unsloth/Qwen3-8B-GGUF ").unwrap(),
        spec("unsloth/Qwen3-8B-GGUF", None)
    );
    assert_eq!(
        parse_spec("org/repo:q4_k_m").unwrap(),
        spec("org/repo", Some("q4_k_m"))
    );
    assert_eq!(
        parse_spec("https://huggingface.co/org/repo").unwrap(),
        spec("org/repo", None)
    );
    assert_eq!(
        parse_spec("huggingface.co/org/repo/tree/main?x=1#y").unwrap(),
        spec("org/repo", None)
    );
    assert_eq!(
        parse_spec("HTTPS://hf.co/org/repo:Q8_0").unwrap(),
        spec("org/repo", Some("Q8_0"))
    );
    let blob = parse_spec("https://huggingface.co/org/repo/blob/main/sub/m-Q4_K_M.gguf").unwrap();
    assert_eq!(blob.file.as_deref(), Some("sub/m-Q4_K_M.gguf"));
    assert_eq!(blob.repo, "org/repo");
}

#[test]
fn spec_refuses_what_llama_cpp_would() {
    for bad in [
        "",
        "repo",
        "a/b/c",
        "org/-repo",
        "org//repo",
        "org/repo:",
        "org/repo:Q4 K",
        "org/re po",
        "https://example.com/org/repo",
        "https://huggingface.co/datasets/org/data",
        "https://huggingface.co/org",
    ] {
        assert!(parse_spec(bad).is_err(), "{bad:?} should be refused");
    }
}

// ── token, endpoint, redaction ──

#[test]
fn token_debug_never_prints_the_secret() {
    let t = Token::new(" hf_abcdefghijklmnopqrstuvwxyz0123456789 ").unwrap();
    assert_eq!(format!("{t:?}"), "Token(***)");
    assert!(Token::new("hf_a b").is_err());
    assert!(Token::new("hf_\"x").is_err());
    assert!(Token::new("  ").is_err());
    assert_eq!(
        redact(
            "Bearer hf_abcdefghijklmnopqrstuvwxyz0123456789 bad",
            Some(&t)
        ),
        "Bearer *** bad"
    );
    assert_eq!(redact("plain", None), "plain");
}

#[test]
fn token_comes_from_env_then_the_cli_token_file() {
    let read =
        |p: &Path| (p == Path::new("/h/.cache/huggingface/token")).then(|| "hf_file\n".to_string());
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let env = |vars: Vec<(&'static str, &'static str)>| {
        let m: HashMap<&str, &str> = vars.into_iter().collect();
        move |k: &str| m.get(k).map(|v| v.to_string())
    };
    assert_eq!(
        token_from(env(vec![("HF_TOKEN", "hf_env"), (home, "/h")]), read),
        Some(Token("hf_env".into()))
    );
    assert_eq!(
        token_from(env(vec![(home, "/h")]), read),
        Some(Token("hf_file".into()))
    );
    // A padded HF_TOKEN is trimmed; a blank one falls through to the file.
    assert_eq!(
        token_from(env(vec![("HF_TOKEN", " hf_env \n"), (home, "/h")]), read),
        Some(Token("hf_env".into()))
    );
    assert_eq!(
        token_from(env(vec![("HF_TOKEN", "  "), (home, "/h")]), read),
        Some(Token("hf_file".into()))
    );
    // HF_HOME moves the file; a missing file is no token, not an error.
    assert_eq!(
        token_from(env(vec![("HF_HOME", "/elsewhere"), (home, "/h")]), read),
        None
    );
    assert_eq!(token_from(env(vec![]), read), None);
}

#[test]
fn endpoint_follows_llama_cpp_precedence() {
    assert_eq!(endpoint_from(None, None), "https://huggingface.co/");
    assert_eq!(
        endpoint_from(None, Some("https://mirror.test".into())),
        "https://mirror.test/"
    );
    assert_eq!(
        endpoint_from(
            Some("https://a.test/".into()),
            Some("https://b.test".into())
        ),
        "https://a.test/"
    );
    assert_eq!(
        endpoint_from(Some(String::new()), None),
        "https://huggingface.co/"
    );
}

// ── curl plumbing ──

#[test]
fn curl_config_carries_url_and_token_and_the_status_writeout() {
    let t = Token::new("hf_secret").unwrap();
    let c = curl_config("https://h/api/models/o/r/refs", Some(&t)).unwrap();
    assert!(c.contains("url = \"https://h/api/models/o/r/refs\"\n"));
    assert!(c.contains("header = \"Authorization: Bearer hf_secret\"\n"));
    assert!(c.contains("write-out = \"\\n%{http_code}\"\n"));
    assert!(!c.contains("range"));
    assert!(!curl_config("u", None).unwrap().contains("Authorization"));
    assert!(
        c.contains(&format!(
            "user-agent = \"pai/{}\"\n",
            env!("CARGO_PKG_VERSION")
        )),
        "{c}"
    );
    let r = curl_config_with(
        "https://h/o/r/resolve/c/m.gguf",
        None,
        "*/*",
        Some((0, 1023)),
    )
    .unwrap();
    assert!(
        r.contains("range = \"0-1023\"\nmax-filesize = 66560\n"),
        "{r}"
    );
}

#[test]
fn curl_config_values_cannot_break_out_of_their_quotes() {
    assert_eq!(curl_value(r#"a"b\c"#).unwrap(), r#""a\"b\\c""#);
    // A newline would end the line and start an option of its own.
    for bad in ["u\nurl = \"https://evil\"", "u\r", "u\0", "u\u{1b}"] {
        assert!(
            matches!(curl_config(bad, None), Err(HfError::InvalidSpec(_))),
            "{bad:?}"
        );
    }
    let c = curl_config("https://h/x\"y", None).unwrap();
    assert!(c.starts_with("url = \"https://h/x\\\"y\"\n"), "{c}");
    assert_eq!(
        c.lines().count(),
        4,
        "one line per option, nothing smuggled"
    );
}

#[test]
fn binary_curl_output_splits_at_the_last_newline() {
    let mut out = b"GGUF\n\x00\x01\n".to_vec();
    out.extend_from_slice(b"\n206");
    assert_eq!(
        parse_curl_bytes(out).unwrap(),
        (206, b"GGUF\n\x00\x01\n".to_vec())
    );
    assert!(matches!(
        parse_curl_bytes(b"\n000".to_vec()),
        Err(HfError::Network(_))
    ));
    assert!(parse_curl_bytes(b"junk".to_vec()).is_err());
}

#[test]
fn curl_output_splits_body_and_status() {
    assert_eq!(
        parse_curl_output("{\"a\":1}\n200").unwrap(),
        (200, "{\"a\":1}".into())
    );
    assert_eq!(
        parse_curl_output("line1\nline2\n404").unwrap(),
        (404, "line1\nline2".into())
    );
    assert!(parse_curl_output("garbage").is_err());
    assert!(matches!(
        parse_curl_output("\n000"),
        Err(HfError::Network(_))
    ));
}

#[test]
fn curl_exit_codes_read_as_sentences() {
    assert!(curl_failure(6, "x").to_string().contains("resolve"));
    assert!(curl_failure(60, "x").to_string().contains("TLS"));
    assert!(curl_failure(99, "boom").to_string().contains("exit 99"));
}

#[test]
fn api_statuses_map_to_actionable_errors() {
    assert_eq!(
        api_error(404, "", false, "o/r"),
        HfError::NotFoundOrPrivate { repo: "o/r".into() }
    );
    assert_eq!(
        api_error(401, "", false, "o/r"),
        HfError::NotFoundOrPrivate { repo: "o/r".into() }
    );
    assert_eq!(
        api_error(401, "", true, "o/r"),
        HfError::TokenRejected { repo: "o/r".into() }
    );
    assert_eq!(
        api_error(403, "", true, "o/r"),
        HfError::Gated {
            repo: "o/r".into(),
            had_token: true
        }
    );
    assert_eq!(
        api_error(500, "{\"error\":\"oops\"}", false, "o/r"),
        HfError::Http {
            status: 500,
            message: "oops".into()
        }
    );
}

// ── llama.cpp mirrors ──

#[test]
fn split_info_reads_tag_and_shards_like_upstream() {
    let s = split_info("Q4_K_M/Model-UD-Q4_K_XL-00002-of-00003.gguf");
    assert_eq!((s.tag.as_str(), s.index, s.count), ("Q4_K_XL", 2, 3));
    assert_eq!(s.prefix, "Q4_K_M/Model-UD-Q4_K_XL");
    assert_eq!(split_info("model.Q8_0.gguf").tag, "Q8_0");
    assert_eq!(split_info("model.gguf").tag, "");
    assert_eq!(split_info("model.GGUF"), SplitInfo::default());
    assert_eq!(quant_bits("m-BF16.gguf"), 16);
    assert_eq!(quant_bits("m-Q4_K_M.gguf"), 4);
    assert_eq!(quant_bits("m.gguf"), 0);
}

#[test]
fn model_files_exclude_sidecars_by_file_name_only() {
    assert!(is_model_file("Qwen3-8B-Q4_K_M.gguf"));
    assert!(is_model_file("mmproj-dir/Qwen3-8B-Q4_K_M.gguf"));
    for side in [
        "mmproj-F16.gguf",
        "mtp-Q8_0.gguf",
        "x-dflash-Q4.gguf",
        "dspark-q.gguf",
        "imatrix.gguf",
        "eagle3-a.gguf",
    ] {
        assert!(!is_model_file(side), "{side}");
    }
    assert!(!is_model_file("README.md"));
}

#[test]
fn best_model_prefers_q4_k_m_then_q8_0_then_the_first() {
    let files = vec![
        f("m-Q8_0.gguf", 8),
        f("m-Q4_K_M.gguf", 4),
        f("m-Q2_K.gguf", 2),
    ];
    assert_eq!(find_best_model(&files, "").path, "m-Q4_K_M.gguf");
    assert_eq!(find_best_model(&files, "q2_k").path, "m-Q2_K.gguf");
    assert_eq!(find_best_model(&files, "Q5_K_M").path, "");
    // The tag is a whole token: F16 is not BF16 (#31620), `_` does not
    // separate (#31639), a directory does.
    let twins = [f("m-BF16.gguf", 1), f("m-F16.gguf", 1)];
    assert_eq!(find_best_model(&twins, "F16").path, "m-F16.gguf");
    assert_eq!(find_best_model(&[f("m_Q8_0.gguf", 1)], "Q8_0").path, "");
    assert_eq!(
        find_best_model(&[f("Q8_0/Q8_0.gguf", 1)], "Q8_0").path,
        "Q8_0/Q8_0.gguf"
    );
    let only = vec![f("m-IQ3_XS.gguf", 3)];
    assert_eq!(find_best_model(&only, "").path, "m-IQ3_XS.gguf");
    // A later shard never wins, even when it comes first.
    let split = vec![
        f("m-Q4_K_M-00002-of-00002.gguf", 1),
        f("m-Q4_K_M-00001-of-00002.gguf", 1),
    ];
    assert_eq!(
        find_best_model(&split, "").path,
        "m-Q4_K_M-00001-of-00002.gguf"
    );
}

#[test]
fn best_sibling_prefers_depth_then_exact_tag_then_closest_bits() {
    let files = vec![
        f("mmproj-F32.gguf", 1),
        f("mmproj-F16.gguf", 1),
        f("BF16/mmproj-BF16.gguf", 1),
        f("BF16/m-BF16.gguf", 1),
        f("m-Q8_0.gguf", 1),
        f("other/mmproj-Q8_0.gguf", 1),
    ];
    // A root model: the root projectors only (not other/), closest bits to 8.
    assert_eq!(
        find_best_sibling(&files, "m-Q8_0.gguf", "mmproj", "").path,
        "mmproj-F16.gguf"
    );
    // A model in BF16/: its own directory wins over the root.
    assert_eq!(
        find_best_sibling(&files, "BF16/m-BF16.gguf", "mmproj", "").path,
        "BF16/mmproj-BF16.gguf"
    );
    // An exact tag beats closer bits.
    let mtps = vec![f("mtp-Q4_0.gguf", 1), f("mtp-Q8_0.gguf", 1)];
    assert_eq!(
        find_best_sibling(&mtps, "m-Q8_0.gguf", "mtp-", "Q8_0").path,
        "mtp-Q8_0.gguf"
    );
    assert_eq!(
        find_best_sibling(&mtps, "m-Q4_K_M.gguf", "mtp-", "Q4_K_M").path,
        "mtp-Q4_0.gguf"
    );
    assert_eq!(find_best_sibling(&mtps, "m.gguf", "dflash-", "").path, "");
}

// ── listing ──

/// Canned API answers keyed by url.
struct Canned(HashMap<String, (u16, String)>);
impl Fetch for Canned {
    fn get(&self, url: &str, _token: Option<&Token>) -> Result<(u16, String), HfError> {
        self.0
            .get(url)
            .cloned()
            .ok_or_else(|| HfError::Network(format!("unexpected url {url}")))
    }
    fn get_range(
        &self,
        url: &str,
        _token: Option<&Token>,
        _start: u64,
        _len: u64,
    ) -> Result<(u16, Vec<u8>), HfError> {
        Err(HfError::Network(format!("unexpected range request {url}")))
    }
}

fn canned_repo() -> Canned {
    let refs = format!(
        r#"{{"branches":[{{"name":"dev","targetCommit":"{}"}},{{"name":"main","targetCommit":"{COMMIT}"}}]}}"#,
        "f".repeat(40)
    );
    let tree = r#"[
            {"type":"directory","path":"sub"},
            {"type":"file","path":"README.md","size":12,"oid":"aa"},
            {"type":"file","path":"Q-8B-Q8_0.gguf","size":10,"lfs":{"oid":"o1","size":8000}},
            {"type":"file","path":"Q-8B-Q4_K_M.gguf","size":10,"lfs":{"oid":"o2","size":4000}},
            {"type":"file","path":"Q-8B-BF16-00001-of-00002.gguf","lfs":{"oid":"o3","size":9000}},
            {"type":"file","path":"Q-8B-BF16-00002-of-00002.gguf","lfs":{"oid":"o4","size":7000}},
            {"type":"file","path":"mmproj-F16.gguf","lfs":{"oid":"o5","size":600}},
            {"type":"file","path":"mtp-Q8_0.gguf","lfs":{"oid":"o6","size":300}},
            {"type":"file","path":"dflash-Q4_K_M.gguf","lfs":{"oid":"o7","size":200}}
        ]"#;
    let e = "https://hf.test/";
    Canned(HashMap::from([
        (format!("{e}api/models/o/r/refs"), (200, refs)),
        (
            format!("{e}api/models/o/r/tree/{COMMIT}?recursive=true"),
            (200, tree.to_string()),
        ),
    ]))
}

#[test]
fn listing_groups_shards_and_pairs_sidecars() {
    let l = list_repo_with(&canned_repo(), "https://hf.test/", &spec("o/r", None), None).unwrap();
    assert_eq!(l.commit, COMMIT);
    assert_eq!(l.project_url, "https://hf.test/o/r");
    let names: Vec<&str> = l
        .candidates
        .iter()
        .map(|c| c.primary().path.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Q-8B-Q8_0.gguf",
            "Q-8B-Q4_K_M.gguf",
            "Q-8B-BF16-00001-of-00002.gguf"
        ]
    );
    assert_eq!(l.default, 1, "Q4_K_M is upstream's default pick");
    let bf16 = &l.candidates[2];
    assert_eq!(
        (bf16.tag.as_str(), bf16.shards.len(), bf16.size),
        ("BF16", 2, 16000)
    );
    let q4 = &l.candidates[1];
    assert_eq!(q4.size, 4000, "the LFS size, not the pointer's");
    assert_eq!(q4.mmproj.as_ref().unwrap().path, "mmproj-F16.gguf");
    assert_eq!(q4.mtp.as_ref().unwrap().path, "mtp-Q8_0.gguf");
    assert_eq!(q4.dflash.as_ref().unwrap().path, "dflash-Q4_K_M.gguf");
    assert!(q4.dspark.is_none());
    assert_eq!(q4.sidecar(Sidecar::Mtp), q4.mtp.as_ref());
}

#[test]
fn listing_default_follows_the_spec() {
    let c = canned_repo();
    let tagged = list_repo_with(&c, "https://hf.test/", &spec("o/r", Some("bf16")), None).unwrap();
    assert_eq!(tagged.default, 2);
    let file = RepoSpec {
        file: Some("Q-8B-Q8_0.gguf".into()),
        ..spec("o/r", None)
    };
    assert_eq!(
        list_repo_with(&c, "https://hf.test/", &file, None)
            .unwrap()
            .default,
        0
    );
    let missing = list_repo_with(&c, "https://hf.test/", &spec("o/r", Some("Q2_K")), None);
    assert!(matches!(missing, Err(HfError::NoMatch { .. })));
}

#[test]
fn listing_refuses_model_profile_and_empty_repos_and_maps_api_errors() {
    let s = spec("o/r", None);
    let model_profile = build_listing(
        "o/r",
        COMMIT,
        vec![f("preset.ini", 1), f("m-Q4_K_M.gguf", 1)],
        &s,
        "e/",
    );
    assert_eq!(
        model_profile,
        Err(HfError::ModelProfileRepo { repo: "o/r".into() })
    );
    let empty = build_listing(
        "o/r",
        COMMIT,
        vec![f("README.md", 1), f("mmproj-F16.gguf", 1)],
        &s,
        "e/",
    );
    assert_eq!(empty, Err(HfError::NoGguf { repo: "o/r".into() }));
    let gated = Canned(HashMap::from([(
        "https://hf.test/api/models/o/r/refs".to_string(),
        (403, "{\"error\":\"gated\"}".to_string()),
    )]));
    let tok = Token::new("hf_x").unwrap();
    assert_eq!(
        list_repo_with(&gated, "https://hf.test/", &s, Some(&tok)),
        Err(HfError::Gated {
            repo: "o/r".into(),
            had_token: true
        })
    );
}

#[test]
fn refs_pick_main_else_the_first_valid_branch() {
    let v: Value = serde_json::from_str(&format!(
        r#"{{"branches":[{{"name":"x","targetCommit":"bad"}},{{"name":"y","targetCommit":"{COMMIT}"}}]}}"#
    ))
    .unwrap();
    assert_eq!(commit_from_refs(&v).as_deref(), Some(COMMIT));
    assert_eq!(commit_from_refs(&serde_json::json!({"branches": []})), None);
}

// ── search ──

#[test]
fn input_is_a_spec_when_it_parses_else_a_query_unless_it_is_a_mistyped_spec() {
    assert_eq!(classify_input("   ").unwrap(), None);
    assert_eq!(
        classify_input(" org/repo:Q4_K_M ").unwrap(),
        Some(Input::Spec(spec("org/repo", Some("Q4_K_M"))))
    );
    assert_eq!(
        classify_input("https://huggingface.co/org/repo").unwrap(),
        Some(Input::Spec(spec("org/repo", None)))
    );
    assert_eq!(
        classify_input("qwen3   8b").unwrap(),
        Some(Input::Query("qwen3 8b".into()))
    );
    assert_eq!(
        classify_input("tinygemma3").unwrap(),
        Some(Input::Query("tinygemma3".into()))
    );
    // A slash with a space is words, not a repo id.
    assert_eq!(
        classify_input("unsloth/ qwen3").unwrap(),
        Some(Input::Query("unsloth/ qwen3".into()))
    );
    // Slash-carrying, no space, not a repository: the spec's own error.
    for bad in [
        "org/repo:",
        "a/b/c",
        "https://example.com/org/repo",
        "https://huggingface.co/org",
    ] {
        assert!(
            matches!(classify_input(bad), Err(HfError::InvalidSpec(_))),
            "{bad:?}"
        );
    }
    assert!(parse_query(&"x".repeat(201)).is_err());
    assert!(parse_query("a\u{7}b").is_err());
}

#[test]
fn search_goes_through_the_core_url_sorted_by_downloads_and_maps_errors() {
    let e = "https://hf.test/";
    let body = r#"[{"id":"o/r","downloads":5,"likes":2,"siblings":[{"rfilename":"m-Q8_0.gguf"}]}]"#;
    let canned = Canned(HashMap::from([(
        search_url(e, "qwen3", 30, SearchSort::Downloads),
        (200, body.to_string()),
    )]));
    let hits = search_with(&canned, e, " qwen3 ", 30, None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].repo, "o/r");
    assert_eq!(hits[0].quants, ["Q8_0"]);
    let odd = Canned(HashMap::from([(
        search_url(e, "zzz", 5, SearchSort::Downloads),
        (200, "{\"error\":\"x\"}".to_string()),
    )]));
    assert!(matches!(
        search_with(&odd, e, "zzz", 5, None),
        Err(HfError::Http { status: 200, .. })
    ));
}

#[test]
fn the_kind_label_reads_kind_and_parameters() {
    assert_eq!(
        kind_label(ModelKind::Unknown, Some(8_030_261_312)).as_deref(),
        Some("8.0B, dense/MoE unknown")
    );
    assert_eq!(
        kind_label(ModelKind::Moe, Some(30_532_122_624)).as_deref(),
        Some("MoE 30.5B")
    );
    assert_eq!(kind_label(ModelKind::Unknown, None), None);
}

#[test]
fn parameter_counts_read_short() {
    assert_eq!(format_params(30_532_122_624), "30.5B");
    assert_eq!(format_params(8_190_735_360), "8.2B");
    assert_eq!(format_params(235_093_634_560), "235B");
    assert_eq!(format_params(1_026_000_000_000), "1.0T");
    assert_eq!(format_params(596_049_920), "596M");
    assert_eq!(format_params(5_000), "5000");
    assert_eq!(kind_label(ModelKind::Moe, None).as_deref(), Some("MoE"));
    assert_eq!(kind_label(ModelKind::Dense, None).as_deref(), Some("dense"));
}

#[test]
fn search_errors_name_no_repository() {
    assert_eq!(
        search_error(401, "", true),
        HfError::TokenRejected {
            repo: strings::t("the-search")
        }
    );
    assert!(
        matches!(search_error(429, "", false), HfError::Network(m) if m.contains("rate limited"))
    );
    assert_eq!(
        search_error(400, "{\"error\":\"bad expand\"}", false),
        HfError::Http {
            status: 400,
            message: "bad expand".into()
        }
    );
    assert!(matches!(
        search_error(404, "", false),
        HfError::Http { status: 404, .. }
    ));
}

#[test]
fn download_counts_read_short() {
    assert_eq!(format_count(37), "37");
    assert_eq!(format_count(73_988), "74.0k");
    assert_eq!(format_count(644_587), "644.6k");
    assert_eq!(format_count(999_960), "1.0M");
    assert_eq!(format_count(1_251_077), "1.3M");
}

// ── the download, re-exported from `pai_core::hf_download` (CM2) ──

/// The download moved to `pai_core::hf_download` (ARCHITECTURE.md "An instance serves
/// only its own model profiles", decision 2); `pai-app` re-exports it, so `pai`'s paths
/// stay the same. Names only: a public item that stops being re-exported stops this
/// compiling.
#[test]
fn the_download_is_still_reachable_from_pai_app() {
    let _ = (STAGING_DIR, CHILD_STATE_PREFIX, has_partial, run_download);
    let _: Option<(
        DownloadJob,
        Placement,
        Role,
        Progress,
        Downloaded,
        DownloadHandle,
    )> = None;
}

#[test]
fn the_listing_drops_unsafe_tree_paths() {
    let tree = serde_json::json!([
        {"type": "file", "path": "../evil-Q4_K_M.gguf", "size": 1},
        {"type": "file", "path": "a\\b-Q8_0.gguf", "size": 1},
        {"type": "file", "path": "ok-Q4_K_M.gguf", "size": 1}
    ]);
    let files = files_from_tree(&tree);
    assert_eq!(
        files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["ok-Q4_K_M.gguf"]
    );
    let l = build_listing(
        "o/r",
        COMMIT,
        vec![f("/abs-Q8_0.gguf", 1), f("m-Q4_K_M.gguf", 1)],
        &spec("o/r", None),
        "e/",
    )
    .unwrap();
    assert_eq!(l.candidates.len(), 1);
    assert_eq!(l.candidates[0].primary().path, "m-Q4_K_M.gguf");
}

// ── derivation ──

fn info(template: Option<&str>, nextn: u32, moe: bool) -> gguf::ModelInfo {
    gguf::ModelInfo {
        arch: "qwen3".into(),
        size_label: String::new(),
        quant: "Q4_K_M".into(),
        is_moe: moe,
        expert_count: if moe { 128 } else { 0 },
        expert_used: if moe { 8 } else { 0 },
        expert_shared_count: 0,
        leading_dense_block_count: 0,
        moe_every_n_layers: 0,
        n_layer: 36,
        n_ctx_train: 262144,
        head_count: 32,
        head_count_kv: 8,
        n_embd: 4096,
        nextn_predict_layers: nextn,
        block_size: 0,
        chat_template: template.map(str::to_string),
        embd: None,
        sampling: gguf::Sampling {
            temp: Some(0.6),
            top_k: Some(20),
            top_p: Some(0.95),
            min_p: Some(0.0),
            penalty_repeat: None,
        },
    }
}

fn downloaded(mmproj: bool, draft: Option<Sidecar>) -> Downloaded {
    Downloaded {
        repo: "o/r".into(),
        project_url: "https://huggingface.co/o/r".into(),
        model: PathBuf::from("M/models/r/m-Q4_K_M.gguf"),
        mmproj: mmproj.then(|| PathBuf::from("M/mmprojs/r/m-mmproj-F16.gguf")),
        draft: draft.map(|s| (s, PathBuf::from("M/dflashs/r/dflash-Q4_K_M.gguf"))),
    }
}

#[test]
fn derived_model_profile_fills_paths_url_sampling_and_fit() {
    let d = downloaded(true, None);
    let p = derive_model_profile(
        "m-Q4_K_M".into(),
        &d,
        Some(&info(Some("{% if x %}{{ y }}{% endif %}"), 0, false)),
        None,
        None,
    );
    assert_eq!(p.model, d.model.to_string_lossy());
    assert_eq!(p.mmproj, d.mmproj.as_ref().unwrap().to_string_lossy());
    assert_eq!(p.project_url, "https://huggingface.co/o/r");
    assert_eq!(
        (p.temp, p.top_k, p.top_p, p.min_p, p.repeat_penalty),
        (Some(0.6), Some(20), Some(0.95), Some(0.0), None)
    );
    assert_eq!(p.jinja, Some(true));
    assert!(p.fit);
    assert!(crate::model_profiles::fit_allowed(
        p.ctx_size.is_none(),
        p.n_gpu_layers.is_none()
    ));
    assert_eq!(p.reasoning, "auto");
    assert_eq!(
        (p.model_draft.as_str(), p.spec_type.as_str()),
        ("", ""),
        "embedded-MTP-free and no drafter"
    );
    // Everything the derivation does not own is the New dialog's model profile.
    let base = ModelProfile {
        model: p.model.clone(),
        project_url: p.project_url.clone(),
        mmproj: p.mmproj.clone(),
        temp: p.temp,
        top_k: p.top_k,
        top_p: p.top_p,
        min_p: p.min_p,
        fit: true,
        ..ModelProfile::new_default("m-Q4_K_M".into(), String::new())
    };
    assert_eq!(p, base);
}

#[test]
fn derived_drafter_takes_the_header_verdict_over_the_prefix() {
    let d = downloaded(false, Some(Sidecar::Dflash));
    let m = info(None, 0, true);
    let header = derive_model_profile("x".into(), &d, Some(&m), Some("draft-dspark"), None);
    assert_eq!(header.spec_type, "draft-dspark");
    assert_eq!(header.model_draft, "M/dflashs/r/dflash-Q4_K_M.gguf");
    let silent = derive_model_profile("x".into(), &d, Some(&m), None, None);
    assert_eq!(silent.spec_type, "draft-dflash");
    // The prunes leave a drafter-backed model profile alone (they are idempotent here).
    let mut again = silent.clone();
    assert!(model_profiles::prune_inactive_draft_keys(&mut again, false).is_empty());
    assert!(!model_profiles::prune_inactive_moe_cache(&mut again, true));
    assert_eq!(again, silent);
}

#[test]
fn derived_jinja_and_the_unreadable_header() {
    let d = downloaded(false, None);
    let legacy = derive_model_profile(
        "x".into(),
        &d,
        Some(&info(Some("chatml"), 0, false)),
        None,
        None,
    );
    assert_eq!(legacy.jinja, Some(false));
    let none = derive_model_profile("x".into(), &d, Some(&info(None, 2, false)), None, None);
    assert_eq!(none.jinja, Some(true));
    assert_eq!(none.spec_type, "", "embedded MTP heads are not switched on");
    // No header: paths, URL and fit only.
    let blind = derive_model_profile("x".into(), &d, None, None, None);
    assert_eq!(
        (blind.temp, blind.top_k, blind.jinja),
        (None, None, Some(true))
    );
    assert!(blind.fit);
}

/// A small MoE on disk (4 blocks of 2 MiB attention and 16 MiB experts,
/// 4 MiB of KV at its 4096-token context, a 4 MiB output head) and a
/// pair of cards of 48 and 24 MiB usable: 80 MiB does not fit 72. With
/// `extras`, a 1 MiB mmproj and a 2 MiB drafter on disk too, and the
/// second card larger by exactly what they take (their compute
/// allowances included): neither fits the first card, so both land on the
/// second, pinned, and the model's cut stays the same.
fn placed_download(dir: &Path, extras: bool) -> (Downloaded, hf_fit::Budget) {
    use crate::hf_fit::tests::{gguf, write_sparse, W};
    let mut tensors = vec![("token_embd.weight".to_string(), 8 * MIB)];
    for b in 0..4 {
        tensors.push((format!("blk.{b}.attn_q.weight"), 2 * MIB));
        tensors.push((format!("blk.{b}.ffn_up_exps.weight"), 16 * MIB));
    }
    tensors.push(("output.weight".into(), 4 * MIB));
    let t: Vec<(&str, u64)> = tensors.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    let (h, size) = gguf(
        &[
            ("general.architecture", W::Str("qwen3moe")),
            ("qwen3moe.block_count", W::U32(4)),
            ("qwen3moe.context_length", W::U32(4096)),
            ("qwen3moe.embedding_length", W::U32(256)),
            ("qwen3moe.attention.head_count", W::U32(4)),
            ("qwen3moe.attention.head_count_kv", W::U32(1)),
            ("qwen3moe.attention.key_length", W::U32(64)),
            ("qwen3moe.attention.value_length", W::U32(64)),
        ],
        &t,
    );
    let model = dir.join("m-Q4_K_M.gguf");
    write_sparse(&model, &h, size);
    let mut d = downloaded(false, None);
    d.model = model;
    let mut room = 0;
    if extras {
        let mmproj = dir.join("mmproj-F16.gguf");
        std::fs::write(&mmproj, vec![0u8; MIB as usize]).unwrap();
        d.mmproj = Some(mmproj);
        let (h, size) = gguf(
            &[("general.architecture", W::Str("qwen3"))],
            &[("blk.0.attn_q.weight", 2 * MIB)],
        );
        let draft = dir.join("m-MTP-Q8_0.gguf");
        write_sparse(&draft, &h, size);
        d.draft = Some((Sidecar::Mtp, draft));
        room = (MIB + hf_fit::MMPROJ_COMPUTE + 2 * MIB + hf_fit::DRAFT_COMPUTE) / MIB;
    }
    let card = |id: &str, name: &str, usable_mib: u64| hf_fit::Gpu {
        id: id.into(),
        name: name.into(),
        total_mib: usable_mib + hf_fit::GPU_RESERVE / MIB,
    };
    let b = hf_fit::Budget {
        gpus: vec![
            card("ROCm1", "AMD Radeon AI PRO R9700", 48),
            card("CUDA0", "NVIDIA GeForce RTX 4070 SUPER", 24 + room),
        ],
        ram: Some(60 << 30),
        ram_total: Some(64 << 30),
    };
    (d, b)
}

const MIB: u64 = 1 << 20;

#[test]
fn a_download_is_placed_per_card_and_survives_the_ini_and_the_form() {
    let dir = tempfile::tempdir().unwrap();
    let (d, b) = placed_download(dir.path(), true);
    let p = model_profile_from_download(&d, &[], Some(&b));
    // Block 0's experts in RAM; blocks 0-2 on the R9700 (41 of 48 MiB),
    // block 3 and the output head on the 4070 (23 of 24 MiB).
    assert_eq!(
        (
            p.device.as_str(),
            p.tensor_split.as_str(),
            p.n_cpu_moe,
            p.n_gpu_layers,
            p.ctx_size
        ),
        ("ROCm1,CUDA0", "3,2", Some(1), None, Some(4096))
    );
    assert!(
        !p.fit,
        "the context is set, so the fit is off (model_profiles::fit_allowed)"
    );
    assert_eq!(
        p.device_draft, "CUDA0",
        "a separate drafter on the last card of the split"
    );
    // The encoder does not fit the first device (its default): moved to
    // the second, where the room was left for it.
    assert_eq!(
        (p.mmproj_device.as_str(), p.mmproj_offload),
        ("CUDA0", Some(true))
    );
    assert!(
        p.placement_note
            .starts_with("estimated at download for a 4k context"),
        "{}",
        p.placement_note
    );
    assert!(
        p.placement_note.contains("; counting the image encoder (0.5 GiB) on CUDA0 and the MTP drafter (0.8 GiB) on CUDA0;"),
        "{}",
        p.placement_note
    );
    model_profiles::validate_for_save(&p).unwrap();

    // Through the INI: the note is a comment, never a key, and reads back.
    let path = dir.path().join("models.ini");
    std::fs::write(&path, model_profiles::render_section(&p)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains(&format!("\r\n; placement = {}\r\n", p.placement_note)),
        "{text}"
    );
    assert!(
        text.contains("\r\nmmproj-device = CUDA0\r\n")
            && text.contains("\r\ndevice-draft = CUDA0\r\n"),
        "{text}"
    );
    let back = model_profiles::read_model_profiles(&path);
    assert_eq!(back, std::slice::from_ref(&p));
    // The rich fixture is this file's own; the INI round trip is the model
    // profile module's (`model_profiles_tests`).
}

#[test]
fn without_a_gpu_estimate_the_download_keeps_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let (d, b) = placed_download(dir.path(), false);
    let p = model_profile_from_download(&d, &[], None);
    assert_eq!(
        (
            p.device.as_str(),
            p.tensor_split.as_str(),
            p.n_cpu_moe,
            p.ctx_size
        ),
        ("", "", None, None)
    );
    assert!(p.fit && p.placement_note.is_empty());
    // One card that holds it all: nothing to write either.
    let big = hf_fit::Budget {
        gpus: vec![hf_fit::Gpu {
            id: "CUDA0".into(),
            name: "G".into(),
            total_mib: 4096,
        }],
        ..b
    };
    let one = model_profile_from_download(&d, &[], Some(&big));
    assert_eq!(one, p);
    // An unreadable file: no placement, no failure.
    let mut gone = d.clone();
    gone.model = dir.path().join("missing.gguf");
    assert!(model_profile_from_download(&gone, &[], Some(&big))
        .placement_note
        .is_empty());
}

// ── the fit of a local file (step 40): the verb's own call ──────────────────────

/// `pai model-profile fit <path>` derives the model profile through the same
/// call the download does, over a LOCAL `Downloaded`: the model path alone,
/// no repo, no mmproj, no draft. The placement it gets must be the one a
/// downloaded profile gets for the same file: same keys, same note. The
/// placement is derived at all is the positive control (a mutant that skips
/// it would make the equality vacuous); the values are pinned so the pin
/// cuts, not only matches.
#[test]
fn a_local_file_places_like_a_downloaded_profile() {
    let dir = tempfile::tempdir().unwrap();
    let (d, b) = placed_download(dir.path(), false);
    let local = Downloaded {
        repo: String::new(),
        project_url: String::new(),
        model: d.model.clone(),
        mmproj: None,
        draft: None,
    };
    let p = model_profile_from_download(&local, &[], Some(&b));
    // Block 0's experts in RAM; blocks 0-2 on the R9700, block 3 and the
    // output head on the 4070: the same split the download pin pins, without
    // the extras the download would have fetched.
    assert_eq!(
        (
            p.device.as_str(),
            p.tensor_split.as_str(),
            p.n_cpu_moe,
            p.n_gpu_layers,
            p.ctx_size
        ),
        ("ROCm1,CUDA0", "3,2", Some(1), None, Some(4096))
    );
    assert!(
        p.placement_note
            .starts_with("estimated at download for a 4k context"),
        "{}",
        p.placement_note
    );
    // The SAME placement a downloaded profile gets for the same file: every
    // placement field equal, the empty repo and URL of a local fit changing
    // none of them.
    let downloaded = model_profile_from_download(&d, &[], Some(&b));
    assert_eq!(
        (
            p.device.as_str(),
            p.tensor_split.as_str(),
            p.n_cpu_moe,
            p.n_gpu_layers,
            p.ctx_size,
            p.device_draft.as_str(),
            p.mmproj_device.as_str(),
            p.mmproj_offload,
            p.placement_note.as_str(),
        ),
        (
            downloaded.device.as_str(),
            downloaded.tensor_split.as_str(),
            downloaded.n_cpu_moe,
            downloaded.n_gpu_layers,
            downloaded.ctx_size,
            downloaded.device_draft.as_str(),
            downloaded.mmproj_device.as_str(),
            downloaded.mmproj_offload,
            downloaded.placement_note.as_str(),
        ),
        "the local fit's placement must be the download's, for the same file"
    );
}

/// Without a GPU estimate the fit leaves the placement out, as the download's
/// is: the profile still derives, every placement key at its default, the fit
/// left on to size context and placement at load.
#[test]
fn a_local_file_without_a_gpu_estimate_keeps_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let (d, _) = placed_download(dir.path(), false);
    let local = Downloaded {
        repo: String::new(),
        project_url: String::new(),
        model: d.model.clone(),
        mmproj: None,
        draft: None,
    };
    let p = model_profile_from_download(&local, &[], None);
    assert_eq!(
        (
            p.device.as_str(),
            p.tensor_split.as_str(),
            p.n_cpu_moe,
            p.n_gpu_layers,
            p.ctx_size
        ),
        ("", "", None, None, None)
    );
    assert!(p.fit && p.placement_note.is_empty());
}

#[test]
fn sidecar_names_round_trip_and_sizes_format() {
    for s in Sidecar::ALL {
        assert_eq!(Sidecar::parse(&s.label().to_ascii_lowercase()), Some(s));
    }
    assert_eq!(Sidecar::parse("eagle3"), None);
    assert_eq!(format_size(4000 * 1024 * 1024), "3.91 GiB");
    assert_eq!(format_size(600 * 1024 * 1024), "600.0 MiB");
}
