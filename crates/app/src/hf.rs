//! Create a model profile from a Hugging Face repository: find GGUF repositories by
//! name, list the GGUFs a repo offers, download one with llama.cpp's OWN
//! downloader, file it into the ModelsDir subfolders the model-file list
//! already scans, and derive the model profile's fields from the downloaded headers.
//!
//! ## The steps, and who calls them
//!
//! 0. `classify_input` + `search`: what the user typed is either a repository
//!    spec (step 1, straight to the listing) or a free-text query, which
//!    `search` sends to the HF model search and answers with `SearchHit`s, one
//!    per GGUF repository: `org/repo`, downloads, gated/private, and the quant
//!    tags and sidecars its file names show. Picking a hit is step 2 on its
//!    `org/repo`. See "The search" below.
//! 1. `parse_spec`: `org/repo`, `org/repo:QUANT`, or a `https://huggingface.co/`
//!    URL (a `/blob/<rev>/<file>` URL also names the file) into a `RepoSpec`.
//! 2. `list_repo`: the repo's file tree over the HF API (blocking, a few
//!    hundred ms), grouped into `Candidate`s, one per main-model GGUF with its
//!    shards, size and the sidecars llama.cpp would pair with it.
//! 3. `spawn_download` (or the blocking `run_download` it wraps): fetch the
//!    chosen files, reporting `Progress`, cancellable through the returned
//!    `DownloadHandle`, ending in `Downloaded` (the final paths) or an `HfError`
//!    whose `Display` is the status line.
//! 4. `model_profile_from_download` (impure: reads the headers) over `derive_model_profile`
//!    (pure): the `ModelProfile` to save.
//!
//! Everything slow runs on a `std::thread` (steps 0 and 2 by the caller,
//! step 3 by `spawn_download` itself), and its callbacks run on THAT thread:
//! a caller that shows progress marshals the posts itself. Nothing here knows
//! a UI toolkit. The caller is the CLI's `model-profile download` (`cli.rs`),
//! which asks `has_partial` whether to say "Resume download", reads
//! `Progress`'s per-file bytes as the download goes, and runs
//! `model_profile_from_download` when it ends.
//!
//! ## The search: one request, every row's file names included
//!
//! `GET /api/models?search=<query>&filter=gguf&sort=<field>&direction=-1
//! &limit=<n>&expand[]=downloads&expand[]=likes&expand[]=lastModified
//! &expand[]=gated&expand[]=private&expand[]=siblings&expand[]=gguf`
//! (`pai_core::hf::search_url`, with `SearchSort`; `search` here sorts by
//! downloads). Verified against
//! huggingface.co with curl (2026-10-27):
//! - `search` matches the words of the query against the repo id, org
//!   included, in any order: `qwen3 8b` finds `Qwen/Qwen3-8B-GGUF`, `unsloth
//!   qwen3 8b` finds `unsloth/Qwen3-8B-GGUF`; an `org/name` fragment matches too.
//! - `filter=gguf` keeps the repositories tagged with the GGUF library;
//!   `sort` (`downloads`, `likes` or `lastModified`) + `direction=-1` puts the
//!   most first; `limit`
//!   caps the rows (`SEARCH_LIMIT`). No match is `[]` with a 200.
//! - With `expand[]` the answer carries ONLY `_id`, `id` and the expanded
//!   fields, which keeps it small: `downloads` (the last 30 days, the number
//!   the model page shows), `likes`, `lastModified` (kept when RFC 3339),
//!   `gated` (`false`, or the string `"auto"` /
//!   `"manual"`), `private`, and `siblings`, the repo's FULL file list as
//!   `{"rfilename": "<path>"}` (no sizes). So the quantizations of every row
//!   come with the search itself: no request per row. Sizes need the tree,
//!   which is the listing's job once a row is picked.
//! - `gguf` is the header summary of the repo's GGUFs: `total` (the parameter
//!   count), `architecture`, `context_length`, `totalFileSize`, and the whole
//!   chat template (per row, so it sets the size of the answer). Only
//!   `total` and `architecture` are read, into the row's model marker
//!   (`model_kind`, `kind_label`: `MoE 30.5B`, `dense 8.2B`). The architecture
//!   alone does not always tell: Mixtral is `llama`, so an arch that serves
//!   both reads as "dense/MoE unknown" unless the repo name carries an MoE
//!   size pattern (`30B-A3B`, `8x7B`). A row without `gguf` shows no marker.
//! - Every `id` is held to `valid_repo_id` (the rule `parse_spec` enforces)
//!   before it becomes a row: the answer is the remote's data, and a row's id
//!   becomes a `RepoSpec`, a URL and a folder name. A hit that fails is dropped.
//! - The brackets are sent percent-encoded (`expand%5B%5D`): curl would
//!   otherwise read `[]` as its own URL glob. The API takes both spellings.
//! - A token is sent when there is one, so the account's private repos can
//!   match; an invalid token is ignored by this endpoint (200, public results).
//!
//! The quant tags shown per row (`quants_of`) come from the same mirror of
//! llama.cpp's file rules the listing uses (`split_info`, `is_model_file`):
//! one tag per main-model GGUF (a split counted once, `UD-Q4_K_XL` reading
//! `Q4_K_XL` as llama.cpp reads it), deduplicated, ordered by bit count.
//!
//! What counts as a spec and what as a query (`classify_input`): anything
//! `parse_spec` accepts is a spec, so `org/repo` never costs a search round
//! trip; text without a slash or with a space is a query; slash-carrying text
//! without a space that does NOT parse (`org/repo:`, `a/b/c`, a non-HF URL)
//! is a mistyped spec, reported with `parse_spec`'s error rather than searched.
//!
//! ## The listing, the spec, the transport: `pai_core::hf`
//!
//! `parse_spec`, `list_repo` with its mirror of llama.cpp's file rules, the
//! `Token`, the endpoint and the curl transport are core's, and core's module
//! header says how they work: the bff lists through the same code
//! (ARCHITECTURE.md, "Choosing the model file on the web"). This module
//! re-exports the names so the callers keep their `crate::hf::` paths. The
//! download through llama-server's router child, with its staging folder and
//! the placement into the ModelsDir subfolders, is core's too since CM2
//! (`pai_core::hf_download`, re-exported below). What stays `pai`'s own: the
//! search, the result formatting, the model profile section, and the
//! placement estimate (`hf_fit`), which asks the same `Fetch` seam for
//! the first MiBs of a candidate's GGUF (`Fetch::get_range`, sent with a
//! `range` and a `max-filesize` so a server that ignores the range is refused
//! instead of streaming a whole model into memory).

