use super::*;
use crate::assign;
use crate::ini;

/// UR1 fixtures: a fixture install before the rekey. Names are section names
/// and file names; the ids `3f9a2c1e`, `b07d41aa`, `77c0ffee`, `a5b4c3d2`,
/// `0e1f2a3b` are what the map gives them.
fn models() -> String {
    [
        "[*]",
        "ctx-size = 4096",
        "",
        "[Alpha]",
        "model = /models/alpha.gguf",
        "ctx-size = 8192",
        "",
        "[beta]",
        "model = /models/beta.gguf",
        "",
    ]
    .join("\n")
}

fn profiles() -> String {
    [
        "[default]",
        "ServerProfile = default",
        "",
        "[default/Alpha]",
        "device = cuda0",
        "",
        "[default/beta]",
        "",
        "[lab]",
        "ServerProfile = lab",
        "",
        "[lab/beta]",
        "n-gpu-layers = 99",
        "",
    ]
    .join("\n")
}

fn instances() -> String {
    ["[default]", "InstanceProfile = default", "Port = 8581", ""].join("\n")
}

fn server_file() -> String {
    ["[Server]", "port = 9090", "model = /models/alpha.gguf", ""].join("\n")
}

fn rekey_map_text() -> String {
    [
        "[server]",
        "default = 3f9a2c1e",
        "",
        "[model]",
        "Alpha = b07d41aa",
        "beta = 77c0ffee",
        "",
        "[instance]",
        "default = a5b4c3d2",
        "lab = 0e1f2a3b",
        "",
    ]
    .join("\n")
}

/// `text`'s section ids, in the order the parse read them.
fn section_ids(text: &str) -> Vec<String> {
    ini::parse_sections(text)
        .into_iter()
        .map(|s| s.id)
        .collect()
}

/// A key pair of `Vec<(String, String)>` for readable contains asserts.
fn pair(key: &str, value: &str) -> (String, String) {
    (key.to_string(), value.to_string())
}

/// `ur1` criterion: the name keys of the amendment's table: `Name` in
/// `[Server]` for a server profile, `display-name` in the model's section,
/// `Name` in the instance profile's section, and the four name keys the render
/// leaves out (`display-name`, `Name`, `ServerProfile`, `InstanceProfile`).
#[test]
fn ur1_name_keys_are_the_amendment_table() {
    assert_eq!(
        name_key(Kind::Server),
        "Name",
        "the server profile's name key"
    );
    assert_eq!(
        name_key(Kind::Model),
        "display-name",
        "the model profile's name key"
    );
    assert_eq!(
        name_key(Kind::InstanceProfile),
        "Name",
        "the instance profile's name key"
    );
    let mut keys: Vec<&str> = NAME_KEYS.to_vec();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["InstanceProfile", "Name", "ServerProfile", "display-name"],
        "the render leaves exactly these keys out"
    );
}

/// `ur1` criterion: a model profile's name keeps today's model profile id rule
/// (`checks::model_profile_id`), because clients send that name.
#[test]
fn ur1_model_name_follows_the_model_profile_id_rule() {
    assert!(
        check_name(Kind::Model, "Strata-2_v1.2").is_ok(),
        "the rule's own charset is accepted"
    );
    for bad in ["strata 2", "a/b", "", "strata;2"] {
        let r = check_name(Kind::Model, bad).expect_err("the name is refused");
        assert_eq!(r.key, "invalid-model-profile-id", "the name {bad:?}");
    }
}

/// `ur1` criterion: a server and an instance profile name follow the label
/// text rule: 1 to 64 characters, no control character, no `;` or `#`.
#[test]
fn ur1_server_and_instance_names_follow_the_label_text_rule() {
    for kind in [Kind::Server, Kind::InstanceProfile] {
        assert!(check_name(kind, "Lab server").is_ok(), "a plain text");
        assert!(check_name(kind, &"a".repeat(64)).is_ok(), "64 characters");
        let r = check_name(kind, "").expect_err("an empty name is refused");
        assert_eq!(r.key, "profile-bad-name", "{kind:?} empty");
        let r = check_name(kind, &"a".repeat(65)).expect_err("65 characters are refused");
        assert_eq!(r.key, "profile-bad-name", "{kind:?} 65 chars");
        let r = check_name(kind, "Lab\nserver").expect_err("a control character is refused");
        assert_eq!(r.key, "profile-bad-name", "{kind:?} control char");
        for bad in ["Lab; server", "Lab #1"] {
            let r = check_name(kind, bad).expect_err("a marker is refused");
            assert_eq!(r.key, "comment-markers", "{kind:?} {bad:?}");
        }
    }
}

/// `ur1` criterion: names are unique per kind on the node, ignoring case.
#[test]
fn ur1_names_are_unique_ignoring_case() {
    let r = check_names_unique("Strata", ["strata"]).expect_err("a case-only clash is refused");
    assert_eq!(r.key, "profile-name-taken");
    let r = check_names_unique("Strata", ["Lab".to_string(), "STRATA".to_string()])
        .expect_err("a clash anywhere in the list is refused");
    assert_eq!(r.key, "profile-name-taken");
    assert!(
        check_names_unique("Strata", ["Lab"]).is_ok(),
        "an untaken name"
    );
    assert!(
        check_names_unique("Strata", Vec::<String>::new()).is_ok(),
        "no other name"
    );
}

/// `ur1` criterion: the render writes a model section's header as its
/// `display-name` value and leaves the key out; the section's own keys and the
/// entry's keys are kept, and no profile id reaches the rendered file
/// (the invariant: an engine never sees a profile id).
#[test]
fn ur1_render_writes_the_model_header_from_display_name() {
    let pool = [
        "[b07d41aa]",
        "display-name = Strata",
        "model = /models/strata.gguf",
        "ctx-size = 8192",
        "",
    ]
    .join("\n");
    let profiles = [
        "[lab]",
        "ServerProfile = 3f9a2c1e",
        "",
        "[lab/5c0ffee0]",
        "same-as = b07d41aa",
        "display-name = Strata",
        "device = cuda0",
        "",
    ]
    .join("\n");
    let out = assign::render_profile(&pool, &profiles, "lab");
    assert_eq!(
        section_ids(&out),
        ["Strata"],
        "the section header is the name, not the id: {out}"
    );
    assert!(
        !out.contains("display-name"),
        "the name key reaches the render: {out}"
    );
    assert!(
        !out.contains("b07d41aa"),
        "a profile id reaches the render: {out}"
    );
    assert!(
        out.contains("model = /models/strata.gguf"),
        "the section's keys are kept: {out}"
    );
    assert!(
        out.contains("device = cuda0"),
        "the entry's keys are appended: {out}"
    );
}

/// `ur1` guard: the pool's global `[*]` section is copied as it is, nothing
/// added, header untouched.
#[test]
fn ur1_render_copies_the_global_section_as_it_is() {
    let out = assign::render_profile(&models(), &profiles(), "default");
    assert!(
        out.contains("[*]\nctx-size = 4096\n"),
        "the pool's global section is copied verbatim: {out}"
    );
}

/// `ur1` criterion: the render leaves the name keys out of every kind's
/// rendered text: a server file's `Name`, the pool's `Name` and
/// `ServerProfile`, the record's `InstanceProfile`, a model's `display-name`,
/// in any letter case. A longer key that starts with a name key is kept, and
/// so is every comment.
#[test]
fn ur1_the_render_strips_the_name_keys_of_every_kind() {
    let text = [
        "; a rendered file",
        "[Server]",
        "name = lower",
        "Name = Lab server",
        "port = 9090",
        "Named = keeps",
        "",
        "[a5b4c3d2]",
        "ServerProfile = 3f9a2c1e",
        "display-name = Strata",
        "InstanceProfile = a5b4c3d2",
        "display-name-alt = keeps",
        "model = a.gguf",
        "",
    ]
    .join("\n");
    let expected = [
        "; a rendered file",
        "[Server]",
        "port = 9090",
        "Named = keeps",
        "",
        "[a5b4c3d2]",
        "display-name-alt = keeps",
        "model = a.gguf",
        "",
    ]
    .join("\n");
    assert_eq!(strip_name_keys(&text), expected);
}