use crate::strings;
use std::path::Path;

#[cfg(test)]
use std::path::PathBuf;

use serde_json::Value;

use crate::gguf;
use crate::hf_fit;
use crate::model_profiles::{self, ModelProfile};

// ── The listing half: `pai_core::hf` ─────────────────────────────────────
//
// The repository spec, the listing, the token, the endpoint and the curl
// transport live in core, so the bff lists through the same code
// (ARCHITECTURE.md, "Choosing the model file on the web"). Re-exported here:
// the CLI, `hf_fit` and this module's tests keep their `crate::hf::` paths.
pub use pai_core::hf::{
    api_error, api_message, bits_of_tag, build_listing, commit_from_refs, curl_config,
    curl_config_with, curl_failure, curl_value, endpoint, endpoint_from, files_from_tree,
    find_best_model, find_best_sibling, is_model_file, list_repo, list_repo_with, parse_curl_bytes,
    parse_curl_output, parse_spec, quant_bits, redact, safe_repo_path, split_info, token_from,
    token_from_env, valid_repo_id, Candidate, Curl, Fetch, HfError, Listing, RepoFile, RepoSpec,
    Sidecar, SplitInfo, Token,
};
// The search half: rows, kinds, URL and query (core, so the bff searches the same way).
pub use pai_core::hf::{
    hits_from_search, model_kind, parse_query, percent_encode, quants_of, search_url, ModelKind,
    SearchHit, SearchSort,
};

// The download half: the router child, the staging folder, the placement into
// the ModelsDir subfolders (`pai_core::hf_download`, CM2). Re-exported so the
// CLI and this module's tests keep their `crate::hf::` paths.
pub use pai_core::hf_download::{
    has_partial, run_download, spawn_download, DownloadHandle, DownloadJob, Downloaded, Placement,
    Progress, Role, CHILD_EXIT_CMD, CHILD_STATE_PREFIX, STAGING_DIR,
};

// ── The search ───────────────────────────────────────────────────────────

/// How many repositories one search returns (the API's `limit`).
pub const SEARCH_LIMIT: usize = 30;

/// What the dialog's field (or the CLI's positional) holds once classified
/// (`classify_input`; the rule is in the module header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A repository: straight to `list_repo`.
    Spec(RepoSpec),
    /// Free text for `search`, trimmed, inner whitespace collapsed.
    Query(String),
}

/// Classify what the user typed. `Ok(None)` for an empty field; `Err` for a
/// mistyped spec (slash-carrying, no space, not a repository) or a query
/// `parse_query` refuses.
pub fn classify_input(text: &str) -> Result<Option<Input>, HfError> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match parse_spec(t) {
        Ok(spec) => Ok(Some(Input::Spec(spec))),
        Err(e) if t.contains('/') && !t.contains(char::is_whitespace) => Err(e),
        Err(_) => parse_query(t).map(|q| Some(Input::Query(q))),
    }
}

/// `30.5B` / `8.2B` / `596M` / `1.0T`: a parameter count for a search row.
pub fn format_params(n: u64) -> String {
    let f = n as f64;
    if f >= 1e12 {
        format!("{:.1}T", f / 1e12)
    } else if f >= 100e9 {
        format!("{:.0}B", f / 1e9)
    } else if f >= 1e9 {
        format!("{:.1}B", f / 1e9)
    } else if f >= 1e6 {
        format!("{:.0}M", f / 1e6)
    } else {
        n.to_string()
    }
}

/// The search row's model marker: `MoE 30.5B`, `dense 8.2B`, or for an
/// unknown kind the count alone with `dense/MoE unknown`; `None` when the
/// answer says nothing at all (no count, no kind).
pub fn kind_label(kind: ModelKind, params: Option<u64>) -> Option<String> {
    let p = params.map(format_params);
    match (kind, p) {
        (ModelKind::Moe, Some(p)) => Some(strings::fill("kind-moe-params", &[&p])),
        (ModelKind::Moe, None) => Some("MoE".into()),
        (ModelKind::Dense, Some(p)) => Some(strings::fill("kind-dense-params", &[&p])),
        (ModelKind::Dense, None) => Some(strings::t("modality-dense")),
        (ModelKind::Unknown, Some(p)) => Some(strings::fill("kind-unknown-params", &[&p])),
        (ModelKind::Unknown, None) => None,
    }
}

/// Search the GGUF repositories (blocking; run it off the UI thread).
pub fn search(query: &str, limit: usize, token: Option<&Token>) -> Result<Vec<SearchHit>, HfError> {
    search_with(&Curl, &endpoint(), query, limit, token)
}

fn search_with(
    fetch: &dyn Fetch,
    endpoint: &str,
    query: &str,
    limit: usize,
    token: Option<&Token>,
) -> Result<Vec<SearchHit>, HfError> {
    let query = parse_query(query)?;
    let url = search_url(endpoint, &query, limit, SearchSort::Downloads);
    let (status, body) = fetch.get(&url, token)?;
    if status != 200 {
        return Err(search_error(status, &body, token.is_some()));
    }
    let v: Value = serde_json::from_str(&body)
        .map_err(|e| HfError::Network(strings::fill("search-unreadable", &[&e])))?;
    hits_from_search(&v)
}

/// A search status other than 200. The search names no repository, so the
/// per-repo errors of `api_error` do not apply: a 401 with a token is the
/// token's fault, a 429 a rate limit, anything else the API's own message.
fn search_error(status: u16, body: &str, had_token: bool) -> HfError {
    match status {
        401 if had_token => HfError::TokenRejected {
            repo: strings::t("the-search"),
        },
        429 => HfError::Network(strings::t("hf-rate-limited")),
        _ => HfError::Http {
            status,
            message: api_message(body),
        },
    }
}

/// `644.6k` / `1.2M` / `37`: a download count for a search row.
pub fn format_count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_949 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

// ── The model profile ───────────────────────────────────────────────────────────