/// `ur1` criterion: `rekey-map.ini` reads as one section per kind, each line
/// `old = <new id>`, in the file's order.
#[test]
fn ur1_map_parse_reads_one_section_per_kind() {
    let map = parse_rekey_map(&rekey_map_text());
    assert_eq!(map.server, [pair("default", "3f9a2c1e")]);
    assert_eq!(
        map.model,
        [pair("Alpha", "b07d41aa"), pair("beta", "77c0ffee")]
    );
    assert_eq!(
        map.instance,
        [pair("default", "a5b4c3d2"), pair("lab", "0e1f2a3b")]
    );
}

/// `ur1` criterion: applying the map to `models.ini` rekeys each model's
/// section header to its id and adds `display-name = old`; the `[*]` section
/// is left alone and every key is kept.
#[test]
fn ur1_map_apply_renames_models_sections_with_display_name() {
    let map = parse_rekey_map(&rekey_map_text());
    let after = apply_map_models(&models(), &map);
    assert_eq!(
        section_ids(&after),
        ["*", "b07d41aa", "77c0ffee"],
        "the model sections are rekeyed, the global section is left"
    );
    let keys = ini::section_keys(&after, "b07d41aa");
    assert!(
        keys.contains(&pair("display-name", "Alpha")),
        "the old name is written as display-name: {keys:?}"
    );
    assert!(
        keys.contains(&pair("model", "/models/alpha.gguf"))
            && keys.contains(&pair("ctx-size", "8192")),
        "the section's keys are kept: {keys:?}"
    );
    assert!(
        ini::section_keys(&after, "77c0ffee").contains(&pair("display-name", "beta")),
        "the second model's old name is written as display-name"
    );
}

/// `ur1` criterion: applying the map to `instance-profiles.ini` rekeys the
/// `[<p>]` headers, the `[<p>/<m>]` entry prefixes and halves, and the
/// `ServerProfile` values, and adds `Name = old` to each profile section.
#[test]
fn ur1_map_apply_renames_pool_headers_entries_and_server_profile() {
    let map = parse_rekey_map(&rekey_map_text());
    let after = apply_map_instance_profiles(&profiles(), &map);
    assert_eq!(
        section_ids(&after),
        [
            "a5b4c3d2",
            "a5b4c3d2/b07d41aa",
            "a5b4c3d2/77c0ffee",
            "0e1f2a3b",
            "0e1f2a3b/77c0ffee"
        ],
        "headers, entry prefixes and halves are rekeyed"
    );
    let keys = ini::section_keys(&after, "a5b4c3d2");
    assert!(
        keys.contains(&pair("ServerProfile", "3f9a2c1e")),
        "the ServerProfile value is mapped: {keys:?}"
    );
    assert!(
        keys.contains(&pair("Name", "default")),
        "the old name is written as Name: {keys:?}"
    );
    assert_eq!(
        ini::section_keys(&after, "a5b4c3d2/b07d41aa"),
        [pair("device", "cuda0")],
        "the entry keeps its keys"
    );
    let lab = ini::section_keys(&after, "0e1f2a3b");
    assert!(
        lab.contains(&pair("Name", "lab")),
        "the second profile's old name is written as Name: {lab:?}"
    );
    assert_eq!(
        ini::section_keys(&after, "0e1f2a3b/77c0ffee"),
        [pair("n-gpu-layers", "99")],
        "the second profile's entry keeps its keys"
    );
    assert!(
        ini::text::section_text(&after, "default").is_none(),
        "the old profile header is gone: {after}"
    );
}