/// The model profile a download becomes (pure: the headers are the caller's to read,
/// `model_profile_from_download` does it). `model` is the model's header, `None` when
/// it could not be read (no ggml-base), in which case only the paths and the
/// URL are filled and every key the header would justify stays at its default.
/// `draft_header_spec` is `gguf::draft_spec_type` of the drafter.
///
/// What it sets, and why (everything else stays `ModelProfile::default()`, the New
/// dialog's model profile: a new model profile pins only what has a reason, README "A new
/// model profile leaves every tunable at default"):
///
/// | field | from | reason |
/// |---|---|---|
/// | `model` | the first shard's final path | what the model profile loads |
/// | `project_url` | the listing's model page | the web UI's Open link |
/// | `mmproj` | the mmproj's final path, when fetched | `llama-server -hf` would load it |
/// | `model_draft` + `spec_type` | the drafter's path; its HEADER's verdict, else the sidecar's prefix | the user asked for it; the header tells DSpark from DFlash, which a name cannot (`gguf::draft_spec_type`) |
/// | `temp`, `top_k`, `top_p`, `min_p`, `repeat_penalty` | `general.sampling.*` | llama-server already applies these from the file (`common_init_sampler_from_model`); written, they show in the form as the values in force instead of "default" |
/// | `jinja` | `off` for an embedded NON-Jinja template, else `on` | `--jinja` is upstream's default, and with it a legacy template string would be rendered as Jinja text; only the legacy route reads it |
/// | `fit` | `on` unless the placement sets the context | llama.cpp's own default, and the one setting that makes an untuned model profile load: context and GPU layers stay unset (`model_profiles::fit_allowed`), so without it the model's TRAINED context (often 128k-256k) and every layer would be allocated on whatever card this is |
/// | `device`, `tensor_split`, `n_cpu_moe`, `n_gpu_layers`, `ctx_size`, `device_draft`, `mmproj_device`, `mmproj_offload`, `placement_note` | `placement`: `hf_fit::placement` of the downloaded files' estimate on this machine, the mmproj and the drafter fetched counted (`local_extras`), `None` without a GPU estimate | the split per card, or the CPU part, the dialog showed for this quantization with these extras (the table in `hf_fit`'s header says which keys in which case); `fit` turns off with `ctx_size` set, as the form would make it, so the cut is not resized against the TOTAL memory (`common/fit.cpp`); the mmproj keys only with an mmproj, `device_draft` only with a drafter |
///
/// And what the header could justify but is left alone, on purpose:
/// - `reasoning` stays `auto` whatever the thinking verdict (`gguf` `Thinking`):
///   `auto` is the template's own default for a switchable one, `off` is inert
///   on one that thinks unconditionally, and on a template with no marker it
///   would only cost the parser on a model that thinks without one (MiMo-VL).
/// - Without a placement (no GPU estimate, a one-card machine the model fits,
///   or one it cannot be placed on at all): `ctx_size`, `n_gpu_layers`,
///   `n_cpu_moe`, `tensor_split` stay unset and the fit sizes context and
///   placement for the machine. `n_cpu_ffn` and `moe_cache_mib` are never
///   set: tuning levers, not estimates.
/// - Embedded MTP heads (`nextn_predict_layers`) do not switch `spec-type` on:
///   llama.cpp's default is no speculation, the MTP context costs VRAM, and
///   the user can pick it in one click.
/// - `image_min_tokens`: llama.cpp only WARNS (Qwen-VL grounding) and the bound
///   costs tokens on every image; a per-use choice.
/// - A separate drafter gets a `device_draft` pin only from a placement that
///   splits the model over several cards (the last one: an empty pin would
///   inherit the whole list, and a multi-device auto fit crashes separate MTP
///   heads, AGENTS.md "Draft placement needs a draft FILE"), or that keeps
///   the model alone on one card by counting the drafter on another. With
///   the model and the drafter on one card, the inherited single device is
///   already the pin; `n_gpu_layers_draft` stays unset, the CPU fallback
///   (`0`) would throw away the speedup the user asked for.
///
/// The result passes `prune_inactive_draft_keys` / `prune_inactive_moe_cache`
/// unchanged (they run here too, against the header, so a future field cannot
/// slip past them).
pub fn derive_model_profile(
    id: String,
    d: &Downloaded,
    model: Option<&gguf::ModelInfo>,
    draft_header_spec: Option<&str>,
    placement: Option<&hf_fit::Placement>,
) -> ModelProfile {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let mut p = ModelProfile::new_default(id, s(&d.model));
    p.project_url = d.project_url.clone();
    p.mmproj = d.mmproj.as_deref().map(s).unwrap_or_default();
    if let Some((kind, path)) = &d.draft {
        p.model_draft = s(path);
        p.spec_type = draft_header_spec.unwrap_or(kind.spec_type()).to_string();
    }
    if let Some(pl) = placement {
        p.device = pl.device.clone();
        p.tensor_split = pl.tensor_split.clone();
        p.n_cpu_moe = pl.n_cpu_moe;
        p.n_gpu_layers = pl.n_gpu_layers;
        p.ctx_size = pl.ctx_size;
        if d.draft.is_some() {
            p.device_draft = pl.device_draft.clone();
        }
        if d.mmproj.is_some() {
            p.mmproj_device = pl.mmproj_device.clone();
            if let Some(off) = pl.mmproj_offload {
                p.mmproj_offload = Some(off);
            }
        }
        p.placement_note = pl.note.clone();
    }
    p.fit = crate::model_profiles::fit_allowed(p.ctx_size.is_none(), p.n_gpu_layers.is_none());
    if let Some(m) = model {
        let sm = &m.sampling;
        p.temp = sm.temp;
        p.top_k = sm.top_k;
        p.top_p = sm.top_p;
        p.min_p = sm.min_p;
        p.repeat_penalty = sm.penalty_repeat;
        if m.chat_template_is_jinja() == Some(false) {
            p.jinja = Some(false);
        }
        model_profiles::prune_inactive_draft_keys(&mut p, m.nextn_predict_layers > 0);
        model_profiles::prune_inactive_moe_cache(&mut p, m.is_moe);
    }
    p
}

/// `derive_model_profile` over the downloaded files' own headers, with the id the
/// web UI's New model profile would give the file
/// (`model_profiles::new_model_profile_id`: the file
/// name, `model-profile` when it sanitizes to nothing, made unique ignoring case
/// against `existing_ids`; pass every listed model profile, the parked ones included).
/// `budget` is the machine the fit estimate or `--list` measured against
/// (`hf_fit::budget`), `None` without a GPU: the placement is then left out,
/// as it is when the downloaded header cannot be read.
pub fn model_profile_from_download(
    d: &Downloaded,
    existing_ids: &[String],
    budget: Option<&hf_fit::Budget>,
) -> ModelProfile {
    let id = model_profiles::new_model_profile_id(&d.model.to_string_lossy(), existing_ids);
    let info = gguf::read_model_info(&d.model);
    let spec = d.draft.as_ref().and_then(|(_, p)| gguf::draft_spec_type(p));
    let placement = budget.and_then(|b| {
        let shape = hf_fit::local_shape(&d.model).ok()?;
        hf_fit::placement(&hf_fit::estimate_with(&shape, b, &local_extras(d)), &shape)
    });
    derive_model_profile(id, d, info.as_ref(), spec, placement.as_ref())
}

/// The extras of a download as the estimate counts them (`hf_fit::Extras`):
/// the mmproj's size on disk, the drafter's own header (its size alone when
/// unreadable). A file that cannot be stat'ed counts nothing.
pub fn local_extras(d: &Downloaded) -> hf_fit::Extras {
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    hf_fit::Extras {
        mmproj: d.mmproj.as_deref().map_or(0, size),
        drafter: d.draft.as_ref().map(|(kind, path)| {
            let shape = hf_fit::local_draft_shape(path)
                .unwrap_or_else(|_| hf_fit::DraftShape::from_size(size(path)));
            (format!("{} drafter", kind.label()), shape)
        }),
    }
}

/// Save a derived model profile, first pinning server.ini's ModelsDir to the one the
/// files were placed under when it is unset. `model_profiles::save` would otherwise
/// seed it from the model path (`infer_models_dir`), and the per-repo folder
/// (`models\<org>\<repo>\`) makes that guess a folder below the real root, which
/// the pickers would then scan for a `models` subfolder that is not there. The
/// model profile is validated FIRST, so a model profile that cannot be saved changes nothing
/// in server.ini either. Touches `paths::`, so it has no unit test (README,
/// Tests); `derive_model_profile` is the tested part.
pub fn save_model_profile(p: &ModelProfile, models_dir: &Path) -> std::io::Result<()> {
    model_profiles::validate_for_save(p)?;
    let cfg = crate::server_cfg::load().unwrap_or_default();
    let kind = crate::server_control::backend().kind();
    if crate::server_cfg::seeds_models_dir(&cfg, kind, crate::server_control::Os::current()) {
        model_profiles::set_server_key("ModelsDir", &models_dir.to_string_lossy())?;
    }
    model_profiles::save(p)
}