/// `ur1` criterion: applying the map to `instances.ini` maps the
/// `InstanceProfile` values; every other key is kept.
#[test]
fn ur1_map_apply_maps_the_instance_profile_values() {
    let map = parse_rekey_map(&rekey_map_text());
    let after = apply_map_instances(&instances(), &map);
    assert_eq!(
        ini::section_keys(&after, "default"),
        [pair("InstanceProfile", "a5b4c3d2"), pair("Port", "8581")],
        "the InstanceProfile value is mapped, every other key kept"
    );
}

/// `ur1` criterion: applying the map to a `server@old.ini` writes the file's
/// text with `Name = old` in `[Server]`; every other key is kept.
#[test]
fn ur1_map_apply_names_the_server_file() {
    let after = apply_map_server_file(&server_file(), "default");
    let keys = ini::section_keys(&after, "Server");
    assert!(
        keys.contains(&pair("Name", "default")),
        "the old name is written as Name: {after}"
    );
    assert!(
        keys.contains(&pair("port", "9090")) && keys.contains(&pair("model", "/models/alpha.gguf")),
        "the server file's keys are kept: {after}"
    );
}

/// `ur1` criterion: every rewrite is idempotent: a second apply changes
/// nothing (the teeth: the first apply did change each file).
#[test]
fn ur1_map_second_apply_changes_nothing() {
    let map = parse_rekey_map(&rekey_map_text());
    let m1 = apply_map_models(&models(), &map);
    assert_ne!(m1, models(), "the apply rekeyed models.ini");
    assert_eq!(
        apply_map_models(&m1, &map),
        m1,
        "a second apply changes models.ini"
    );
    let p1 = apply_map_instance_profiles(&profiles(), &map);
    assert_ne!(p1, profiles(), "the apply rekeyed instance-profiles.ini");
    assert_eq!(
        apply_map_instance_profiles(&p1, &map),
        p1,
        "a second apply changes instance-profiles.ini"
    );
    let i1 = apply_map_instances(&instances(), &map);
    assert_ne!(
        i1,
        instances(),
        "the apply mapped the InstanceProfile value"
    );
    assert_eq!(
        apply_map_instances(&i1, &map),
        i1,
        "a second apply changes instances.ini"
    );
    let s1 = apply_map_server_file(&server_file(), "default");
    assert_ne!(s1, server_file(), "the apply wrote the server file's Name");
    assert_eq!(
        apply_map_server_file(&s1, "default"),
        s1,
        "a second apply changes the server file"
    );
}

/// `ur1` criterion: a new id is left alone: text already in the migrated shape
/// (headers and values at the map's ids, `display-name` and `Name` written)
/// comes back byte for byte, so a resumed apply changes nothing.
#[test]
fn ur1_map_apply_leaves_new_ids_alone() {
    let map = parse_rekey_map(&rekey_map_text());
    let migrated_models = "[b07d41aa]\ndisplay-name = Alpha\nmodel = a.gguf\n";
    assert_eq!(
        apply_map_models(migrated_models, &map),
        migrated_models,
        "a section already at its id is left alone, display-name value included"
    );
    let migrated_profiles =
        "[a5b4c3d2]\nServerProfile = 3f9a2c1e\nName = default\n\n[a5b4c3d2/b07d41aa]\ndevice = cuda0\n";
    assert_eq!(
        apply_map_instance_profiles(migrated_profiles, &map),
        migrated_profiles,
        "headers, entry halves and values already at ids are left alone"
    );
    let migrated_instances = "[default]\nInstanceProfile = a5b4c3d2\n";
    assert_eq!(
        apply_map_instances(migrated_instances, &map),
        migrated_instances,
        "an InstanceProfile value already at its id is left alone"
    );
    let migrated_server = "[Server]\nName = default\nport = 9090\n";
    assert_eq!(
        apply_map_server_file(migrated_server, "default"),
        migrated_server,
        "a server file with its Name is left alone"
    );
}

/// `ur1` criterion: a resumed apply never overwrites a migrated section's name:
/// a model section already at its id whose `display-name` the user changed
/// (to a name that is not the map's old name for that id) keeps it (UR1 review
/// gap 1: the apply wrote the old name even when the rename found nothing).
#[test]
fn ur1_map_apply_keeps_the_display_name_a_user_renamed() {
    let map = parse_rekey_map(&rekey_map_text());
    // `b07d41aa` maps from `Alpha`, so a first apply wrote `display-name =
    // Alpha`; here the user renamed it afterwards.
    let renamed = "[b07d41aa]\ndisplay-name = Strata-2\nmodel = a.gguf\n";
    assert_eq!(
        apply_map_models(renamed, &map),
        renamed,
        "a display-name the user renamed is not overwritten by the map's old name"
    );
}

/// `ur1` criterion: an entry header `[<p>/<m>]` maps each half on its own: a
/// half the map names is rewritten and the other stays as it is, so an entry is
/// never left behind whole (UR1 review gap 2).
#[test]
fn ur1_map_apply_maps_each_half_of_an_entry_header() {
    let map = parse_rekey_map(&rekey_map_text());
    let profiles = [
        "[lab]",
        "ServerProfile = lab",
        "",
        // The profile half maps (`lab`), the model half does not (`Strata`).
        "[lab/Strata]",
        "device = cuda0",
        "",
        // The model half maps (`Alpha`), the profile half does not (`home`).
        "[home/Alpha]",
        "n-gpu-layers = 99",
        "",
    ]
    .join("\n");
    let after = apply_map_instance_profiles(&profiles, &map);
    assert_eq!(
        section_ids(&after),
        ["0e1f2a3b", "0e1f2a3b/Strata", "home/b07d41aa"],
        "each mapped half is rewritten and the unmapped half is kept: {after}"
    );
    assert_eq!(
        ini::section_keys(&after, "0e1f2a3b/Strata"),
        [pair("device", "cuda0")],
        "the entry keeps its keys when only its profile half maps"
    );
    assert_eq!(
        ini::section_keys(&after, "home/b07d41aa"),
        [pair("n-gpu-layers", "99")],
        "the entry keeps its keys when only its model half maps"
    );
    assert!(
        ini::text::section_text(&after, "lab/Strata").is_none()
            && ini::text::section_text(&after, "home/Alpha").is_none(),
        "the entry's old headers are gone: {after}"
    );
}

/// `ur1` criterion: the map's old names match ignoring the letter case, as the
/// section lookups do: `ServerProfile = Default` maps by the entry for
/// `default` (UR1 review gap 3: the exact spelling matched only).
#[test]
fn ur1_map_apply_matches_mapped_names_ignoring_case() {
    let map = parse_rekey_map(&rekey_map_text());
    let migrated = "[a5b4c3d2]\nServerProfile = Default\nName = default\n";
    let after = apply_map_instance_profiles(migrated, &map);
    assert_eq!(
        ini::section_keys(&after, "a5b4c3d2"),
        [pair("ServerProfile", "3f9a2c1e"), pair("Name", "default")],
        "ServerProfile = Default maps by the entry for `default`: {after}"
    );
}

/// `ur1` Done when: applying the map to the fixture install gives renders with
/// the same served names and key sets as before, and the render of the
/// migrated install carries no profile id of the fixture.
#[test]
fn ur1_map_apply_render_keeps_served_names_and_key_sets() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = assign::render_profile(&models(), &profiles(), "default");
    let after = assign::render_profile(
        &apply_map_models(&models(), &map),
        &apply_map_instance_profiles(&profiles(), &map),
        "a5b4c3d2",
    );
    let sections = |text: &str| -> Vec<(String, Vec<(String, String)>)> {
        ini::parse_sections(text)
            .into_iter()
            .map(|s| {
                let mut keys: Vec<(String, String)> = s.keys.into_iter().collect();
                keys.sort();
                (s.id, keys)
            })
            .collect()
    };
    assert_eq!(
        sections(&after),
        sections(&before),
        "the render serves the same names and key sets"
    );
    for id in ["3f9a2c1e", "b07d41aa", "77c0ffee", "a5b4c3d2", "0e1f2a3b"] {
        assert!(
            !after.contains(id),
            "a profile id reaches the rendered file: {id}"
        );
    }
}