/// Create the download's model profile `p` (the fit's placement filled in by
/// `model_profile_from_download`) through `CreateModelProfile`'s rules: the
/// write to `models.ini` carries the stay keys
/// (`pai_core::checks::MODEL_PROFILE_STAY_KEYS`) only, never a moved key
/// (`PLACEMENT_KEYS`). When `instance_profile` names one, the model is added
/// to it (`add_instance_profile_model`) and the fit's placement keys are
/// saved into the entry `[<profile>/<id>]` (`set_instance_profile_model`);
/// without it the placement is the caller's to print as advice. `models_dir`
/// is the folder the files landed in, for the ModelsDir seed that is not the
/// manager's: `Direct` (macOS) has no manager and no pool of the node, so the
/// per-user save is kept there, the profile's own keys and all.
/// `Ok(None)`: created, the entry saved or not asked for.
/// `Ok(Some(refusal))`: created, the entry refused, the caller says so.
/// `Err`: nothing created. The profile is created under its name; the manager
/// draws its id, and the entry names that id (V4b).
pub fn save_downloaded_profile(
    p: &ModelProfile,
    models_dir: &Path,
    instance_profile: Option<&str>,
) -> Result<Option<pai_core::client::ClientError>, pai_core::client::ClientError> {
    let files = crate::server_control::backend();
    // `Direct` (macOS) has no manager, no instance profile pool and no
    // `models.ini` of the node: the download keeps the per-user write there,
    // the profile's own keys and all.
    if files.kind() == crate::server_control::Kind::Direct {
        return save_model_profile(p, models_dir)
            .map(|()| None)
            .map_err(|e| pai_core::client::ClientError::Other(e.to_string()));
    }
    let (mut values, placement) = split_placement(files, p)?;
    // One source key: the repository the download names carries the file and
    // its provenance, so the file's own path rides in no create (the manager
    // refuses a source that names two).
    if values.iter().any(|(key, _)| key == "hf-repo") {
        values.retain(|(key, _)| key != "model");
    }
    let drawn = files.create_model_profile_named(&p.name, "", &values)?;
    let Some(entry) = instance_profile else {
        return Ok(None);
    };
    // The entry first empty, then whole: `SetInstanceProfileModel` saves the
    // entry it is given, so the placement of a fit that found nothing leaves
    // the entry with no key, and the model stays listed.
    let shadow = match files.add_instance_profile_model(entry, &drawn) {
        Ok((shadow, _)) => shadow,
        Err(e) => return Ok(Some(e)),
    };
    Ok(save_entry_placement(files, entry, &shadow, &placement).err())
}

/// `(key, value)` lines of a model profile section.
type Keys = Vec<(String, String)>;

/// The keys of `p`, as a save renders them, split the way the migration split
/// them: the stay keys first, the moved keys (an entry's placement) second.
pub fn split_placement(
    files: &crate::server_control::Backend,
    p: &ModelProfile,
) -> Result<(Keys, Keys), pai_core::client::ClientError> {
    let mut rendered = model_profiles::render_section(p);
    if files.record()?.is_some() {
        rendered = crate::server_control::neutral_spelling(&rendered);
    }
    Ok(pai_core::ini::section_keys(&rendered, &p.id)
        .into_iter()
        .partition(|(key, _)| !pai_core::checks::placement_key(key)))
}

/// Save `placement` whole into the entry `[<entry>/<shadow>]`; nothing to do
/// when the fit found none.
pub fn save_entry_placement(
    files: &crate::server_control::Backend,
    entry: &str,
    shadow: &str,
    placement: &[(String, String)],
) -> Result<(), pai_core::client::ClientError> {
    if placement.is_empty() {
        return Ok(());
    }
    let pool = files.instance_profile_pool(entry)?;
    files.set_instance_profile_model(entry, shadow, placement, &pool)?;
    Ok(())
}

/// `4.68 GiB` / `812.0 MiB`: a size for a candidate list or a progress line.
pub fn format_size(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= 1024.0 * MIB {
        format!("{:.2} GiB", b / (1024.0 * MIB))
    } else {
        format!("{:.1} MiB", b / MIB)
    }
}

#[cfg(test)]
#[path = "hf_tests.rs"]
mod tests;