/// N1 criterion: `display_name` answers the trimmed value of the name key of
/// the kind: `Name` for a server profile.
#[test]
fn n1_display_name_is_the_trimmed_name_key() {
    let keys = vec![pair("Name", "  Lab server  ")];
    assert_eq!(
        display_name(&keys, Kind::Server, "3f9a2c1e"),
        "Lab server",
        "the name key's value, trimmed"
    );
}

/// N1 criterion: `display_name` falls back to the id when the name is absent,
/// empty or blank.
#[test]
fn n1_display_name_falls_back_to_the_id_when_no_name() {
    let id = "3f9a2c1e";
    assert_eq!(display_name(&[], Kind::Server, id), id, "no name key");
    assert_eq!(
        display_name(&[pair("Name", "")], Kind::Server, id),
        id,
        "an empty name"
    );
    assert_eq!(
        display_name(&[pair("Name", "   ")], Kind::Server, id),
        id,
        "a blank name"
    );
}

/// N6: a name holding a control character (U+001F, which the wire splits on,
/// or NUL, from a hand-edited file) is no name: `display_name` answers the id.
#[test]
fn n6_display_name_with_a_control_character_is_no_name() {
    let id = "3f9a2c1e";
    let cases = [
        ("U+001F inside", "Lab\u{1f}server"),
        ("NUL inside", "Lab\0server"),
        ("NUL alone", "\0"),
    ];
    let mut bad: Vec<String> = Vec::new();
    for (what, name) in cases {
        let got = display_name(&[pair("Name", name)], Kind::Server, id);
        if got != id {
            bad.push(format!("{what}: got {got:?}, want the id {id:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "N6: a name with a control character is no name:\n{}",
        bad.join("\n")
    );
}

/// N1 criterion: `display_name` reads only the name key of its kind: a model's
/// `display-name` is no server profile's name.
#[test]
fn n1_display_name_reads_the_key_of_its_kind_only() {
    let keys = vec![pair("display-name", "Strata")];
    assert_eq!(
        display_name(&keys, Kind::Model, "b07d41aa"),
        "Strata",
        "the model's own name key"
    );
    assert_eq!(
        display_name(&keys, Kind::Server, "3f9a2c1e"),
        "3f9a2c1e",
        "a model's key is no server name"
    );
}

/// N1 criterion: a model's name set before the map is kept. The apply must
/// not write the old name `Alpha` over `display-name`.
#[test]
fn n1_apply_models_keeps_a_name_set_before_the_map() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[Alpha]\nmodel = /models/alpha.gguf\ndisplay-name = Strata\n";
    let after = apply_map_models(before, &map);
    assert!(
        ini::section_keys(&after, "b07d41aa").contains(&pair("display-name", "Strata")),
        "the name set before the map is overwritten: {after}"
    );
}

/// N1 criterion: a profile's name set before the map is kept. The apply must
/// not write the old name `default` over `Name`.
#[test]
fn n1_apply_instance_profiles_keeps_a_name_set_before_the_map() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[default]\nServerProfile = default\nName = Home\n";
    let after = apply_map_instance_profiles(before, &map);
    assert!(
        ini::section_keys(&after, "a5b4c3d2").contains(&pair("Name", "Home")),
        "the name set before the map is overwritten: {after}"
    );
}

/// N1 guard: a profile already at its id keeps its name: the map names no id
/// that is already new, so the section is left alone.
#[test]
fn n1_apply_instance_profiles_keeps_a_name_on_a_section_at_its_id() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[a5b4c3d2]\nServerProfile = 3f9a2c1e\nName = Home\n";
    assert_eq!(
        apply_map_instance_profiles(before, &map),
        before,
        "a section already at its id is left alone, its name included"
    );
}

/// N1 criterion: a server file's name set before the map is kept. The apply
/// must not write the old name `default` over `Name`.
#[test]
fn n1_apply_server_file_keeps_a_name_already_set() {
    let before = "[Server]\nName = Home\nport = 9090\n";
    let after = apply_map_server_file(before, "default");
    assert!(
        ini::section_keys(&after, "Server").contains(&pair("Name", "Home")),
        "the name already set is overwritten: {after}"
    );
}

/// N1 guard: a second apply of `apply_map_models` changes no byte when a name
/// was set before the map (the first apply keeps it).
#[test]
fn n1_second_apply_models_keeps_a_name_set_before_the_map() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[Alpha]\nmodel = /models/alpha.gguf\ndisplay-name = Strata\n";
    let once = apply_map_models(before, &map);
    let second = apply_map_models(&once, &map);
    assert_eq!(second, once, "a second apply changes models.ini: {second}");
}

/// N1 guard: a second apply of `apply_map_instance_profiles` changes no byte
/// when a name was set before the map (the first apply keeps it).
#[test]
fn n1_second_apply_instance_profiles_keeps_a_name_set_before_the_map() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[default]\nServerProfile = default\nName = Home\n";
    let once = apply_map_instance_profiles(before, &map);
    let second = apply_map_instance_profiles(&once, &map);
    assert_eq!(
        second, once,
        "a second apply changes instance-profiles.ini: {second}"
    );
}

/// N1 guard: a second apply of `apply_map_server_file` changes no byte when a
/// name was set before the map (the first apply keeps it).
#[test]
fn n1_second_apply_server_file_keeps_a_name_set_before_the_map() {
    let before = "[Server]\nName = Home\nport = 9090\n";
    let once = apply_map_server_file(before, "default");
    let second = apply_map_server_file(&once, "default");
    assert_eq!(
        second, once,
        "a second apply changes the server file: {second}"
    );
}

/// N1 guard: a blank name is no name, so the apply writes the old name in its
/// place (`Name =` on a profile section).
#[test]
fn n1_apply_instance_profiles_replaces_a_blank_name() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[default]\nServerProfile = default\nName =\n";
    let after = apply_map_instance_profiles(before, &map);
    assert!(
        ini::section_keys(&after, "a5b4c3d2").contains(&pair("Name", "default")),
        "a blank name is not replaced by the old name: {after}"
    );
}

/// N1 guard: a model section already at its id with no `display-name` takes
/// the old name, as a section not yet at its id does.
#[test]
fn n1_apply_models_names_a_section_at_its_id_with_no_name() {
    let map = parse_rekey_map(&rekey_map_text());
    let before = "[b07d41aa]\nmodel = /models/alpha.gguf\n";
    let after = apply_map_models(before, &map);
    assert!(
        ini::section_keys(&after, "b07d41aa").contains(&pair("display-name", "Alpha")),
        "a section at its id with no name did not take the old name: {after}"
    );
}

/// Defect 19d (b): the manager's name-key pass on a models.ini write (`keep_names`,
/// run by `check_and_write` before the bytes go to disk) leaves every section's
/// bytes as the caller wrote them, the next section of an edited one included,
/// on a file the app writes: comments above headers, blank lines, CRLF.
#[test]
fn defect19d_b_keep_names_leaves_another_section_as_written() {
    let held = "; The presets llama-server is offered.\r\n\
[alpha]\r\n\
model = /models/a.gguf\r\n\
ctx-size = 4096 ; the context\r\n\
\r\n\
; url = https://example.org/qwen\r\n\
; placement = the GPUs of the instance profile\r\n\
[Qwen]\r\n\
model = /models/q.gguf\r\n\
temp = 0.7\r\n\
\r\n\
[mistral]\r\n\
model = /models/m.gguf\r\n";
    // The bff's text for a save of alpha: its ctx-size rewritten.
    let written = ini::text::set_key(held, "alpha", "ctx-size", "8192");
    let kept = keep_names(&written, held, Kind::Model);
    assert_eq!(
        kept, written,
        "keep_names changes nothing of a save of alpha"
    );
    assert_eq!(
        ini::text::section_text(&kept, "Qwen"),
        ini::text::section_text(held, "Qwen"),
        "Qwen's bytes are the ones the file held"
    );
}
