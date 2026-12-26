#[cfg(test)]
use super::*;
use pai_core::client::pipe::CLIENT_ACCESS;

// ── Start at boot: the service's start type ─────────────────────────
// Values from windows-sys (Microsoft's metadata), meanings from
// CreateServiceW / ChangeServiceConfigW's dwStartType
// (learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-changeserviceconfigw).

/// `SERVICE_AUTO_START` (2): started by the SCM during system startup.
/// `SERVICE_DEMAND_START` (3): started only when asked, the start type
/// a new instance's service is created with, so it starts disabled.
#[test]
fn the_start_at_boot_is_the_automatic_start_type_and_its_absence_manual() {
    assert_eq!(boot_start_type(true), 2, "SERVICE_AUTO_START");
    assert_eq!(boot_start_type(false), 3, "SERVICE_DEMAND_START");
    assert_eq!(boot_start_type(false), SERVICE_DEMAND_START);
    let spec = service_spec(Engine::LlamaCpp, "default", Path::new(EXE)).expect("a valid id");
    assert_eq!(spec.start_type, boot_start_type(false), "created disabled");
}

/// Only an automatic start starts the service at boot (a delayed one is
/// the same start type with a flag on the side); manual, disabled
/// (`SERVICE_DISABLED`, 4) and the drivers' boot and system starts (0,
/// 1) do not.
#[test]
fn only_the_automatic_start_type_reads_as_started_at_boot() {
    for (start_type, enabled) in [(2, true), (3, false), (4, false), (0, false), (1, false)] {
        assert_eq!(boot_enabled_of(start_type), enabled, "{start_type}");
    }
    for enabled in [true, false] {
        assert_eq!(boot_enabled_of(boot_start_type(enabled)), enabled);
    }
}

/// The Win32 side of the start at boot (scm.rs, compiled on Windows
/// only, so pinned on its text): it reads the start type with
/// `QueryServiceConfigW` and changes it through the two functions
/// above. The spec applied again at every manager start (`sync`'s
/// `reconfigure`) passes `SERVICE_NO_CHANGE` as the start type, so it
/// never undoes the user's choice; only `CreateServiceW` takes the
/// spec's (manual) start type.
#[test]
fn the_scm_backend_reads_and_changes_the_start_type_and_sync_keeps_it() {
    let scm = include_str!("windows/scm.rs");
    for want in [
        "QueryServiceConfigW",
        "boot_start_type(",
        "boot_enabled_of(",
    ] {
        assert!(scm.contains(want), "scm.rs does not use {want}");
    }
    let start = scm
        .find("fn reconfigure(")
        .expect("scm.rs keeps `reconfigure`");
    let body = &scm[start..];
    let body = &body[..body.find("\n}\n").expect("the end of reconfigure")];
    assert!(body.contains("SERVICE_NO_CHANGE"), "{body}");
    assert!(!body.contains("spec.start_type"), "{body}");
}

/// An update of the framework deletes the instance services and its new
/// manager creates them again: the start at boot comes back, once.
#[test]
fn the_start_at_boot_is_remembered_until_its_service_is_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("instances.boot");
    remember_boot(&record, &a_and_b(), |_, _| Ok(true)).expect("remember");
    // A second removal finds no service.
    remember_boot(&record, &[], |_, _| Ok(true)).expect("nothing to add");
    assert!(boot_remembered(&record, "llama.cpp_a"));
    assert!(boot_remembered(&record, "strata_b"));
    assert!(!boot_remembered(&record, "llama.cpp_other"));

    forget_boot(&record, "llama.cpp_a").expect("forget");
    assert!(!boot_remembered(&record, "llama.cpp_a"));
    assert!(boot_remembered(&record, "strata_b"), "the others stay");
    forget_boot(&record, "strata_b").expect("forget");
    assert!(!record.exists(), "an empty record goes");
    forget_boot(&record, "strata_b").expect("no record, nothing to forget");
}

fn a_and_b() -> [(Engine, String); 2] {
    [(Engine::LlamaCpp, "a".into()), (Engine::Strata, "b".into())]
}

/// A service that does not answer costs no other its record. Whether the
/// failure is told is not pinned here.
#[test]
fn od4_a_service_that_does_not_answer_is_skipped_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("instances.boot");
    let _ = remember_boot(&record, &a_and_b(), |engine, _| match engine {
        Engine::LlamaCpp => Err(ServiceError("no answer".into())),
        Engine::Strata => Ok(true),
    });
    assert!(boot_remembered(&record, "strata_b"), "the other is lost");
    assert!(!boot_remembered(&record, "llama.cpp_a"));
}

#[test]
fn od4_a_service_that_does_not_answer_keeps_its_record() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("instances.boot");
    remember_boot(&record, &a_and_b(), |_, _| Ok(true)).expect("remember");
    let _ = remember_boot(&record, &a_and_b(), |engine, _| match engine {
        Engine::LlamaCpp => Err(ServiceError("no answer".into())),
        Engine::Strata => Ok(false),
    });
    assert!(boot_remembered(&record, "llama.cpp_a"), "lost");
    assert!(!boot_remembered(&record, "strata_b"), "nothing was written");
}

/// The record of an earlier removal does not outlive the user's change.
#[test]
fn od4_a_service_no_longer_automatic_leaves_the_record() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("instances.boot");
    remember_boot(&record, &a_and_b(), |_, _| Ok(true)).expect("remember");
    let strata_alone = |engine, _: &str| Ok(engine == Engine::Strata);
    remember_boot(&record, &a_and_b(), strata_alone).expect("remember");
    assert!(!boot_remembered(&record, "llama.cpp_a"), "a stale record");
    assert!(boot_remembered(&record, "strata_b"));
}

/// The SCM's half, which only an elevated run on Windows drives: the removal
/// records before it deletes, and the one place that creates a service asks.
#[test]
fn the_removal_records_the_start_at_boot_and_the_creation_asks_for_it() {
    let role = include_str!("../manager.rs");
    let arm = &role[role
        .find("ManagerCommand::UninstallServices => {")
        .expect("the arm")..];
    let remember = arm.find("remember_boot()").expect("the removal records");
    let delete = arm.find(".sync(engine, &[])").expect("the removal deletes");
    assert!(remember < delete, "recorded after the deletion");

    let scm = include_str!("windows/scm.rs");
    let create = &scm[scm.find("\nfn create(").expect("scm.rs keeps `create`")..];
    let create = &create[..create.find("\n}\n").expect("the end of create")];
    assert!(create.contains("boot_remembered("), "{create}");
    assert!(create.contains("forget_boot("), "{create}");
}

// ── The pipe's security descriptor ──────────────────────────────────

/// One ACE of an SDDL DACL: (type, flags, rights, trustee).
fn aces(sddl: &str) -> Vec<(String, String, String, String)> {
    let dacl = sddl
        .strip_prefix("O:SY")
        .unwrap_or(sddl)
        .strip_prefix("D:")
        .unwrap_or_else(|| panic!("{sddl:?}"));
    let body = dacl.trim_start_matches(|c: char| c.is_ascii_uppercase());
    assert!(body.starts_with('(') && body.ends_with(')'), "{sddl:?}");
    body[1..body.len() - 1]
        .split(")(")
        .map(|ace| {
            let f: Vec<&str> = ace.split(';').collect();
            assert_eq!(f.len(), 6, "ace {ace:?}");
            assert_eq!((f[3], f[4]), ("", ""), "no object GUIDs: {ace:?}");
            (f[0].into(), f[1].into(), f[2].into(), f[5].into())
        })
        .collect()
}

/// The owner is named, so no default decides it: the client takes a pipe of
/// LocalSystem's only (`pai_core::client::pipe::check_pipe_owner`). The
/// whole of the grants, the bff's and the gateway's last.
#[test]
fn gw8d_the_pipe_sddl_names_local_system_as_owner() {
    assert_eq!(
        PIPE_SDDL.strip_prefix("O:SY"),
        Some(
            "D:P(D;;GA;;;NU)(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x12008b;;;IU)\
             (A;;0x12008b;;;S-1-5-80-4088784262-1422927641-1363593751-33154763-2531830098)\
             (A;;0x12008b;;;S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194)"
        )
    );
    assert!(pipe_sddl(Some(AUTOMATION)).starts_with("O:SYD:P("));
}

#[test]
fn the_pipe_denies_network_logons_first() {
    let aces = aces(PIPE_SDDL);
    assert_eq!(
        aces.first(),
        Some(&("D".into(), "".into(), "GA".into(), "NU".into())),
        "{PIPE_SDDL:?}"
    );
}

#[test]
fn the_pipe_gives_system_and_administrators_full_access() {
    let aces = aces(PIPE_SDDL);
    for who in ["SY", "BA"] {
        assert!(
            aces.contains(&("A".into(), "".into(), "GA".into(), who.into())),
            "{who}: {PIPE_SDDL:?}"
        );
    }
}

/// Interactive users read and write data and nothing else: the rights
/// pai-core's client asks for, without `FILE_CREATE_PIPE_INSTANCE`
/// (0x4, which `FILE_GENERIC_WRITE` and `GW` include), so no user can
/// create an instance of the manager's pipe.
#[test]
fn interactive_users_get_exactly_the_client_s_rights() {
    let aces = aces(PIPE_SDDL);
    let iu: Vec<_> = aces.iter().filter(|a| a.3 == "IU").collect();
    assert_eq!(iu.len(), 1, "{PIPE_SDDL:?}");
    let (kind, flags, rights, _) = iu[0];
    assert_eq!((kind.as_str(), flags.as_str()), ("A", ""));
    let mask = u32::from_str_radix(rights.trim_start_matches("0x"), 16)
        .unwrap_or_else(|_| panic!("rights as hex: {rights:?}"));
    assert_eq!(mask, CLIENT_ACCESS);
    assert_eq!(mask & 0x4, 0, "FILE_CREATE_PIPE_INSTANCE: {rights}");
}

#[test]
fn nobody_else_is_on_the_pipe() {
    let trustees: Vec<String> = aces(PIPE_SDDL).into_iter().map(|a| a.3).collect();
    let bff = service_sid(BFF_SERVICE);
    let gateway = service_sid("private-ai-gateway");
    assert_eq!(
        trustees,
        ["NU", "SY", "BA", "IU", bff.as_str(), gateway.as_str()],
        "{PIPE_SDDL:?}"
    );
}

/// GW8d: the gateway's virtual account is not interactive either: it gets the
/// client's rights by its SID, as the bff does.
#[test]
fn gw8d_the_gateway_s_account_gets_exactly_the_client_s_rights() {
    let ace = format!(
        "(A;;{CLIENT_ACCESS:#x};;;{})",
        service_sid("private-ai-gateway")
    );
    assert_eq!(PIPE_SDDL.matches(&ace).count(), 1, "{PIPE_SDDL:?}");
}

/// The bff's Windows service, as the MSI installs it and `pai-bff
/// service` registers its control handler under.
const BFF_SERVICE: &str = "private-ai-bff";

/// The SID of service `name`, as Windows derives it ([MS-LSAT] 3.1.1.1.2,
/// "Configurable Translation Database and Corresponding View"): the name
/// upper-cased in UTF-16, its SHA-1 read as five unsigned 32-bit
/// integers, `S-1-5-80-h0-h1-h2-h3-h4`. A virtual account
/// `NT SERVICE\<name>` has it as its user SID.
fn service_sid(name: &str) -> String {
    use sha1::{Digest, Sha1};
    let utf16: Vec<u8> = name
        .to_uppercase()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let hash = Sha1::digest(&utf16);
    let words: Vec<String> = hash
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]).to_string())
        .collect();
    format!("S-1-5-80-{}", words.join("-"))
}

/// The helper against known SIDs: the example in [MS-LSAT] 3.1.1.1.2
/// (ALG) and `NT SERVICE\TrustedInstaller`, whose SID owns the system's
/// files; the case of the name does not matter.
#[test]
fn the_service_sid_rule_gives_the_documented_sids() {
    assert_eq!(
        service_sid("ALG"),
        "S-1-5-80-2387347252-3645287876-2469496166-3824418187-3586569773"
    );
    assert_eq!(
        service_sid("TrustedInstaller"),
        "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
    );
    assert_eq!(service_sid("alg"), service_sid("ALG"));
}

/// OW3: the observer's pipe is the observer's, and the bff's to read: no
/// administrator's, no interactive user's.
#[test]
fn ow3_the_observer_s_pipe_lets_the_bff_alone_in() {
    let observer = service_sid("private-ai-observer");
    let bff = service_sid(BFF_SERVICE);
    assert_eq!(
        OBSERVER_PIPE_SDDL,
        format!("O:{observer}D:P(D;;GA;;;NU)(A;;GA;;;{observer})(A;;{CLIENT_ACCESS:#x};;;{bff})")
    );
}

/// The bff runs as the virtual account `NT SERVICE\private-ai-bff`,
/// which is not interactive: the pipe gives its SID (the service SID,
/// fixed by the service's name, so a constant in the descriptor) the
/// client's rights and nothing more, so it can connect and ask the calls
/// that need no authorization.
#[test]
fn the_bff_s_account_gets_exactly_the_client_s_rights() {
    let bff = service_sid(BFF_SERVICE);
    let aces = aces(PIPE_SDDL);
    let mine: Vec<_> = aces.iter().filter(|a| a.3 == bff).collect();
    assert_eq!(mine.len(), 1, "one ACE for {bff}: {PIPE_SDDL:?}");
    let (kind, flags, rights, _) = mine[0];
    assert_eq!((kind.as_str(), flags.as_str()), ("A", ""));
    let mask = u32::from_str_radix(rights.trim_start_matches("0x"), 16)
        .unwrap_or_else(|_| panic!("rights as hex: {rights:?}"));
    assert_eq!(mask, CLIENT_ACCESS);
    assert_eq!(mask & 0x4, 0, "FILE_CREATE_PIPE_INSTANCE: {rights}");
}

/// Connecting is all the bff gets: its token (the service SID as user,
/// SERVICE and ALL SERVICES, no INTERACTIVE, no Administrators) may
/// neither control nor configure, so through the pipe it reads the
/// instances and their states only.
#[test]
fn the_bff_s_token_may_neither_control_nor_configure() {
    let bff = service_sid(BFF_SERVICE);
    let mut groups = common();
    groups.push(group("S-1-5-6", 0x7)); // SERVICE
    groups.push(group("S-1-5-80-0", 0x7)); // NT SERVICE\ALL SERVICES
    let facts = TokenFacts::from_groups(&bff, &groups, Some(PAI));
    assert_eq!(
        facts,
        TokenFacts {
            sid: bff.clone(),
            interactive: false,
            admin_member: false,
            pai_member: false,
            automation_member: false,
        }
    );
    for action in [Action::Control, Action::Configure] {
        assert!(!allowed(&facts, action), "{action:?}");
        let authorized =
            TokenAuthority::with_caller(facts.clone(), |c| TokenAuthority.is_authorized(c, action));
        assert!(!authorized, "{action:?} through the authority");
    }
}

/// The bff's token as the pipe sees it: its service SID, SERVICE and
/// ALL SERVICES, no INTERACTIVE, no Administrators.
fn bff_facts() -> TokenFacts {
    let mut groups = common();
    groups.push(group("S-1-5-6", 0x7));
    groups.push(group("S-1-5-80-0", 0x7));
    TokenFacts::from_groups(&service_sid(BFF_SERVICE), &groups, Some(PAI))
}

/// The connection of `NT SERVICE\private-ai-bff` is the bff, by its
/// service SID, the only caller `Authenticate` answers.
#[test]
fn the_bff_s_connection_is_the_bff() {
    let is_bff = TokenAuthority::with_caller(bff_facts(), |c| TokenAuthority.is_bff(c));
    assert!(is_bff);
}

/// Any other connection is not: a user, an administrator, SYSTEM, another
/// service's account; nor a caller other than the connection's (the
/// bff's SID named by another connection), nor any caller outside a
/// connection or on another thread.
#[test]
fn no_other_connection_is_the_bff() {
    let bff = Caller(service_sid(BFF_SERVICE));
    for f in [
        facts(true, false, false),
        facts(true, true, false),
        TokenFacts::from_groups("S-1-5-18", &common(), Some(PAI)),
        TokenFacts::from_groups(&service_sid("private-ai-manager"), &common(), Some(PAI)),
        TokenFacts::from_groups(&service_sid("llama.cpp_default"), &common(), Some(PAI)),
    ] {
        let sid = f.sid.clone();
        let (own, forged) = TokenAuthority::with_caller(f, |c| {
            (TokenAuthority.is_bff(c), TokenAuthority.is_bff(&bff))
        });
        assert!(!own, "{sid} taken for the bff");
        assert!(!forged, "{sid}'s connection naming the bff's SID");
    }
    assert!(!TokenAuthority.is_bff(&bff), "outside any connection");
    TokenAuthority::with_caller(bff_facts(), |caller| {
        let caller = caller.clone();
        let seen = std::thread::spawn(move || TokenAuthority.is_bff(&caller))
            .join()
            .expect("thread");
        assert!(!seen, "another thread has no connection");
        assert!(!TokenAuthority.is_bff(&Caller(String::new())));
    });
}

#[test]
fn the_pipe_is_a_local_byte_stream() {
    const PIPE_TYPE_MESSAGE: u32 = 0x4;
    const PIPE_READMODE_MESSAGE: u32 = 0x2;
    const PIPE_NOWAIT: u32 = 0x1;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x8;
    assert_eq!(PIPE_MODE, PIPE_REJECT_REMOTE_CLIENTS, "{PIPE_MODE:#x}");
    assert_eq!(
        PIPE_MODE & (PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_NOWAIT),
        0
    );
}

// ── Who may do what ──────────────────────────────────────────────────

const USER: &str = "S-1-5-21-1004336348-1177238915-682003330-1001";

fn group(sid: &str, attributes: u32) -> TokenGroup {
    TokenGroup {
        sid: sid.into(),
        attributes,
    }
}

/// Groups as a real token holds them: Everyone, Users, Authenticated
/// Users, the logon SID, Local (attributes 0x7: mandatory, enabled by
/// default, enabled).
fn common() -> Vec<TokenGroup> {
    vec![
        group("S-1-1-0", 0x7),
        group("S-1-5-32-545", 0x7),
        group("S-1-5-11", 0x7),
        group("S-1-5-5-0-389150", 0xC000_0007),
        group("S-1-2-0", 0x7),
    ]
}

fn facts(interactive: bool, admin_member: bool, pai_member: bool) -> TokenFacts {
    TokenFacts {
        sid: USER.into(),
        interactive,
        admin_member,
        pai_member,
        automation_member: false,
    }
}

#[test]
fn the_well_known_sids() {
    assert_eq!(SID_ADMINISTRATORS, "S-1-5-32-544");
    assert_eq!(SID_INTERACTIVE, "S-1-5-4");
}

#[test]
fn a_token_with_no_groups_is_nobody() {
    assert_eq!(
        TokenFacts::from_groups(USER, &[], Some(PAI)),
        facts(false, false, false)
    );
    assert_eq!(
        TokenFacts::from_groups(USER, &common(), Some(PAI)),
        facts(false, false, false)
    );
}

#[test]
fn a_network_logon_is_not_interactive() {
    let mut groups = common();
    groups.push(group("S-1-5-2", 0x7));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(false, false, false)
    );
}

#[test]
fn a_standard_user_at_the_console_is_interactive() {
    let mut groups = common();
    groups.push(group(SID_INTERACTIVE, 0x7));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(true, false, false)
    );
}

/// A deny-only INTERACTIVE (a restricted token) grants nothing.
#[test]
fn a_deny_only_interactive_group_does_not_count() {
    let mut groups = common();
    groups.push(group(SID_INTERACTIVE, SE_GROUP_USE_FOR_DENY_ONLY));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(false, false, false)
    );
}

/// The owner of a personal PC, not elevated: UAC's filtered token holds
/// Administrators deny-only (0x10); still a member.
#[test]
fn a_filtered_admin_token_is_an_admin_member() {
    let mut groups = common();
    groups.push(group(SID_INTERACTIVE, 0x7));
    groups.push(group(SID_ADMINISTRATORS, SE_GROUP_USE_FOR_DENY_ONLY));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(true, true, false)
    );
}

/// Elevated: Administrators enabled and owner (0xF).
#[test]
fn an_elevated_admin_token_is_an_admin_member() {
    let mut groups = common();
    groups.push(group(SID_ADMINISTRATORS, 0xF));
    groups.push(group(SID_INTERACTIVE, 0x7));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(true, true, false)
    );
}

/// The SID string is compared whole: a domain group whose SID merely
/// starts like the alias is not it.
#[test]
fn a_look_alike_sid_is_not_administrators() {
    let mut groups = common();
    groups.push(group("S-1-5-32-5440", 0x7));
    groups.push(group("S-1-5-41", 0x7));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(false, false, false)
    );
}

#[test]
fn the_user_sid_is_kept() {
    assert_eq!(
        TokenFacts::from_groups("S-1-5-18", &[], Some(PAI)).sid,
        "S-1-5-18"
    );
}

/// The SID of a local group `pai` as `LookupAccountNameW` gives it: the
/// machine's domain SID and a RID of its own (1000 and up).
const PAI: &str = "S-1-5-21-1004336348-1177238915-682003330-1009";

/// The computer name `GetComputerNameW` answers for the fixture machine.
const COMPUTER: &str = "WORKSTATION-7";

#[test]
fn the_account_use_values_are_the_windows_ones() {
    assert_eq!(SID_TYPE_USER, 1);
    assert_eq!(SID_TYPE_GROUP, 2);
    assert_eq!(SID_TYPE_DOMAIN, 3);
    assert_eq!(SID_TYPE_ALIAS, 4);
    assert_eq!(SID_TYPE_WELL_KNOWN_GROUP, 5);
    assert_eq!(SID_TYPE_DELETED_ACCOUNT, 6);
    assert_eq!(SID_TYPE_INVALID, 7);
    assert_eq!(SID_TYPE_UNKNOWN, 8);
    assert_eq!(SID_TYPE_COMPUTER, 9);
    assert_eq!(SID_TYPE_LABEL, 10);
    assert_eq!(SID_TYPE_LOGON_SESSION, 11);
}

/// The looked-up SID is this machine's `pai` only when the account is a
/// local group (an alias) of this computer: everything the name search
/// finds beyond the local computer (its order: local, primary domain,
/// trusted domains) is refused.
#[test]
fn the_pai_sid_is_accepted_only_for_a_local_alias_of_this_computer() {
    // The local group `pai`: an alias, whose domain is the computer.
    assert_eq!(
        local_alias_sid(SID_TYPE_ALIAS, COMPUTER, COMPUTER, PAI),
        Some(PAI)
    );
    // Windows compares names case-insensitively: `LookupAccountNameW`
    // reports the domain upper-case, `GetComputerNameW` answers with
    // the name as it was set.
    assert_eq!(
        local_alias_sid(SID_TYPE_ALIAS, "workstation-7", COMPUTER, PAI),
        Some(PAI)
    );
    assert_eq!(
        local_alias_sid(SID_TYPE_ALIAS, COMPUTER, "workstation-7", PAI),
        Some(PAI)
    );
    // An alias of another computer or domain (a trusted domain's local
    // group): its members are not this machine's.
    assert_eq!(
        local_alias_sid(SID_TYPE_ALIAS, "CORP", COMPUTER, PAI),
        None,
        "alias of another domain"
    );
    // A domain group named `pai` (SidTypeGroup), in the domain, and as
    // an account type on this computer's name: not an alias.
    assert_eq!(
        local_alias_sid(SID_TYPE_GROUP, "CORP", COMPUTER, PAI),
        None,
        "domain global group"
    );
    assert_eq!(
        local_alias_sid(SID_TYPE_GROUP, COMPUTER, COMPUTER, PAI),
        None,
        "a global group is not an alias"
    );
    // A user named `pai`, local or the domain's (SidTypeUser).
    assert_eq!(
        local_alias_sid(SID_TYPE_USER, COMPUTER, COMPUTER, PAI),
        None,
        "local user"
    );
    assert_eq!(
        local_alias_sid(SID_TYPE_USER, "CORP", COMPUTER, PAI),
        None,
        "domain user"
    );
    // Every other account type, and an account with no domain reported.
    for use_for in [
        SID_TYPE_DOMAIN,
        SID_TYPE_WELL_KNOWN_GROUP,
        SID_TYPE_DELETED_ACCOUNT,
        SID_TYPE_INVALID,
        SID_TYPE_UNKNOWN,
        SID_TYPE_COMPUTER,
        SID_TYPE_LABEL,
        SID_TYPE_LOGON_SESSION,
        0,
    ] {
        assert_eq!(
            local_alias_sid(use_for, COMPUTER, COMPUTER, PAI),
            None,
            "account type {use_for}"
        );
    }
    assert_eq!(local_alias_sid(SID_TYPE_ALIAS, "", COMPUTER, PAI), None);
}

/// End to end through the token's facts: with no local `pai`, the
/// domain's group (or a user) named `pai` that the name search finds is
/// refused, so a token holding its SID grants no `configure`; the same
/// token with the local alias accepted does configure.
#[test]
fn a_domain_account_named_pai_makes_nobody_a_member() {
    let mut groups = common();
    groups.push(group(SID_INTERACTIVE, 0x7));
    groups.push(group(PAI, 0x7));
    for (use_for, domain) in [
        (SID_TYPE_GROUP, "CORP"),
        (SID_TYPE_ALIAS, "CORP"),
        (SID_TYPE_USER, "CORP"),
        (SID_TYPE_USER, COMPUTER),
    ] {
        let pai = local_alias_sid(use_for, domain, COMPUTER, PAI);
        let f = TokenFacts::from_groups(USER, &groups, pai);
        assert!(!f.pai_member, "{use_for} in {domain:?}: {f:?}");
        assert!(
            !allowed(&f, Action::Configure),
            "{use_for} in {domain:?}: {f:?}"
        );
    }
    let pai = local_alias_sid(SID_TYPE_ALIAS, &COMPUTER.to_lowercase(), COMPUTER, PAI);
    let f = TokenFacts::from_groups(USER, &groups, pai);
    assert!(f.pai_member, "{f:?}");
    assert!(allowed(&f, Action::Configure), "{f:?}");
}

/// The group's SID is looked up from its name (`LookupAccountNameW`) for
/// each connection, not cached at the manager's start: a group created
/// after the start, or deleted and created again (a new SID), counts at
/// once. The name is the manager's one (`PAI_GROUP`, `pai`), the same
/// `Authenticate` checks. The answer counts only through
/// [`local_alias_sid`]: a local alias of this computer.
#[test]
fn the_pipe_looks_the_pai_group_up_by_name_for_each_connection() {
    let src = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/manager/windows/pipe_server.rs"),
    )
    .expect("pipe_server.rs");
    let start = src.find("fn client_facts(").expect("fn client_facts");
    let body = &src[start..];
    let end = body.find("\n}\n").expect("end of client_facts");
    let body = &body[..end];
    assert!(
        src.contains("LookupAccountNameW"),
        "pipe_server.rs never calls LookupAccountNameW"
    );
    assert!(
        body.contains("PAI_GROUP"),
        "client_facts does not name the group by PAI_GROUP:\n{body}"
    );
    assert!(
        !body.contains("from_groups(&sid, &groups, None)"),
        "client_facts passes no pai SID:\n{body}"
    );
    assert!(
        !src.contains("OnceLock") && !src.contains("LazyLock") && !src.contains("static PAI"),
        "the pai SID is cached"
    );
    let gs = src.find("fn group_sid(").expect("fn group_sid");
    let rest = &src[gs..];
    let gs = &rest[..rest.find("\n}\n").expect("end of group_sid")];
    assert!(
        gs.contains("local_alias_sid("),
        "group_sid hands over the looked-up SID without filtering it \
             through local_alias_sid:\n{gs}"
    );
}

/// A token holding `pai` enabled (a local group in a user's token:
/// mandatory, enabled by default, enabled) is a member, at the console
/// or not; nothing else changes.
#[test]
fn a_token_holding_pai_is_a_pai_member() {
    let mut groups = common();
    groups.push(group(PAI, 0x7));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(false, false, true)
    );
    groups.push(group(SID_INTERACTIVE, 0x7));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(true, false, true)
    );
}

/// A deny-only `pai` (a restricted token) grants nothing, as a deny-only
/// INTERACTIVE grants nothing.
#[test]
fn a_deny_only_pai_group_does_not_count() {
    let mut groups = common();
    groups.push(group(PAI, SE_GROUP_USE_FOR_DENY_ONLY));
    assert_eq!(
        TokenFacts::from_groups(USER, &groups, Some(PAI)),
        facts(false, false, false)
    );
    let mut groups = common();
    groups.push(group(PAI, 0x7 | SE_GROUP_USE_FOR_DENY_ONLY));
    assert!(!TokenFacts::from_groups(USER, &groups, Some(PAI)).pai_member);
}

/// No group `pai` on the machine (deleted, or the lookup failed): nobody
/// is a member, whatever the token holds.
#[test]
fn no_pai_group_makes_nobody_a_member() {
    let mut groups = common();
    groups.push(group(PAI, 0x7));
    groups.push(group(SID_ADMINISTRATORS, 0xF));
    let f = TokenFacts::from_groups(USER, &groups, None);
    assert!(!f.pai_member, "{f:?}");
    assert!(!allowed(&f, Action::Configure), "{f:?}");
}

/// The SID is compared whole: a group whose SID starts like `pai`'s, or
/// another local group of the same machine, is not `pai`; nor is the
/// Administrators alias.
#[test]
fn a_look_alike_sid_is_not_pai() {
    let mut groups = common();
    groups.push(group(&format!("{PAI}0"), 0x7));
    groups.push(group("S-1-5-21-1004336348-1177238915-682003330-1010", 0x7));
    groups.push(group(SID_ADMINISTRATORS, 0xF));
    let f = TokenFacts::from_groups(USER, &groups, Some(PAI));
    assert!(!f.pai_member, "{f:?}");
    assert!(!allowed(&f, Action::Configure), "{f:?}");
}

#[test]
fn nobody_may_do_anything() {
    for action in [Action::Control, Action::Configure] {
        assert!(!allowed(&facts(false, false, false), action), "{action:?}");
    }
}

#[test]
fn a_standard_user_controls_but_never_configures() {
    assert!(allowed(&facts(true, false, false), Action::Control));
    assert!(!allowed(&facts(true, false, false), Action::Configure));
}

/// An administrator still controls, but configures only as a member of
/// `pai` (step 10 slice 6b part 2b): Administrators alone, filtered or
/// elevated, no longer configures.
#[test]
fn an_admin_member_controls_but_configures_only_in_pai() {
    for interactive in [true, false] {
        let f = facts(interactive, true, false);
        assert!(allowed(&f, Action::Control), "{f:?}");
        assert!(!allowed(&f, Action::Configure), "{f:?}");
        let f = facts(interactive, true, true);
        assert!(allowed(&f, Action::Configure), "{f:?}");
    }
}

/// A member of `pai` configures, at the console or not, administrator
/// or not; configuring includes controlling.
#[test]
fn a_pai_member_configures_and_controls() {
    for (interactive, admin) in [(true, false), (false, false), (true, true), (false, true)] {
        let f = facts(interactive, admin, true);
        assert!(allowed(&f, Action::Configure), "{f:?}");
        assert!(allowed(&f, Action::Control), "{f:?}");
    }
}

/// The real tokens end to end: a standard user at the console added to
/// `pai` configures; the owner of the PC (filtered or elevated) who is
/// not in `pai` does not.
#[test]
fn configure_follows_the_pai_group_in_the_token() {
    let mut member = common();
    member.push(group(SID_INTERACTIVE, 0x7));
    member.push(group(PAI, 0x7));
    let member = TokenFacts::from_groups(USER, &member, Some(PAI));
    assert!(allowed(&member, Action::Configure), "{member:?}");
    for admin in [SE_GROUP_USE_FOR_DENY_ONLY, 0xF] {
        let mut owner = common();
        owner.push(group(SID_INTERACTIVE, 0x7));
        owner.push(group(SID_ADMINISTRATORS, admin));
        let owner = TokenFacts::from_groups(USER, &owner, Some(PAI));
        assert!(allowed(&owner, Action::Control), "{owner:?}");
        assert!(!allowed(&owner, Action::Configure), "{owner:?}");
    }
}

/// LocalSystem (the manager's own account, the MSI's deferred custom
/// actions) configures as it did through Administrators, like root on
/// Linux; its token is not in `pai`.
#[test]
fn local_system_still_configures() {
    let mut groups = common();
    groups.push(group(SID_ADMINISTRATORS, 0xE)); // enabled by default, enabled, owner
    let system = TokenFacts::from_groups(SID_LOCAL_SYSTEM, &groups, Some(PAI));
    assert!(!system.pai_member, "{system:?}");
    assert!(allowed(&system, Action::Configure), "{system:?}");
    assert!(allowed(&system, Action::Control), "{system:?}");
    let system = TokenFacts::from_groups(SID_LOCAL_SYSTEM, &groups, None);
    assert!(
        allowed(&system, Action::Configure),
        "no pai group: {system:?}"
    );
}

/// Only the SID itself is LocalSystem: a user whose token merely holds
/// SYSTEM as a group (or a look-alike SID) is not.
#[test]
fn only_the_local_system_user_sid_is_local_system() {
    assert_eq!(SID_LOCAL_SYSTEM, "S-1-5-18");
    let mut groups = common();
    groups.push(group(SID_LOCAL_SYSTEM, 0x7));
    let f = TokenFacts::from_groups(USER, &groups, Some(PAI));
    assert!(!allowed(&f, Action::Configure), "{f:?}");
    let f = TokenFacts::from_groups("S-1-5-180", &common(), Some(PAI));
    assert!(!allowed(&f, Action::Configure), "{f:?}");
}

#[test]
fn no_connection_on_this_thread_is_refused() {
    for action in [Action::Control, Action::Configure] {
        assert!(!TokenAuthority.is_authorized(&Caller(USER.into()), action));
    }
}

#[test]
fn the_connection_s_caller_is_its_sid_and_decides() {
    let (control, configure) = TokenAuthority::with_caller(facts(true, false, false), |caller| {
        assert_eq!(caller, &Caller(USER.into()));
        (
            TokenAuthority.is_authorized(caller, Action::Control),
            TokenAuthority.is_authorized(caller, Action::Configure),
        )
    });
    assert_eq!((control, configure), (true, false));
}

/// Windows never prompts: the quiet question answers as the plain one,
/// from the token (configure is a member of `pai`, not of
/// Administrators), and a caller other than the connection's, or no
/// connection, is nobody.
#[test]
fn the_quiet_question_answers_from_the_token_as_the_plain_one() {
    for (interactive, admin, pai) in [
        (true, false, false),
        (true, true, false),
        (false, true, false),
        (false, false, false),
        (true, false, true),
        (false, false, true),
        (true, true, true),
    ] {
        let f = facts(interactive, admin, pai);
        let configure = TokenAuthority::with_caller(f.clone(), |caller| {
            TokenAuthority.is_authorized_quietly(caller, Action::Configure)
        });
        assert_eq!(configure, pai, "quiet configure is pai membership: {f:?}");
        let (quiet, plain) = TokenAuthority::with_caller(f.clone(), |caller| {
            let q = [Action::Control, Action::Configure]
                .map(|a| TokenAuthority.is_authorized_quietly(caller, a));
            let p = [Action::Control, Action::Configure]
                .map(|a| TokenAuthority.is_authorized(caller, a));
            (q, p)
        });
        assert_eq!(quiet, plain, "{f:?}");
    }
    let other = Caller("S-1-5-21-1-2-3-500".into());
    let refused = TokenAuthority::with_caller(facts(true, true, true), |_| {
        !TokenAuthority.is_authorized_quietly(&other, Action::Configure)
    });
    assert!(refused, "another caller than the connection's");
    assert!(
        !TokenAuthority.is_authorized_quietly(&Caller(USER.into()), Action::Configure),
        "no connection on this thread"
    );
}

/// Another caller than the connection's (a stale or forged one) is
/// nobody.
#[test]
fn another_caller_than_the_connection_s_is_refused() {
    let other = Caller("S-1-5-21-1-2-3-500".into());
    let refused = TokenAuthority::with_caller(facts(true, true, false), |_| {
        !TokenAuthority.is_authorized(&other, Action::Control)
            && !TokenAuthority.is_authorized(&Caller(String::new()), Action::Control)
    });
    assert!(refused);
}

#[test]
fn the_connection_is_cleared_when_it_ends() {
    TokenAuthority::with_caller(facts(true, true, false), |_| {});
    assert!(!TokenAuthority.is_authorized(&Caller(USER.into()), Action::Control));
    let panicked = std::panic::catch_unwind(|| {
        TokenAuthority::with_caller(facts(true, true, false), |_| panic!("in the call"))
    });
    assert!(panicked.is_err());
    assert!(!TokenAuthority.is_authorized(&Caller(USER.into()), Action::Configure));
}

/// Each connection thread sees its own caller only.
#[test]
fn connections_on_other_threads_are_apart() {
    TokenAuthority::with_caller(facts(true, true, false), |caller| {
        let caller = caller.clone();
        let seen =
            std::thread::spawn(move || TokenAuthority.is_authorized(&caller, Action::Configure))
                .join()
                .expect("thread");
        assert!(!seen, "another thread has no connection");
    });
}

// ── The SCM service of an instance ──────────────────────────────────

#[test]
fn the_manager_s_own_service() {
    assert_eq!(MANAGER_SERVICE, "private-ai-manager");
}

#[test]
fn invalid_ids_have_no_service() {
    for bad in ["", "Default", "a/b", "a\\b", "../x", "a@b", "a b"] {
        assert_eq!(service_name(Engine::LlamaCpp, bad), None, "{bad:?}");
        assert_eq!(
            service_spec(Engine::LlamaCpp, bad, Path::new("pai-manager.exe")),
            None
        );
    }
}

#[test]
fn the_service_is_named_after_the_instance_with_an_underscore() {
    assert_eq!(
        service_name(Engine::LlamaCpp, "default").as_deref(),
        Some("llama.cpp_default")
    );
    assert_eq!(
        service_name(Engine::LlamaCpp, "lan-2").as_deref(),
        Some("llama.cpp_lan-2")
    );
}

#[test]
fn foreign_services_are_no_instance() {
    for name in [
        "",
        "llama.cpp",
        "llama.cpp_",
        "llama.cpp__",
        "llama.cpp__default",
        "llama.cpp_a_b",
        "llama.cpp_a@b",
        "llama.cpp-default",
        "xllama.cpp_default",
        // The Linux unit's name is not the Windows service's.
        "llama.cpp@default",
        "llama.cpp@lan-2",
        "private-ai-manager",
        "Spooler",
    ] {
        assert_eq!(
            instance_of_service(Engine::LlamaCpp, name),
            None,
            "{name:?}"
        );
    }
}

/// No id holds a `_` (`paths::valid_instance_id`) and the prefix is
/// fixed, so every service name reads back as the one id it was made of.
#[test]
fn the_service_name_reads_back_as_its_id() {
    for id in ["default", "lan-2", "8080", "a", "0-1-2", "x-"] {
        let name = service_name(Engine::LlamaCpp, id).expect("a valid id");
        assert_eq!(
            instance_of_service(Engine::LlamaCpp, &name).as_deref(),
            Some(id),
            "{name}"
        );
    }
}

#[test]
fn our_services_name_their_instance_in_any_case() {
    assert_eq!(
        instance_of_service(Engine::LlamaCpp, "llama.cpp_default").as_deref(),
        Some("default")
    );
    // The SCM compares names case-insensitively: a service a user
    // created as LLAMA.CPP_LAN-2 is the one of instance lan-2.
    assert_eq!(
        instance_of_service(Engine::LlamaCpp, "LLAMA.CPP_LAN-2").as_deref(),
        Some("lan-2")
    );
}

const EXE: &str = r"C:\Program Files\private-ai\bin\pai-manager.exe";

#[test]
fn the_service_runs_run_instance_on_demand_as_its_virtual_account() {
    let spec = service_spec(Engine::LlamaCpp, "lan-2", Path::new(EXE)).expect("a valid id");
    assert_eq!(
        spec,
        ServiceSpec {
            name: "llama.cpp_lan-2".into(),
            display_name: "llama.cpp server lan-2 (Private AI Framework)".into(),
            executable: PathBuf::from(EXE),
            arguments: vec!["run-instance".into(), "lan-2".into()],
            account: r"NT SERVICE\llama.cpp_lan-2".into(),
            service_type: SERVICE_WIN32_OWN_PROCESS,
            start_type: SERVICE_DEMAND_START,
            preshutdown_timeout_ms: PRESHUTDOWN_TIMEOUT.as_millis() as u32,
        }
    );
}

/// The arguments are the ones `parse_args` reads back.
#[test]
fn the_service_s_arguments_parse_as_run_instance() {
    let spec = service_spec(Engine::LlamaCpp, "default", Path::new(EXE)).expect("a valid id");
    assert_eq!(
        crate::manager::parse_args(&spec.arguments),
        Ok(crate::manager::ManagerCommand::RunInstance(
            "default".into()
        ))
    );
}

/// CreateServiceW: a path with a space must be quoted.
#[test]
fn the_image_path_quotes_the_executable() {
    let spec = service_spec(Engine::LlamaCpp, "default", Path::new(EXE)).expect("a valid id");
    assert_eq!(
        image_path(&spec),
        r#""C:\Program Files\private-ai\bin\pai-manager.exe" run-instance default"#
    );
    let spec = service_spec(
        Engine::LlamaCpp,
        "lan-2",
        Path::new(r"D:\pai\pai-manager.exe"),
    )
    .expect("id");
    assert_eq!(
        image_path(&spec),
        r#""D:\pai\pai-manager.exe" run-instance lan-2"#
    );
}

/// The preshutdown timeout carried into the spec, in milliseconds:
/// `ChangeServiceConfig2` with `SERVICE_CONFIG_PRESHUTDOWN_INFO` is
/// given `dwPreshutdownTimeout` in milliseconds
/// (learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_preshutdown_info),
/// the design's 300 s (ARCHITECTURE.md, "Budget"). The delegation to
/// `PRESHUTDOWN_TIMEOUT` is pinned by the full spec comparison above.
#[test]
fn the_service_spec_carries_the_preshutdown_timeout() {
    let spec = service_spec(Engine::LlamaCpp, "default", Path::new(EXE)).expect("a valid id");
    assert_eq!(spec.preshutdown_timeout_ms, 300_000);
}

// ── SCM states and errors ────────────────────────────────────────────

const STOPPED: u32 = 1;
const START_PENDING: u32 = 2;
const STOP_PENDING: u32 = 3;
const RUNNING: u32 = 4;
const CONTINUE_PENDING: u32 = 5;
const PAUSE_PENDING: u32 = 6;
const PAUSED: u32 = 7;
const ERROR_SERVICE_SPECIFIC_ERROR: u32 = 1066;

#[test]
fn a_service_that_stopped_with_an_error_failed() {
    assert_eq!(unit_state(STOPPED, 1067, 0), UnitState::Failed);
    assert_eq!(
        unit_state(STOPPED, ERROR_SERVICE_SPECIFIC_ERROR, 1),
        UnitState::Failed
    );
    assert_eq!(
        unit_state(STOPPED, ERROR_SERVICE_SPECIFIC_ERROR, 0xC000_0005),
        UnitState::Failed
    );
}

#[test]
fn a_service_that_stopped_cleanly_is_inactive() {
    assert_eq!(unit_state(STOPPED, 0, 0), UnitState::Inactive);
    assert_eq!(
        unit_state(STOPPED, 0, 7),
        UnitState::Inactive,
        "ignored without 1066"
    );
    assert_eq!(
        unit_state(STOPPED, ERROR_SERVICE_SPECIFIC_ERROR, 0),
        UnitState::Inactive
    );
}

/// The manager creates an instance's service at its start without
/// starting it; until a start since the last boot, the SCM reports it
/// stopped with ERROR_SERVICE_NEVER_STARTED (1077, "No attempts to start
/// the service have been made since the last boot"): nothing failed.
#[test]
fn a_service_never_started_is_inactive() {
    const ERROR_SERVICE_NEVER_STARTED: u32 = 1077;
    assert_eq!(
        unit_state(STOPPED, ERROR_SERVICE_NEVER_STARTED, 0),
        UnitState::Inactive
    );
}

#[test]
fn scm_states_map_to_unit_states() {
    assert_eq!(unit_state(START_PENDING, 0, 0), UnitState::Activating);
    assert_eq!(unit_state(CONTINUE_PENDING, 0, 0), UnitState::Activating);
    assert_eq!(unit_state(RUNNING, 0, 0), UnitState::Active);
    assert_eq!(unit_state(PAUSED, 0, 0), UnitState::Active);
    assert_eq!(unit_state(STOP_PENDING, 0, 0), UnitState::Deactivating);
    assert_eq!(unit_state(PAUSE_PENDING, 0, 0), UnitState::Deactivating);
    // The exit code is only read once stopped.
    assert_eq!(unit_state(RUNNING, 1067, 3), UnitState::Active);
}

#[test]
fn an_unknown_scm_state_reads_as_inactive() {
    for state in [0, 8, u32::MAX] {
        assert_eq!(unit_state(state, 0, 0), UnitState::Inactive, "{state}");
    }
}

#[test]
fn a_requested_stop_is_a_clean_stop() {
    for child in [Some(0), Some(1), Some(-1), None] {
        assert_eq!(exit_report(true, child), (0, 0), "{child:?}");
    }
}

#[test]
fn llama_server_exiting_by_itself_reports_its_code() {
    assert_eq!(exit_report(false, Some(0)), (0, 0));
    assert_eq!(
        exit_report(false, Some(1)),
        (ERROR_SERVICE_SPECIFIC_ERROR, 1)
    );
    // An NTSTATUS crash code (access violation) is kept bit for bit.
    assert_eq!(
        exit_report(false, Some(0xC000_0005_u32 as i32)),
        (ERROR_SERVICE_SPECIFIC_ERROR, 0xC000_0005)
    );
    // It never ran: a failure, with no code of its own.
    assert_eq!(exit_report(false, None), (ERROR_SERVICE_SPECIFIC_ERROR, 1));
}

/// What run-instance reports is what Status reads back.
#[test]
fn the_exit_report_reads_back_as_the_unit_state() {
    let state = |requested, child| {
        let (win32, specific) = exit_report(requested, child);
        unit_state(STOPPED, win32, specific)
    };
    assert_eq!(state(false, Some(1)), UnitState::Failed);
    assert_eq!(state(false, None), UnitState::Failed);
    assert_eq!(state(false, Some(0)), UnitState::Inactive);
    assert_eq!(state(true, Some(1)), UnitState::Inactive);
}

/// A failure of the SCM itself names no instance's service: no
/// `llama.cpp_` with an empty id, the Win32 error as `scm_error` names it.
#[test]
fn an_scm_wide_error_names_no_instance_service() {
    for (code, name) in [
        (5, "ERROR_ACCESS_DENIED"),
        (1053, "ERROR_SERVICE_REQUEST_TIMEOUT"),
        (1072, "ERROR_SERVICE_MARKED_FOR_DELETE"),
    ] {
        assert_eq!(
            scm_wide_error(code),
            ServiceError(format!("service control manager: {name} ({code})"))
        );
    }
    assert_eq!(
        scm_wide_error(87),
        ServiceError("service control manager: Win32 error 87".into())
    );
    assert!(!scm_wide_error(5).0.contains(SERVICE_PREFIX));
}

/// The code of `scm.rs` (`cfg(windows)`, only type-checked on Linux),
/// whole-line comments left out.
fn scm_code() -> String {
    include_str!("windows/scm.rs")
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `sync` reports a failure of the SCM itself as its own kind, never as
/// the failure of an instance with an empty id ("instance ``").
#[test]
fn sync_reports_an_scm_failure_apart_from_the_instances() {
    let code = scm_code();
    assert!(
        !code.contains("scm_error(\"\""),
        "an SCM failure as an instance with an empty id"
    );
    assert!(!code.contains("(String::new(), "), "an empty instance id");
    assert!(
        code.contains("-> Vec<SyncFailure>"),
        "sync returns its failures as SyncFailure"
    );
    assert!(
        code.matches("SyncFailure::Scm(scm_wide_error(").count() >= 2,
        "opening the SCM and listing its services are SCM-wide failures"
    );
    assert!(code.contains("SyncFailure::Instance("));
}

/// `serve`'s doc says what the manager reports at its start: the
/// services it could not set up; it starts no instance (the SCM starts
/// the enabled ones).
#[test]
fn serve_s_doc_says_set_up_not_started() {
    let entry = include_str!("windows/entry.rs");
    let at = entry.find("pub fn serve(").expect("serve");
    let doc: Vec<&str> = entry[..at]
        .lines()
        .rev()
        .take_while(|l| l.trim_start().starts_with("///"))
        .collect();
    assert!(!doc.is_empty(), "serve has no doc comment");
    let doc = doc.into_iter().rev().collect::<Vec<_>>().join("\n");
    assert!(!doc.contains("started"), "{doc}");
    assert!(doc.contains("set up"), "{doc}");
}

#[test]
fn scm_errors_name_the_service_and_the_error() {
    for (code, name) in [
        (5, "ERROR_ACCESS_DENIED"),
        (1053, "ERROR_SERVICE_REQUEST_TIMEOUT"),
        (1058, "ERROR_SERVICE_DISABLED"),
        (1060, "ERROR_SERVICE_DOES_NOT_EXIST"),
        (1064, "ERROR_EXCEPTION_IN_SERVICE"),
        (1069, "ERROR_SERVICE_LOGON_FAILED"),
        (1072, "ERROR_SERVICE_MARKED_FOR_DELETE"),
    ] {
        assert_eq!(
            scm_error("lan-2", code),
            ServiceError(format!("llama.cpp_lan-2: {name} ({code})"))
        );
    }
    assert_eq!(
        scm_error("default", 87),
        ServiceError("llama.cpp_default: Win32 error 87".into())
    );
}

#[test]
fn start_failures_are_errors_but_already_running() {
    for code in [5, 1053, 1058, 1060, 1069, 1072] {
        assert_eq!(
            start_failure("default", code),
            Err(scm_error("default", code))
        );
    }
    assert_eq!(start_failure("default", 1056), Ok(()));
}

#[test]
fn stop_failures_are_errors_but_not_running_or_no_service() {
    for code in [5, 1053, 1061] {
        assert_eq!(
            stop_failure("default", code),
            Err(scm_error("default", code))
        );
    }
    assert_eq!(stop_failure("default", 1062), Ok(()));
    assert_eq!(stop_failure("default", 1060), Ok(()));
}

#[test]
fn status_failures_are_errors_but_no_service() {
    for code in [5, 6, 1072] {
        assert_eq!(
            status_failure("default", code),
            Err(scm_error("default", code))
        );
    }
    assert_eq!(status_failure("default", 1060), Ok(UnitState::Inactive));
}

// ── The services for the instances on disk ──────────────────────────

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn nothing_on_disk_and_no_service_plans_nothing() {
    assert_eq!(
        service_plan(Engine::LlamaCpp, &[], &[]),
        ServicePlan::default()
    );
    let foreign = ids(&[
        "Spooler",
        "private-ai-manager",
        "llama.cpp",
        "llama.cpp_Bad_id",
    ]);
    assert_eq!(
        service_plan(Engine::LlamaCpp, &[], &foreign),
        ServicePlan::default()
    );
}

/// What `uninstall-services` applies (`ScmService::sync` with no
/// instance): every instance's service goes, whatever its case, and
/// nobody else's, the manager's own included (the MSI removes that one).
#[test]
fn with_no_instance_every_instance_service_is_deleted() {
    let services = ids(&[
        "Spooler",
        "private-ai-manager",
        "llama.cpp_default",
        "LLAMA.CPP_LAN-2",
        "llama.cpp",
        "llama.cpp_Bad_id",
    ]);
    assert_eq!(
        service_plan(Engine::LlamaCpp, &[], &services),
        ServicePlan {
            delete: ids(&["default", "lan-2"]),
            ..ServicePlan::default()
        }
    );
}

#[test]
fn a_new_instance_gets_its_service() {
    let plan = service_plan(
        Engine::LlamaCpp,
        &ids(&["default", "lan-2"]),
        &ids(&["Spooler"]),
    );
    assert_eq!(
        plan,
        ServicePlan {
            create: ids(&["default", "lan-2"]),
            ..ServicePlan::default()
        }
    );
}

#[test]
fn a_removed_instance_loses_its_service() {
    let plan = service_plan(
        Engine::LlamaCpp,
        &ids(&["default"]),
        &ids(&["llama.cpp_default", "llama.cpp_old", "Spooler"]),
    );
    assert_eq!(
        plan,
        ServicePlan {
            keep: ids(&["default"]),
            delete: ids(&["old"]),
            ..ServicePlan::default()
        }
    );
}

#[test]
fn a_service_in_another_case_is_the_instance_s() {
    let plan = service_plan(
        Engine::LlamaCpp,
        &ids(&["lan-2"]),
        &ids(&["LLAMA.CPP_LAN-2"]),
    );
    assert_eq!(
        plan,
        ServicePlan {
            keep: ids(&["lan-2"]),
            ..ServicePlan::default()
        }
    );
}

/// A crafted id that reached the list is never turned into a service.
#[test]
fn an_invalid_id_on_disk_is_never_created() {
    let plan = service_plan(Engine::LlamaCpp, &ids(&["default", "../x", "Upper"]), &[]);
    assert_eq!(plan.create, ids(&["default"]));
}

// ── The instance's log ───────────────────────────────────────────────

#[test]
fn the_previous_log_sits_beside_the_log() {
    let log = Path::new("logs").join("llama-server@lan-2.log");
    assert_eq!(
        previous_log(&log),
        Path::new("logs").join("llama-server@lan-2.previous.log")
    );
}

#[test]
fn a_log_whose_directory_cannot_exist_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file = dir.path().join("logs");
    std::fs::write(&file, "a file, not a directory").expect("fixture");
    let log = file.join("llama-server@default.log");
    assert!(open_instance_log(&log).is_err());
    assert_eq!(
        std::fs::read_to_string(&file).expect("still there"),
        "a file, not a directory"
    );
}

/// A directory the service cannot write: the error, and the logs of the
/// runs before untouched.
#[cfg(unix)]
#[test]
fn an_unwritable_log_directory_fails_and_keeps_both_logs() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let logs = dir.path().join("logs");
    std::fs::create_dir(&logs).expect("logs");
    let log = logs.join("llama-server@default.log");
    std::fs::write(&log, "last run\n").expect("log");
    std::fs::write(previous_log(&log), "run before\n").expect("previous");
    std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    let probe = std::fs::write(logs.join("probe"), "");
    let result = open_instance_log(&log);
    std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    if probe.is_ok() {
        eprintln!("skipped: running as root, the mode does not stop a write");
        return;
    }
    assert!(result.is_err());
    assert_eq!(std::fs::read_to_string(&log).expect("log"), "last run\n");
    assert_eq!(
        std::fs::read_to_string(previous_log(&log)).expect("previous"),
        "run before\n"
    );
    let mut names: Vec<_> = std::fs::read_dir(&logs)
        .expect("list")
        .map(|e| e.expect("entry").file_name())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "llama-server@default.log",
            "llama-server@default.previous.log"
        ]
    );
}

#[test]
fn the_first_run_creates_the_directory_and_an_empty_log() {
    use std::io::Write;
    let dir = tempfile::tempdir().expect("tempdir");
    let log = dir.path().join("logs").join("llama-server@default.log");
    let mut file = open_instance_log(&log).expect("opened");
    assert_eq!(std::fs::read(&log).expect("created"), b"");
    assert!(!previous_log(&log).exists());
    file.write_all(b"build: 1234\n").expect("write");
    drop(file);
    assert_eq!(std::fs::read_to_string(&log).expect("log"), "build: 1234\n");
}

#[test]
fn the_last_run_becomes_the_previous_one() {
    use std::io::Write;
    let dir = tempfile::tempdir().expect("tempdir");
    let log = dir.path().join("llama-server@default.log");
    std::fs::write(&log, "last run\n").expect("log");
    std::fs::write(previous_log(&log), "run before\n").expect("previous");
    let mut file = open_instance_log(&log).expect("opened");
    file.write_all(b"this run\n").expect("write");
    drop(file);
    assert_eq!(std::fs::read_to_string(&log).expect("log"), "this run\n");
    assert_eq!(
        std::fs::read_to_string(previous_log(&log)).expect("previous"),
        "last run\n"
    );
}

/// A run that wrote nothing (a start that failed at once) does not push
/// the useful previous log out.
#[test]
fn an_empty_last_run_keeps_the_previous_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = dir.path().join("llama-server@default.log");
    std::fs::write(&log, "").expect("log");
    std::fs::write(previous_log(&log), "the crash\n").expect("previous");
    drop(open_instance_log(&log).expect("opened"));
    assert_eq!(std::fs::read(&log).expect("log"), b"");
    assert_eq!(
        std::fs::read_to_string(previous_log(&log)).expect("previous"),
        "the crash\n"
    );
}

// ── Saving snapshots at the instance's own stop ─────────────────────
// The instance service (`run-instance`) writes the slot snapshots at
// its own stop, on a Stop and on a Preshutdown, before killing
// llama-server. The decisions are OS-neutral here; the Win32 glue
// (windows/entry.rs) is type-checked only, so its call order is pinned
// from its text, narrowly.

/// Arguments as `Command::get_args` yields them, collected.
fn os_args(v: &[&str]) -> Vec<std::ffi::OsString> {
    v.iter().map(std::ffi::OsString::from).collect()
}

/// The arguments the instance spawned llama-server with are the save's
/// target, through the core's `slot_target` (lossy UTF-8): the port and
/// the folder the running engine uses, never a port or folder read out
/// of `server.ini`.
#[test]
fn the_spawned_arguments_give_the_snapshot_target() {
    let a = os_args(&[
        "--model",
        "/models/qwen.gguf",
        "--slot-save-path",
        r"C:\state\default",
        "--port",
        "8081",
    ]);
    assert_eq!(
        instance_save_target(&a),
        Some((
            pai_core::http::Endpoint::loopback(8081),
            PathBuf::from(r"C:\state\default")
        ))
    );
}

/// No `--slot-save-path` means the snapshots were off at the launch,
/// whatever `server.ini` says now: no target, no save. A flag with
/// nothing usable after it (end of the list, empty, a flag) names no
/// folder either.
#[test]
fn a_launch_without_a_snapshot_folder_gives_no_target() {
    for a in [
        os_args(&[]),
        os_args(&["--model", "/models/qwen.gguf", "--port", "8081"]),
        os_args(&["--slot-save-path"]),
        os_args(&["--slot-save-path", ""]),
        os_args(&["--slot-save-path", "--model"]),
    ] {
        assert_eq!(instance_save_target(&a), None, "{a:?}");
    }
}

/// V3c: a `--host` LAN address is the dial host of the snapshot save, the
/// port and folder as before.
#[test]
fn a_launch_host_on_the_lan_is_the_dial_host() {
    let a = os_args(&[
        "--host",
        "192.168.1.20",
        "--slot-save-path",
        r"C:\state\default",
        "--port",
        "8081",
    ]);
    assert_eq!(
        instance_save_target(&a),
        Some((
            pai_core::http::Endpoint {
                host: "192.168.1.20".into(),
                port: 8081,
            },
            PathBuf::from(r"C:\state\default")
        ))
    );
}

/// No `--port`: the engine's own default, the same reading
/// `slot_target` gives, never the file's.
#[test]
fn a_launch_without_a_port_gives_the_default_port() {
    let a = os_args(&["--slot-save-path", r"C:\state\default"]);
    assert_eq!(
        instance_save_target(&a),
        Some((
            pai_core::http::Endpoint::loopback(pai_core::server_cfg::DEFAULT_PORT as u16),
            PathBuf::from(r"C:\state\default")
        ))
    );
}

/// An argument that is not valid UTF-8 (an `OsString` is what the
/// spawn's command line carries): the target is taken through lossy
/// UTF-8, the replacement character standing for the unreadable bytes,
/// so the folder the engine writes to is read as close as Rust gets.
#[cfg(unix)]
#[test]
fn the_folder_of_a_lossy_argument_survives_the_conversion() {
    use std::os::unix::ffi::OsStringExt;
    let dir = OsStringExt::from_vec(b"C:\\state\\bin\xff".to_vec());
    let a = vec![std::ffi::OsString::from("--slot-save-path"), dir];
    assert_eq!(
        instance_save_target(&a),
        Some((
            pai_core::http::Endpoint::loopback(pai_core::server_cfg::DEFAULT_PORT as u16),
            PathBuf::from("C:\\state\\bin\u{FFFD}")
        ))
    );
}

/// The `dwControlsAccepted` bits and the control codes, from
/// SERVICE_STATUS and ServiceCtrlAccepted
/// (learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status):
/// stop is 0x1, shutdown 0x4 and 0x5, interrogate 0x4, preshutdown
/// 0x100 and 0xF.
#[test]
fn the_control_accept_and_control_codes_are_the_windows_ones() {
    assert_eq!(SERVICE_ACCEPT_STOP, 0x1);
    assert_eq!(SERVICE_ACCEPT_SHUTDOWN, 0x4);
    assert_eq!(SERVICE_ACCEPT_PRESHUTDOWN, 0x100);
    assert_eq!(SERVICE_CONTROL_STOP, 0x1);
    assert_eq!(SERVICE_CONTROL_INTERROGATE, 0x4);
    assert_eq!(SERVICE_CONTROL_SHUTDOWN, 0x5);
    assert_eq!(SERVICE_CONTROL_PRESHUTDOWN, 0xF);
}

/// A running instance answers a Stop and a Preshutdown, and nothing
/// else. Plain shutdown (`SERVICE_ACCEPT_SHUTDOWN`) is not accepted:
/// the SCM gives a shutdown about 20 s, too short for a snapshot write,
/// so the reboot path is the preshutdown, bounded by the service's own
/// timeout (HandlerEx Remarks,
/// learn.microsoft.com/en-us/windows/win32/api/winsvc/nc-winsvc-lphandler_function_ex).
#[test]
fn a_running_instance_accepts_stop_and_preshutdown_only() {
    assert_eq!(controls_accepted(true), 0x1 | 0x100);
    assert_eq!(
        controls_accepted(true),
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_PRESHUTDOWN
    );
    assert_eq!(
        controls_accepted(true) & SERVICE_ACCEPT_SHUTDOWN,
        0,
        "shutdown is not the save path"
    );
}

/// A service that is not running accepts no control: a stop asked of a
/// stopped service is nothing to save.
#[test]
fn an_instance_that_is_not_running_accepts_nothing() {
    assert_eq!(controls_accepted(false), 0);
}

/// The two controls that end the instance's run, and so must save
/// first: the SCM's Stop, and the Preshutdown of a system shutdown.
#[test]
fn stop_and_preshutdown_end_the_instance() {
    for control in [SERVICE_CONTROL_STOP, SERVICE_CONTROL_PRESHUTDOWN] {
        assert!(ends_instance(control), "{control}");
    }
}

/// Nothing else: Interrogate is a status poll, Shutdown is not the save
/// path, and the rest the service does not implement.
#[test]
fn no_other_control_ends_the_instance() {
    for control in [
        SERVICE_CONTROL_INTERROGATE,
        SERVICE_CONTROL_SHUTDOWN,
        0x0,
        0x2,
        0x3,
        0x6,
        0x7,
        0x8,
        0x9,
        0xA,
        0xB,
        0xC,
        0x10,
        0x20,
        u32::MAX,
    ] {
        assert!(!ends_instance(control), "{control}");
    }
}

/// The manager's own service is not the save path: running, it accepts
/// the Stop (0x1) and nothing else. The masks are pinned as literals:
/// SERVICE_ACCEPT_PRESHUTDOWN is 0x100 and SERVICE_ACCEPT_SHUTDOWN 0x4
/// (SERVICE_STATUS,
/// learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_status),
/// so this test does not lean on the constants of this file.
#[test]
fn the_manager_service_accepts_the_stop_only() {
    assert_eq!(manager_controls_accepted(true), 0x1, "stop only");
    assert_eq!(
        manager_controls_accepted(true) & 0x100,
        0,
        "the preshutdown is the instances' path"
    );
    assert_eq!(
        manager_controls_accepted(true) & 0x4,
        0,
        "the shutdown notification is not the save path"
    );
    assert_eq!(
        manager_controls_accepted(true) & !controls_accepted(true),
        0,
        "the manager accepts no control an instance does not accept"
    );
}

/// A manager service that is not running accepts no control: a stop
/// asked of a stopped service is nothing to save.
#[test]
fn a_manager_that_is_not_running_accepts_nothing() {
    assert_eq!(manager_controls_accepted(false), 0);
}

/// Only the Stop ends the manager's run. The Preshutdown is never asked
/// of it, so a reboot cannot take the manager down while the instances
/// are saving; the Shutdown notification and the Interrogate poll are
/// not a stop either.
#[test]
fn only_the_stop_ends_the_manager() {
    assert!(ends_manager(SERVICE_CONTROL_STOP), "stop");
    for control in [
        SERVICE_CONTROL_PRESHUTDOWN,
        SERVICE_CONTROL_SHUTDOWN,
        SERVICE_CONTROL_INTERROGATE,
        0x0,
        0x2,
        0x3,
        0x6,
        0x7,
        0x8,
        0x9,
        0xA,
        0xB,
        0xC,
        0x10,
        0x20,
        u32::MAX,
    ] {
        assert!(!ends_manager(control), "{control}");
    }
}

/// The two services part at exactly the Preshutdown: both end on a Stop
/// and accept it; an instance also ends on a Preshutdown and accepts it,
/// the manager does neither.
#[test]
fn the_preshutdown_belongs_to_the_instances_not_the_manager() {
    assert!(ends_manager(SERVICE_CONTROL_STOP), "the manager stops");
    assert!(ends_instance(SERVICE_CONTROL_STOP), "the instance stops");
    assert!(
        ends_instance(SERVICE_CONTROL_PRESHUTDOWN),
        "an instance saves at a reboot"
    );
    assert!(
        !ends_manager(SERVICE_CONTROL_PRESHUTDOWN),
        "the manager must stay up while the instances save"
    );
    assert_eq!(
        controls_accepted(true) & SERVICE_ACCEPT_PRESHUTDOWN,
        SERVICE_ACCEPT_PRESHUTDOWN,
        "an instance accepts the preshutdown"
    );
    assert_eq!(
        manager_controls_accepted(true) & SERVICE_ACCEPT_PRESHUTDOWN,
        0,
        "the manager does not accept it"
    );
}

/// While the save runs the service reports `StopPending` with a wait
/// hint and raises `dwCheckPoint` within every hint it announced, or
/// the SCM may take the service for failed (SERVICE_STATUS docs). So
/// the tick, the moment of a new checkpoint, sits well inside the hint.
#[test]
fn the_stop_wait_hint_gives_time_for_a_checkpoint_every_tick() {
    assert!(
        STOP_TICK > std::time::Duration::ZERO,
        "a zero tick is no progress"
    );
    assert!(
        STOP_TICK * 2 < STOP_WAIT_HINT,
        "a checkpoint every tick must land inside the announced hint: \
             {STOP_TICK:?} vs {STOP_WAIT_HINT:?}"
    );
}

/// The checkpoint starts at 1 and strictly increases with every tick:
/// a value that stands still reads as a service that stopped making
/// progress.
#[test]
fn the_stop_checkpoint_starts_at_one_and_only_grows() {
    assert_eq!(stop_checkpoint(0), 1);
    let mut last = stop_checkpoint(0);
    for tick in 1..64u32 {
        let cp = stop_checkpoint(tick);
        assert!(cp > last, "tick {tick}: {cp} after {last}");
        last = cp;
    }
}

/// The preshutdown timeout the instance services are created with, the
/// value of `SERVICE_CONFIG_PRESHUTDOWN_INFO`: the design's 300 s, so
/// it outlasts the save's one budget by the minute llama-server needs
/// to exit after it (ARCHITECTURE.md, "Budget").
#[test]
fn the_preshutdown_timeout_leaves_the_server_time_to_exit() {
    assert_eq!(PRESHUTDOWN_TIMEOUT, std::time::Duration::from_secs(300));
    let margin = PRESHUTDOWN_TIMEOUT.checked_sub(pai_core::slot_save::SAVE_BUDGET);
    assert!(
        margin.is_some_and(|m| m >= std::time::Duration::from_secs(60)),
        "PRESHUTDOWN_TIMEOUT {} must exceed SAVE_BUDGET {} by at least 60 s",
        PRESHUTDOWN_TIMEOUT.as_secs(),
        pai_core::slot_save::SAVE_BUDGET.as_secs()
    );
}

/// A restart's delayed start waits for the stop before starting the
/// service again: the stop now saves the snapshots first, so the wait
/// must outlast the save's one budget, and the preshutdown timeout that
/// bounds the same save on the reboot path is its floor
/// (ARCHITECTURE.md, "Budget").
#[test]
fn the_restart_stop_wait_outlasts_the_save_and_the_preshutdown() {
    assert!(
        RESTART_STOP_WAIT > pai_core::slot_save::SAVE_BUDGET,
        "the stop saves first: RESTART_STOP_WAIT {RESTART_STOP_WAIT:?} \
             must exceed SAVE_BUDGET {} s",
        pai_core::slot_save::SAVE_BUDGET.as_secs()
    );
    assert!(
        RESTART_STOP_WAIT >= PRESHUTDOWN_TIMEOUT,
        "the same save is bounded on both paths: RESTART_STOP_WAIT \
             {RESTART_STOP_WAIT:?} must not be shorter than \
             PRESHUTDOWN_TIMEOUT {} s",
        PRESHUTDOWN_TIMEOUT.as_secs()
    );
}

/// The record line of a delayed start that failed: the manager's record
/// shape (`manager/service.rs`), action, target and outcome, every name
/// `{:?}`-quoted. Its own action name, `restart_start`: the manager has
/// already recorded the `restart` call it answered, so a delayed start
/// that fails must not read as a second restart of the same instance.
#[test]
fn the_restart_failure_line_is_one_quoted_record() {
    assert_eq!(
        restart_failure_line("default", "Service"),
        r#"action="restart_start" target="default" outcome="Service""#,
        "the line follows the manager's record shape, values {{:?}}-quoted"
    );
}

/// The ids and failure names this line carries come from the caller and
/// from the SCM: a quote, a newline or a NUL forges no second record.
/// The expectation is Rust's own quoting, formatted in the test.
#[test]
fn the_restart_failure_line_forges_no_second_record() {
    for (id, detail) in [
        (r#"lan"2"#, r#"Io("C:\tmp")"#),
        ("a\nb", "start failed\nagain"),
        ("nul\0id", "NUL\0detail"),
    ] {
        let line = restart_failure_line(id, detail);
        assert_eq!(
            line,
            format!(r#"action="restart_start" target={id:?} outcome={detail:?}"#),
            "the values are Rust-quoted, id {id:?}"
        );
        assert_eq!(line.lines().count(), 1, "one record per line, id {id:?}");
    }
}

// ── A restart a stop cancels ─────────────────────────────────────────
// `restart` answers once the stop is accepted and starts the service
// again from a thread, after the save that stop makes (the wait,
// [`RESTART_STOP_WAIT`]). A Stop of the same instance, or a newer
// Restart, asked while that thread waits must stand: the gate keeps one
// generation per instance, and the delayed start starts only while the
// generation its restart took is still the current one.

/// The gate is asked by the manager's calls and by the thread of a
/// delayed start, on different threads, so it must cross one.
fn gate_is_send_sync<T: Send + Sync>() {}

/// A restart is current until a stop of that instance makes it stale:
/// the user's Stop stands, the delayed start must not start the service
/// again.
#[test]
fn a_restart_is_current_until_a_stop_makes_it_stale() {
    gate_is_send_sync::<RestartGate>();
    let gate = RestartGate::default();
    let generation = gate.begin("default");
    assert!(
        gate.is_current("default", generation),
        "a restart that began, and was not cancelled, is current"
    );
    gate.cancel("default");
    assert!(
        !gate.is_current("default", generation),
        "a stop of the instance makes the restart that is still waiting \
         stale"
    );
}

/// A newer Restart of the same instance replaces the pending one: only
/// the newest generation is current, so at most one delayed start runs
/// for an instance.
#[test]
fn a_newer_restart_makes_the_one_it_replaces_stale() {
    let gate = RestartGate::default();
    let first = gate.begin("default");
    let second = gate.begin("default");
    assert!(
        !gate.is_current("default", first),
        "the restart a newer one replaces is stale"
    );
    assert!(
        gate.is_current("default", second),
        "the newest restart of the instance is current"
    );
}

/// One instance's stop cancels that instance's restarts only: another
/// instance's pending restart stays current until its own stop.
#[test]
fn each_instance_has_its_own_generation() {
    let gate = RestartGate::default();
    let (default, lan2) = (gate.begin("default"), gate.begin("lan-2"));
    gate.cancel("default");
    assert!(!gate.is_current("default", default), "its own stop");
    assert!(
        gate.is_current("lan-2", lan2),
        "another instance's stop cancels nothing"
    );
    gate.cancel("lan-2");
    assert!(!gate.is_current("lan-2", lan2), "until its own stop");
}

/// The gate travels as an `Arc`: the thread of a delayed start asks the
/// same gate the manager's calls answer, so a stop asked on another
/// thread (a caller served on its own connection) is seen by the thread
/// that is waiting.
#[test]
fn the_gate_shared_across_threads_answers_the_same() {
    let gate = std::sync::Arc::new(RestartGate::default());
    let generation = gate.begin("default");
    let seen = {
        let gate = std::sync::Arc::clone(&gate);
        std::thread::spawn(move || gate.is_current("default", generation))
            .join()
            .expect("thread")
    };
    assert!(
        seen,
        "the thread of a delayed start sees its own restart as current"
    );
    {
        let gate = std::sync::Arc::clone(&gate);
        std::thread::spawn(move || gate.cancel("default"))
            .join()
            .expect("thread");
    }
    assert!(
        !gate.is_current("default", generation),
        "a stop asked on another thread reaches the thread that is waiting"
    );
}

/// The glue is type-checked only, so pin its decisions from its text,
/// narrowly: `instance_main` takes the target from the arguments it
/// spawned llama-server with, saves within the core's one budget on the
/// stop the SCM asked for, and only then kills the child. The save is
/// pinned inside the arm for `End::Stop`: the same needles moved into
/// the arm that watches the child exit on its own would keep this test
/// green while a stop never reaches them. The worker thread, the kill
/// itself and the checkpoint reporting are the glue's, not pinned.
#[test]
fn instance_main_saves_the_snapshots_before_it_kills_the_child() {
    let body = entry_fn("instance_main");
    for call in ["instance_save_target(", "save_all(", "SAVE_BUDGET"] {
        assert!(body.contains(call), "instance_main never uses {call}");
    }
    let kill = body
        .find("child.kill()")
        .expect("instance_main keeps killing the child");
    for call in ["instance_save_target(", "save_all(", "SAVE_BUDGET"] {
        assert!(
            body.find(call).expect("the call") < kill,
            "{call} must come before child.kill(): the snapshots first"
        );
    }
    let stop = body
        .find("End::Stop")
        .expect("instance_main keeps the arm for the SCM's stop");
    for call in ["save_all(", "SAVE_BUDGET"] {
        assert!(
            body.find(call).expect("the call") > stop,
            "{call} must sit in the arm for the SCM's stop, not in the arm \
             that watches the child exit: a stop would skip the save"
        );
    }
}

// ── Which service takes which control ───────────────────────────────
// `register` (the control handler) and `set` (the status report) are
// shared by the instance's service and the manager's own, so the rule
// of what ends a run and of what is accepted must arrive from the
// caller: an instance saves the snapshots on a Preshutdown, the manager
// service must not take it at all. The glue is type-checked only, so the
// routing is pinned from its text, whole-line comments left out: a
// comment naming a needle never greens it. It pins names and wiring in
// the source, not behaviour: it cannot catch a parameter the glue
// ignores once it has it, a call through a path these needles do not
// name, or what the SCM really sends.

/// entry.rs with the whole-line comments left out.
fn entry_code() -> String {
    include_str!("windows/entry.rs")
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of `fn <name>` in entry.rs, from its signature to the brace
/// that closes it at column 0, comments left out. The search starts the
/// line, so a `define_windows_service!` of the same name is not it.
fn entry_fn(name: &str) -> String {
    let entry = entry_code();
    let open = format!("\nfn {name}(");
    let at = entry
        .find(&open)
        .unwrap_or_else(|| panic!("entry.rs has no `{open}`"));
    let body = &entry[at..];
    let end = body
        .find("\n}\n")
        .unwrap_or_else(|| panic!("the end of `fn {name}`"));
    body[..end].to_string()
}

/// The arguments of the first call of `name(...)` in `hay`, up to that
/// call's own closing paren: a nested call is counted, not followed.
fn call_arguments(hay: &str, name: &str) -> String {
    let open = format!("{name}(");
    let at = hay
        .find(&open)
        .unwrap_or_else(|| panic!("`{name}(` is never called:\n{hay}"));
    let rest = &hay[at + open.len()..];
    let mut depth = 1usize;
    for (i, c) in rest.char_indices() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                return rest[..i].to_string();
            }
        }
    }
    panic!("`{name}(` is never closed:\n{hay}");
}

/// How often `hay` names the instance's accept mask. The manager's own
/// mask is a different name that ends with the instance's, so each of
/// its namings is taken back out.
fn instance_mask_asks(hay: &str) -> usize {
    hay.matches("controls_accepted").count() - hay.matches("manager_controls_accepted").count()
}

/// The shared control handler decides with a function it is given, so
/// the two services can route apart; it must not pick one service's rule
/// itself, and it keeps reading the control code it is handed.
#[test]
fn the_control_handler_decides_with_the_function_it_is_given() {
    let body = entry_fn("register");
    let sig = &body[..body.find('{').expect("the body of register")];
    assert!(
        sig.contains("fn(u32)") || sig.contains("Fn(u32)"),
        "register takes no control -> bool function, so one rule is fixed \
             inside it:\n{sig}"
    );
    assert!(
        sig.contains("-> bool"),
        "register's deciding parameter is not control -> bool:\n{sig}"
    );
    assert!(
        !body.contains("ends_instance(") && !body.contains("ends_manager("),
        "register names a service's rule itself, so the manager's handler \
             takes the instance's preshutdown:\n{body}"
    );
    assert!(
        body.contains("raw_service_control_type()"),
        "the handler no longer reads the control code it is sent:\n{body}"
    );
}

/// Each service main hands the handler its own rule: the instance the
/// one that ends on a Preshutdown, the manager the one that ends on a
/// Stop only. entry.rs imports both names, so the pin is the call, not
/// a naming anywhere in the file.
#[test]
fn each_service_main_registers_its_own_rule() {
    let args = call_arguments(&entry_fn("instance_main"), "register");
    assert!(
        args.contains("ends_instance"),
        "instance_main does not register ends_instance: {args}"
    );
    assert!(
        !args.contains("ends_manager"),
        "instance_main registers the manager's rule, so a reboot skips the \
             snapshots: {args}"
    );
    // The manager's main and the observer's are one.
    for main in ["serve_main", "observer_main"] {
        assert!(entry_fn(main).contains("until_stopped("), "{main}");
    }
    let args = call_arguments(&entry_fn("until_stopped"), "register");
    assert!(
        args.contains("ends_manager"),
        "until_stopped does not register ends_manager: {args}"
    );
    assert!(
        !args.contains("ends_instance"),
        "until_stopped registers the instance's rule, so the manager stops \
             while the instances save: {args}"
    );
}

/// The accept mask a running service reports is its caller's: `set`
/// takes it (the mask, or the function that computes it) and never
/// chooses one, `until_stopped` hands over the manager's and `instance_main`
/// the instance's. The mask parameter of `set` must not be named
/// `controls_accepted`: this test reads that name as the instance's rule.
#[test]
fn the_accept_mask_is_the_caller_s() {
    let set = entry_fn("set");
    let sig = &set[..set.find('{').expect("the body of set")];
    let params = call_arguments(sig, "fn set");
    assert!(
        params.split(',').filter(|p| !p.trim().is_empty()).count() > 4,
        "set takes no accept mask, so it reports one rule for both \
             services: {params}"
    );
    assert!(
        !set.contains("controls_accepted("),
        "set chooses the accept mask itself:\n{set}"
    );
    assert!(
        set.contains("controls_accepted:"),
        "set no longer reports a mask to the SCM:\n{set}"
    );
    let manager = entry_fn("until_stopped");
    assert!(
        manager.contains("manager_controls_accepted"),
        "until_stopped never names the manager's accept mask"
    );
    assert_eq!(
        instance_mask_asks(&manager),
        0,
        "until_stopped reports the instance's accept mask"
    );
    let instance = entry_fn("instance_main");
    assert!(
        instance_mask_asks(&instance) > 0,
        "instance_main never names the instance's accept mask"
    );
    assert!(
        !instance.contains("manager_controls_accepted"),
        "instance_main reports the manager's accept mask"
    );
}

// ── The SCM glue (scm.rs) ────────────────────────────────────────────
// scm.rs is cfg(windows): cross-compiled and checked, never run here, so
// its wiring is pinned from its text, whole-line comments left out by
// `scm_code` (as the entry.rs pins do). Trailing comments are kept:
// a required needle spelled in one greens falsely, and a forbidden one
// named in any comment reds, so the glue must not name these needles in
// comments. The pins name code shapes in the source: they cannot catch
// a value that lands in the wrong argument slot, a closure that borrows
// what it may not (the cross target's own check), the record reaching
// the real log file, or what the SCM does.

/// The text of `fn <name>` in scm.rs, from its signature to the brace
/// that closes it (at column 0 for a top-level fn, at column 4 for an
/// impl method), comments left out.
fn scm_fn(name: &str) -> String {
    let code = scm_code();
    let at = [format!("\nfn {name}("), format!("\n    fn {name}(")]
        .into_iter()
        .find_map(|open| code.find(&open))
        .unwrap_or_else(|| panic!("scm.rs has no `fn {name}`"));
    let body = &code[at..];
    let end = [body.find("\n}\n"), body.find("\n    }\n")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or_else(|| panic!("the end of `fn {name}` in scm.rs"));
    body[..end].to_string()
}

/// Where `fn <name>` in scm.rs sets the preshutdown timeout: the text
/// that carries the `ChangeServiceConfig2W` call (the body when it calls
/// it directly, else the body of the scm.rs helper it calls for it) and
/// the call needle that sits in the body.
fn preshutdown_set(name: &str) -> (String, String) {
    let body = scm_fn(name);
    if body.contains("ChangeServiceConfig2W(") {
        return (body, "ChangeServiceConfig2W(".to_string());
    }
    let helpers: Vec<String> = scm_code()
        .lines()
        .filter_map(|l| l.strip_prefix("fn ").and_then(|r| r.split('(').next()))
        .filter(|n| *n != name)
        .map(|n| n.to_string())
        .collect();
    for helper in helpers {
        let call = format!("{helper}(");
        if body.contains(&call) && scm_fn(&helper).contains("ChangeServiceConfig2W(") {
            return (scm_fn(&helper), call);
        }
    }
    panic!(
        "`fn {name}` in scm.rs calls neither ChangeServiceConfig2W \
                nor a helper that does"
    );
}

/// A service the manager creates (start, boot, sync) must carry the
/// preshutdown timeout: the SCM's default is 10 s
/// (SERVICE_PRESHUTDOWN_INFO,
/// learn.microsoft.com/en-us/windows/win32/api/winsvc/ns-winsvc-service_preshutdown_info),
/// far too short for the reboot save. `CreateServiceW`'s `dwAccess` is
/// the access of the handle it returns, so the handle the create hands
/// on needs `SERVICE_CHANGE_CONFIG` for the `ChangeServiceConfig2W` call
/// (learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-createservicew).
#[test]
fn create_sets_the_preshutdown_timeout_on_the_new_service() {
    let body = scm_fn("create");
    let (set, call) = preshutdown_set("create");
    for needle in [
        "ChangeServiceConfig2W(",
        "SERVICE_CONFIG_PRESHUTDOWN_INFO",
        "dwPreshutdownTimeout",
        "preshutdown_timeout_ms",
    ] {
        assert!(
            set.contains(needle),
            "create never sets {needle}: a new instance service keeps \
                 the SCM's short preshutdown default"
        );
    }
    let created = body
        .find("CreateServiceW(")
        .expect("create keeps calling CreateServiceW");
    let set_at = body
        .find(&call)
        .expect("create keeps setting the preshutdown timeout");
    assert!(
        created < set_at,
        "the timeout is set on the handle CreateServiceW returned, \
             after it"
    );
    let args = call_arguments(&body, "CreateServiceW");
    assert!(
        args.contains("access | SERVICE_CHANGE_CONFIG")
            || args.contains("SERVICE_CHANGE_CONFIG | access"),
        "create must OR SERVICE_CHANGE_CONFIG into the access it opens \
             with, so the handle it hands on may call ChangeServiceConfig2W: \
             {args}"
    );
}

/// The sync applies the spec again to every kept service: the
/// preshutdown timeout too, so a service created by an earlier build
/// gets the longer window.
#[test]
fn reconfigure_sets_the_preshutdown_timeout() {
    let body = scm_fn("reconfigure");
    let (set, call) = preshutdown_set("reconfigure");
    for needle in [
        "ChangeServiceConfig2W(",
        "SERVICE_CONFIG_PRESHUTDOWN_INFO",
        "dwPreshutdownTimeout",
        "preshutdown_timeout_ms",
    ] {
        assert!(
            set.contains(needle),
            "reconfigure never sets {needle}: a kept service keeps the \
                 timeout it was created with"
        );
    }
    let config = body
        .find("ChangeServiceConfigW(")
        .expect("reconfigure keeps calling ChangeServiceConfigW");
    let set_at = body
        .find(&call)
        .expect("reconfigure keeps setting the preshutdown timeout");
    assert!(
        config < set_at,
        "the timeout is set on the handle ChangeServiceConfigW retook, \
             after it"
    );
}

/// `start` opens the service, or creates it when it is missing, so it
/// sets the preshutdown timeout on the handle it got: a service created
/// earlier, whose timeout was never set (a create that could not set it,
/// or an install before the timeout existed), would otherwise keep the
/// SCM's short default until the next `sync`. Two parts:
///
/// - the open's access carries `SERVICE_CHANGE_CONFIG`, the access
///   `ChangeServiceConfig2W` needs on the handle (`create` adds it to
///   the handle it returns on its own),
/// - a service that cannot carry the window is still started: starting
///   the instance is what the caller asked for, the window is the reboot
///   path's, so the result is ignored (`let _ =`),
/// - the write names `SERVICE_PRESHUTDOWN_INFO` and lands on the handle
///   the open returned, not on a handle opened for something else.
#[test]
fn start_sets_the_preshutdown_timeout_on_the_service_it_opened() {
    let body = scm_fn("start");
    let (set, call) = preshutdown_set("start");
    for needle in [
        "ChangeServiceConfig2W(",
        "SERVICE_CONFIG_PRESHUTDOWN_INFO",
        "dwPreshutdownTimeout",
    ] {
        assert!(
            set.contains(needle),
            "start never sets {needle}: a service it opens keeps the \
                 SCM's short preshutdown default"
        );
    }
    assert!(
        body.contains("preshutdown_timeout_ms"),
        "start sets no timeout of the spec, so an instance can be left \
             with a window that is not the save's: {body}"
    );
    let set_at = body
        .find(&call)
        .expect("start keeps setting the preshutdown timeout");
    let started = body
        .find("StartServiceW(")
        .expect("start keeps calling StartServiceW");
    assert!(
        set_at < started,
        "the window is set on the handle the open returned, before the \
             service starts"
    );
    let before = body[..set_at].trim_end();
    assert!(
        before.ends_with("let _ ="),
        "a service that cannot carry the window must still start: ignore \
             the result, `let _ = {call}(..)`"
    );
    let args = call_arguments(&body, "open_service");
    let access = body
        .lines()
        .find(|l| l.contains("let access"))
        .unwrap_or_default();
    assert!(
        args.contains("SERVICE_CHANGE_CONFIG") || access.contains("SERVICE_CHANGE_CONFIG"),
        "start opens the service without SERVICE_CHANGE_CONFIG, so the \
             preshutdown change is refused on a service it did not create: \
             {args}"
    );
    assert!(
        set.contains("SERVICE_PRESHUTDOWN_INFO"),
        "the write names no SERVICE_PRESHUTDOWN_INFO: the preshutdown \
             window is set as SERVICE_CONFIG_PRESHUTDOWN_INFO carrying that \
             structure"
    );
    let open_line = body
        .lines()
        .find(|l| l.contains("open_service("))
        .unwrap_or_default();
    let handle = open_line
        .split('=')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_start_matches("let ")
        .trim()
        .to_string();
    assert!(
        !handle.is_empty(),
        "start opens the service to no variable, so the window cannot be \
             pinned to the handle it opened"
    );
    let set_args = call_arguments(&body, call.trim_end_matches('('));
    assert!(
        set_args.contains(&format!("&{handle}")),
        "the window is set on something other than the handle the open \
             returned (`{handle}`): {set_args}"
    );
}

/// The restart answers once the stop is accepted: `stop(id)` stays at
/// the top and its `?` stays, the wait and the start move to a spawned
/// thread (the stop's save can run to the whole budget, ARCHITECTURE.md
/// "Budget"). The delayed start waits its engine's `restart_stop_wait`,
/// not the old 30 s, and a failed start records one line, built by
/// `restart_failure_line`, on the log of who acted.
#[test]
fn restart_answers_once_the_stop_is_accepted() {
    let body = scm_fn("restart");
    let stop = body
        .find("stop(engine, id)")
        .expect("restart keeps asking for the stop first");
    let spawn = body.find("thread::spawn").expect(
        "the wait and the start must move to a spawned thread: \
                     restart must answer once the stop is accepted",
    );
    assert!(
        stop < spawn,
        "the stop must be asked, and accepted, before restart answers"
    );
    for call in [
        "restart_stop_wait(",
        ".start(",
        ".record(",
        "restart_failure_line(",
    ] {
        assert!(
            body.find(call).is_some_and(|at| at > spawn),
            "{call} must be used on the spawned side of restart, after \
                 thread::spawn"
        );
    }
    assert!(
        !body.contains("STOP_WAIT"),
        "restart still waits with the old 30 s STOP_WAIT"
    );
}

/// The delayed start's failure must reach the log of who acted:
/// `ScmService` is given that log as an `Arc` the spawned closure can
/// clone and record through (`ActionLog`, `manager/service.rs`).
#[test]
fn the_scm_service_is_given_the_action_log() {
    let code = scm_code();
    assert!(
        code.contains("fn with_log("),
        "ScmService has no with_log setter: the delayed start's failure \
             has no log to record on"
    );
    assert!(
        code.contains("dyn ActionLog"),
        "the log is not an Arc<dyn ActionLog + Send + Sync> the closure \
             can own across the thread"
    );
}

/// The gate lives in the glue: `ScmService` holds it as an `Arc`, so
/// every clone of it (the one the delayed start owns, the one the
/// manager calls) asks and raises the same generations.
#[test]
fn the_scm_service_holds_the_gate_the_delayed_start_asks() {
    let code = scm_code();
    assert!(
        code.contains("Arc<RestartGate>"),
        "ScmService holds no Arc<RestartGate>: the thread of a delayed \
             start has no gate to ask, and a stop on another clone of the \
             service would cancel nothing"
    );
}

/// A stop raises the instance's generation, and does it before the stop
/// is asked of the SCM: the thread of a delayed start starts the service
/// as soon as the status is no longer active, so a generation raised
/// after `ControlService` returns can arrive after that start.
#[test]
fn stop_cancels_the_pending_restart_of_its_instance() {
    let body = scm_fn("stop");
    let cancel = body
        .find(".cancel(")
        .expect("stop cancels the restart of its instance that is waiting");
    let control = body
        .find(".ask_stop(")
        .expect("stop keeps asking the SCM for the stop");
    let ask = scm_fn("ask_stop");
    assert!(
        ask.contains("ControlService(") && ask.contains("SERVICE_CONTROL_STOP"),
        "ask_stop no longer asks the SCM for the stop:\n{ask}"
    );
    assert!(
        !ask.contains(".gate."),
        "ask_stop is the restart's stop too: it must leave the gate alone"
    );
    assert!(
        cancel < control,
        "the generation goes up before the stop is asked, so the thread \
             that is waiting is stale by the time it sees the service stop"
    );
    let args = call_arguments(&body, ".cancel");
    assert!(
        args.contains("id"),
        "stop cancels the pending restart of an id that is not its own: \
             {args}"
    );
}

/// The text before a call, with the call's receiver (`scm.gate`) taken
/// off, so what is left is the construct the call sits in.
fn without_receiver(text: &str) -> &str {
    let mut rest = text.trim_end();
    loop {
        let no_ident = rest.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
        if no_ident.len() < rest.len() {
            rest = no_ident.trim_end();
        }
        match rest.strip_suffix('.') {
            Some(before_dot) => rest = before_dot.trim_end(),
            None => break,
        }
    }
    rest
}

/// The restart takes its generation from the gate before its stop (it is
/// pending from then on), so that stop is one that does not cancel, and
/// before the thread is spawned; the delayed
/// start asks the gate, as the condition of the start, before it starts.
/// The generation it asks about is the one that restart took.
#[test]
fn the_delayed_start_checks_its_generation_before_it_starts() {
    let body = scm_fn("restart");
    let stop = body
        .find(".ask_stop(")
        .expect("restart keeps asking for the stop first");
    let begin = body
        .find(".begin(")
        .expect("restart takes a generation from the gate");
    let spawn = body
        .find("thread::spawn")
        .expect("the wait and the start stay on a spawned thread");
    assert!(begin < stop, "pending from before the stop is asked");
    assert!(
        !body.contains("self.stop(") && !body.contains(".cancel("),
        "a cancel after `begin` makes the restart's own generation stale"
    );
    assert!(
        begin < spawn,
        "the generation is taken before the thread is spawned, and owned \
             by it"
    );
    let current = body
        .find(".is_current(")
        .expect("the delayed start asks the gate before it starts");
    let start = body
        .find(".start(")
        .expect("the delayed start keeps starting the service");
    assert!(
        current < start,
        "the gate is asked after the start: a stop asked during the wait \
             would be undone"
    );
    let guard = without_receiver(&body[..current]);
    assert!(
        guard.ends_with("if") || guard.ends_with("if !"),
        "the gate's answer must be the condition of the start, not a \
             value computed and left: {guard}"
    );
    let between = &body[current..start];
    assert!(
        between.matches(';').count() <= 1 && !between.contains(".record("),
        "nothing but the guard's own return sits between the gate's \
             answer and the start: {between}"
    );
    let line = body
        .lines()
        .find(|l| l.contains(".begin("))
        .expect("the begin call");
    let names: Vec<String> = line
        .split('=')
        .next()
        .unwrap_or_default()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty() && *w != "let")
        .map(|w| w.to_string())
        .collect();
    let begin_args = call_arguments(&body, ".begin");
    let asked = call_arguments(&body, ".is_current");
    assert!(
        names
            .iter()
            .any(|n| asked.contains(n) && !begin_args.contains(n)),
        "the generation the delayed start asks about is not the one this \
             restart took: begin's result must be bound and carried into the \
             thread (begin {begin_args:?}, asked {asked:?})"
    );
}

/// M8: `run_manager` spawns the re-key loop after `start_up` and its render
/// report, guarded by `rekey_failed()`; the spawn does not run it inline, since
/// `pipe_server::serve` never returns.
#[test]
fn m8_run_manager_spawns_the_rekey_after_start_up() {
    let body = entry_fn("run_manager");
    let start = body.find("start_up()").expect("start_up is called");
    let guard = start
        + body[start..]
            .find("rekey_failed()")
            .expect("no rekey_failed() guard after start_up");
    let spawn = guard
        + body[guard..]
            .find("spawn(")
            .expect("no spawn after the guard");
    let call = spawn
        + body[spawn..]
            .find("rekey_")
            .expect("the loop is not spawned");
    assert!(call > spawn, "{body}");
}

/// GW2b2: the gateway's service SID is the rule's SID of
/// `NT SERVICE\private-ai-gateway` (the design's constant), and only the connection
/// of that SID is the gateway, the bff's not. Plain, so it runs on every OS.
#[test]
fn gw2d_the_gateway_s_connection_is_the_gateway_by_its_service_sid() {
    let sid = service_sid("private-ai-gateway");
    assert_eq!(
        sid, "S-1-5-80-2204959170-1039471563-1536988270-1261409399-75162194",
        "GW2b2: the SID the design names for NT SERVICE\\private-ai-gateway"
    );
    let mut groups = common();
    groups.push(group("S-1-5-6", 0x7));
    groups.push(group("S-1-5-80-0", 0x7));
    let gateway = TokenFacts::from_groups(&sid, &groups, Some(PAI));
    assert!(
        TokenAuthority::with_caller(gateway, |c| TokenAuthority.is_gateway(c)),
        "GW2b2: the gateway's connection is the gateway"
    );
    assert!(
        !TokenAuthority::with_caller(bff_facts(), |c| TokenAuthority.is_gateway(c)),
        "GW2b2: the bff's connection is not the gateway"
    );
}

// ── NS5b: bff.ini's DACL when the manager replaces the file ──────────
// The MSI gives bff.ini its own protected DACL (installer\private-ai-framework.wxs,
// `BffIni`); `pai web` reads the address as a plain user, so a replacement by the
// manager must keep a read for users and the services. The pins below read the
// MSI source itself, so the two cannot drift apart.

/// The SDDL the MSI gives `BffIni`, read from the installer's source.
fn msi_bff_ini_sddl() -> &'static str {
    const WXS: &str = include_str!("../../../../installer/private-ai-framework.wxs");
    let at = WXS
        .find("Id=\"BffIni\"")
        .expect("the BffIni file in the MSI source");
    let tail = &WXS[at..];
    let start = tail.find("Sddl=\"").expect("BffIni's Sddl") + "Sddl=\"".len();
    let rest = &tail[start..];
    &rest[..rest.find('"').expect("the end of BffIni's Sddl")]
}

/// NS5b, day-one guard: the MSI's DACL for bff.ini is protected (nothing
/// inherited), gives SYSTEM and Administrators full control, and gives users and
/// the services read and nothing else.
#[test]
fn ns5b_the_msi_dacl_of_bff_ini_is_protected_and_read_only_for_users_and_services() {
    let sddl = msi_bff_ini_sddl();
    assert!(
        sddl.starts_with("D:P"),
        "protected, nothing inherited: {sddl:?}"
    );
    let got = aces(sddl);
    let got: Vec<(&str, &str, &str, &str)> = got
        .iter()
        .map(|(t, f, r, who)| (t.as_str(), f.as_str(), r.as_str(), who.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("A", "", "FA", "SY"),
            ("A", "", "FA", "BA"),
            ("A", "", "0x1200a9", "BU"),
            ("A", "", "0x1200a9", "S-1-5-80-0"),
        ],
        "{sddl:?}"
    );
}

/// NS5b: the SDDL the manager gives bff.ini (`BFF_INI_SDDL`, the one its Windows
/// create and replace use) is the MSI's own, so a file the manager makes has the
/// rights the installer's file has.
#[test]
fn ns5b_the_manager_uses_the_msis_dacl_for_bff_ini() {
    assert_eq!(BFF_INI_SDDL, msi_bff_ini_sddl());
}

/// NS5b, Windows only: whether an access mask grants the read `pai web` needs
/// (FILE_GENERIC_READ, 0x120089), from the hex mask or the SDDL alias.
#[cfg(windows)]
fn grants_read(rights: &str) -> bool {
    match rights.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16)
            .map(|bits| bits & 0x0012_0089 == 0x0012_0089)
            .unwrap_or(false),
        None => rights == "FR" || rights == "FA",
    }
}

/// NS5b, Windows only: the DACL of `path` as SDDL, read back from the file.
#[cfg(windows)]
fn sddl_of(path: &std::path::Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut sd = std::ptr::null_mut();
    let mut text = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `wide` is NUL-terminated and lives across the call; the out
    // pointers are written by the API and freed with LocalFree below.
    unsafe {
        let status = GetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        );
        assert_eq!(status, ERROR_SUCCESS, "GetNamedSecurityInfoW on {path:?}");
        let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            &mut len,
        );
        assert_ne!(
            ok, 0,
            "ConvertSecurityDescriptorToStringSecurityDescriptorW"
        );
        let n = (0..).take_while(|&i| *text.add(i) != 0).count();
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text as _);
        LocalFree(sd as _);
        out
    }
}

/// NS5b, Windows only, failure path: a replacement whose source is not there
/// is an error, and the target keeps its text.
#[cfg(windows)]
#[test]
fn ns5b_a_replace_from_a_missing_source_is_an_error_and_the_target_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("bff.ini");
    let text = "[Bff]\nListen = 127.0.0.1:23601\n";
    std::fs::write(&target, text).unwrap();
    let missing = dir.path().join("bff.ini.tmp");
    assert!(super::protected_file::replace_existing(&missing, &target).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), text);
}

/// NS5b, Windows only, failure path: a replacement with no target to replace
/// is an error; nothing is created at the target's name.
#[cfg(windows)]
#[test]
fn ns5b_a_replace_of_a_missing_target_is_an_error_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = dir.path().join("bff.ini.tmp");
    std::fs::write(&tmp, "[Bff]\nListen = 127.0.0.1:23611\n").unwrap();
    let target = dir.path().join("bff.ini");
    assert!(super::protected_file::replace_existing(&tmp, &target).is_err());
    assert!(!target.exists());
}

/// NS5b, Windows only: a bff.ini replaced by the manager keeps the DACL it had
/// (the MSI's): protected, users and the services read it, and no other trustee
/// gets an ACE. The replacement is written with an inherited DACL on purpose, so
/// the test shows the target's rights survive, not the source's.
#[cfg(windows)]
#[test]
fn ns5b_a_replaced_bff_ini_keeps_the_dacl_the_msi_gave_it() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("bff.ini");
    let mut old = super::protected_file::create_new(&target, BFF_INI_SDDL).unwrap();
    old.write_all(b"[Bff]\nListen = 127.0.0.1:23601\n").unwrap();
    drop(old);
    let tmp = dir.path().join("bff.ini.tmp");
    let new_text = "[Bff]\nListen = 127.0.0.1:23611\n";
    std::fs::write(&tmp, new_text).unwrap();

    super::protected_file::replace_existing(&tmp, &target).unwrap();

    assert_eq!(std::fs::read_to_string(&target).unwrap(), new_text);
    let dacl = sddl_of(&target);
    assert!(dacl.starts_with("D:P"), "still protected: {dacl}");
    let got = aces(&dacl);
    for who in ["BU", "S-1-5-80-0"] {
        assert!(
            got.iter()
                .any(|(t, f, r, w)| t == "A" && !f.contains('I') && w == who && grants_read(r)),
            "{who} reads bff.ini: {dacl}"
        );
    }
    for (_, _, _, who) in &got {
        assert!(
            matches!(who.as_str(), "SY" | "BA" | "BU" | "S-1-5-80-0"),
            "no other trustee on bff.ini: {dacl}"
        );
    }
}

// ── AU4: the group `pai-automation` and the right `tune` ────────────

/// The SID of the local group `pai-automation` in these tests.
const AUTOMATION: &str = "S-1-5-21-1-2-3-1102";

fn automation_facts(groups: &[TokenGroup], found: Option<&str>) -> TokenFacts {
    TokenFacts::from_groups_with_automation(USER, groups, Some(PAI), found)
}

#[test]
fn au4_the_group_is_named_pai_automation() {
    assert_eq!(AUTOMATION_GROUP, "pai-automation");
}

/// A member gets `control` and `tune`, never `configure`.
#[test]
fn au4_a_pai_automation_member_may_control_and_tune_but_not_configure() {
    let mut groups = common();
    groups.push(group(AUTOMATION, 0x7));
    let f = automation_facts(&groups, Some(AUTOMATION));
    assert!(f.automation_member, "{f:?}");
    assert!(!f.pai_member && !f.interactive && !f.admin_member, "{f:?}");
    assert!(allowed(&f, Action::Control), "{f:?}");
    assert!(allowed(&f, Action::Tune), "{f:?}");
    assert!(!allowed(&f, Action::Configure), "{f:?}");
}

/// Nobody else gets `tune` by being interactive or an administrator.
#[test]
fn au4_tune_is_refused_to_an_interactive_user_an_administrator_and_a_stranger() {
    for f in [
        facts(true, false, false),
        facts(false, true, false),
        facts(true, true, false),
        facts(false, false, false),
    ] {
        assert!(!allowed(&f, Action::Tune), "{f:?}");
    }
}

/// `pai` and LocalSystem keep `tune` (polkit gives `pai` AUTH_SELF_KEEP).
#[test]
fn au4_a_pai_member_and_local_system_may_tune() {
    assert!(allowed(&facts(false, false, true), Action::Tune));
    let system = TokenFacts::from_groups("S-1-5-18", &[], Some(PAI));
    assert!(allowed(&system, Action::Tune), "{system:?}");
}

/// A token holding the SID is not a member when the lookup found no such
/// group, when the entry is deny-only, or when it is another group's SID.
#[test]
fn au4_membership_needs_the_looked_up_sid_enabled_and_not_deny_only() {
    let mut groups = common();
    groups.push(group(AUTOMATION, 0x7));
    assert!(!automation_facts(&groups, None).automation_member);
    assert!(!automation_facts(&groups, Some("S-1-5-21-1-2-3-9999")).automation_member);
    let mut deny = common();
    deny.push(group(AUTOMATION, 0x10)); // deny-only, ENABLED clear
    assert!(!automation_facts(&deny, Some(AUTOMATION)).automation_member);
    let mut enabled_deny = common();
    enabled_deny.push(group(AUTOMATION, 0x17)); // ENABLED (0x4) plus deny-only (0x10)
    assert!(!automation_facts(&enabled_deny, Some(AUTOMATION)).automation_member);
    let mut off = common();
    off.push(group(AUTOMATION, 0x0)); // not enabled
    assert!(!automation_facts(&off, Some(AUTOMATION)).automation_member);
}

/// The ACE: the client's rights (never create-instance), after the `NU`
/// deny, once, and the base list unchanged when the group is not found.
#[test]
fn au4_the_pipe_sddl_gives_the_group_the_client_s_rights_after_the_deny() {
    let sddl = pipe_sddl(Some(AUTOMATION));
    let list = aces(&sddl);
    assert_eq!(
        list.first(),
        Some(&("D".into(), "".into(), "GA".into(), "NU".into())),
        "{sddl:?}"
    );
    let mine: Vec<_> = list.iter().filter(|a| a.3 == AUTOMATION).collect();
    assert_eq!(mine.len(), 1, "{sddl:?}");
    let (kind, flags, rights, _) = mine[0];
    assert_eq!((kind.as_str(), flags.as_str()), ("A", ""));
    let mask = u32::from_str_radix(rights.trim_start_matches("0x"), 16).expect("hex rights");
    assert_eq!(mask, CLIENT_ACCESS, "{sddl:?}");
    assert_eq!(mask & 0x4, 0, "FILE_CREATE_PIPE_INSTANCE: {sddl:?}");
    let base: Vec<_> = list.iter().filter(|a| a.3 != AUTOMATION).cloned().collect();
    assert_eq!(base, aces(PIPE_SDDL), "the other ACEs are unchanged");
}

#[test]
fn au4_the_pipe_sddl_without_the_sid_is_the_base_one() {
    assert_eq!(pipe_sddl(None), PIPE_SDDL);
}

/// Text pins on the Win32 side (compiled on Windows only): the SID is looked
/// up by name for each connection and again when the pipe is built, and the
/// descriptor comes from `pipe_sddl`, not the constant.
#[test]
fn au4_the_pipe_server_looks_the_group_up_and_builds_the_descriptor_from_it() {
    let src = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/manager/windows/pipe_server.rs"),
    )
    .expect("pipe_server.rs");
    let prod = &src[..src.find("\n#[cfg(test)]").unwrap_or(src.len())];
    let serve = &prod[prod.find("pub fn serve(").expect("fn serve")..];
    let serve = &serve[..serve.find("\n}\n").expect("end of serve")];
    assert!(serve.contains("pipe_sddl("), "serve:\n{serve}");
    assert!(
        serve.contains("AUTOMATION_GROUP") && serve.contains("group_sid("),
        "serve does not look the group's SID up:\n{serve}"
    );
    assert!(
        !serve.contains("from_sddl(PIPE_SDDL)"),
        "serve still uses the constant:\n{serve}"
    );
    let cf = &prod[prod.find("fn client_facts(").expect("fn client_facts")..];
    let cf = &cf[..cf.find("\n}\n").expect("end of client_facts")];
    assert!(
        cf.contains("AUTOMATION_GROUP") && cf.contains("from_groups_with_automation("),
        "client_facts:\n{cf}"
    );
}

// ── S10c: a Strata instance's service and folders ───────────────────
// ARCHITECTURE.md, "Strata on Windows", decisions 2 and 3.

#[test]
fn s10c_1_the_service_name_follows_the_engine() {
    assert_eq!(
        service_name(Engine::Strata, "lan-2").as_deref(),
        Some("strata_lan-2")
    );
    assert_eq!(
        service_name(Engine::LlamaCpp, "lan-2").as_deref(),
        Some("llama.cpp_lan-2")
    );
    for bad in ["", "Upper", "../x", "a b", r"a\b"] {
        assert_eq!(service_name(Engine::Strata, bad), None, "{bad:?}");
        assert_eq!(service_spec(Engine::Strata, bad, Path::new(EXE)), None);
    }
}

#[test]
fn s10c_2_a_service_reads_back_only_for_its_own_engine() {
    assert_eq!(
        instance_of_service(Engine::Strata, "STRATA_LAN-2").as_deref(),
        Some("lan-2")
    );
    for name in [
        "llama.cpp_lan-2",
        "strata",
        "strata_",
        "strata_Bad_id",
        "stratagem_a",
    ] {
        assert_eq!(instance_of_service(Engine::Strata, name), None, "{name}");
    }
    assert_eq!(instance_of_service(Engine::LlamaCpp, "strata_a"), None);
}

/// Its own virtual account, `run-instance strata <id>` under a quoted executable, demand
/// start, and the 360 s preshutdown of decision 6.
#[test]
fn s10c_3_a_strata_service_is_its_own() {
    let spec = service_spec(Engine::Strata, "lan-2", Path::new(EXE)).expect("a valid id");
    assert_eq!(spec.name, "strata_lan-2");
    assert_eq!(spec.account, r"NT SERVICE\strata_lan-2");
    assert_eq!(spec.arguments, ["run-instance", "strata", "lan-2"]);
    assert_eq!(
        crate::manager::parse_args(&spec.arguments),
        Ok(crate::manager::ManagerCommand::RunStrata("lan-2".into()))
    );
    assert_eq!(
        image_path(&spec),
        r#""C:\Program Files\private-ai\bin\pai-manager.exe" run-instance strata lan-2"#
    );
    assert_eq!(spec.start_type, SERVICE_DEMAND_START);
    assert_eq!(spec.service_type, SERVICE_WIN32_OWN_PROCESS);
    assert_eq!(spec.preshutdown_timeout_ms, 360_000);
    assert!(spec.display_name.contains("lan-2"), "{}", spec.display_name);
    assert!(
        !spec.display_name.contains("llama.cpp"),
        "{}",
        spec.display_name
    );
}

fn s10c_ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn s10c_4_each_engine_s_plan_leaves_the_other_s_services_alone() {
    let services = s10c_ids(&["llama.cpp_a", "llama.cpp_old", "strata_c", "Spooler"]);
    assert_eq!(
        service_plan(Engine::LlamaCpp, &s10c_ids(&["a"]), &services),
        ServicePlan {
            keep: s10c_ids(&["a"]),
            delete: s10c_ids(&["old"]),
            ..ServicePlan::default()
        }
    );
    assert_eq!(
        service_plan(Engine::Strata, &s10c_ids(&["b"]), &services),
        ServicePlan {
            create: s10c_ids(&["b"]),
            delete: s10c_ids(&["c"]),
            ..ServicePlan::default()
        }
    );
    // The uninstall's empty list deletes its own engine's services only.
    assert_eq!(
        service_plan(Engine::Strata, &[], &services),
        ServicePlan {
            delete: s10c_ids(&["c"]),
            ..ServicePlan::default()
        }
    );
}

#[test]
fn s10c_5_a_record_that_names_instances_is_synced() {
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        assert_eq!(
            record_sync(engine, Ok(s10c_ids(&["a", "b"]))),
            RecordSync::Sync(s10c_ids(&["a", "b"])),
            "{engine:?}"
        );
    }
}

#[test]
fn s10c_6_an_unreadable_record_plans_nothing_and_is_reported() {
    use std::io::ErrorKind;
    for engine in [Engine::LlamaCpp, Engine::Strata] {
        assert_eq!(
            record_sync(engine, Err(ErrorKind::PermissionDenied.into())),
            RecordSync::Report(ErrorKind::PermissionDenied),
            "{engine:?}"
        );
    }
    // llama.cpp's record is shipped, so its absence and its emptiness stay reported.
    assert_eq!(
        record_sync(Engine::LlamaCpp, Err(ErrorKind::NotFound.into())),
        RecordSync::Report(ErrorKind::NotFound)
    );
    assert_eq!(
        record_sync(Engine::LlamaCpp, Ok(Vec::new())),
        RecordSync::Report(ErrorKind::InvalidData)
    );
}

#[test]
fn s10c_7_a_missing_or_empty_strata_record_deletes_nothing() {
    assert_eq!(
        record_sync(Engine::Strata, Err(std::io::ErrorKind::NotFound.into())),
        RecordSync::Nothing,
        "a missing Strata record is no error"
    );
    assert!(
        !matches!(
            record_sync(Engine::Strata, Ok(Vec::new())),
            RecordSync::Sync(_)
        ),
        "an empty list synced deletes every strata_ service"
    );
}

/// The rights a `rights` field of an ACE grants, from hex or the file aliases.
fn s10c_mask(rights: &str) -> u32 {
    match rights.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).expect("a hex mask"),
        None => match rights {
            "FA" => 0x001f_01ff,
            "FR" => 0x0012_0089,
            "FRFX" => 0x0012_00a9,
            other => panic!("rights {other:?}: write them as FA, FR, FRFX or hex"),
        },
    }
}

#[derive(Clone, Copy, Debug)]
enum Grant {
    Full,
    Read,
    Modify,
}

/// `sddl` is protected and holds exactly one inheritable allow ACE per trustee of `wanted`.
fn s10c_assert_dacl(sddl: &str, wanted: &[(&str, Grant)]) {
    assert!(sddl.starts_with("D:P"), "protected: {sddl}");
    let got = aces(sddl);
    let mut trustees: Vec<&str> = got.iter().map(|(_, _, _, who)| who.as_str()).collect();
    trustees.sort_unstable();
    let mut names: Vec<&str> = wanted.iter().map(|(who, _)| *who).collect();
    names.sort_unstable();
    assert_eq!(trustees, names, "{sddl}");
    for (who, grant) in wanted {
        let (kind, flags, rights, _) = got.iter().find(|a| a.3 == *who).expect("the trustee");
        assert_eq!(kind, "A", "{who}: {sddl}");
        assert!(
            flags.contains("OI") && flags.contains("CI"),
            "{who}: files and folders inherit: {sddl}"
        );
        assert!(
            !flags.contains("IO") && !flags.contains("NP"),
            "{who}: the folder itself and all below: {sddl}"
        );
        let mask = s10c_mask(rights);
        match grant {
            Grant::Full => assert_eq!(mask, 0x001f_01ff, "{who} full: {sddl}"),
            Grant::Modify => assert_eq!(mask, 0x0013_01bf, "{who} modify: {sddl}"),
            Grant::Read => {
                assert_eq!(mask & 0x0012_0089, 0x0012_0089, "{who} reads: {sddl}");
                // No data, attribute, delete, DACL or owner write.
                assert_eq!(mask & 0x000d_0156, 0, "{who} only reads: {sddl}");
            }
        }
    }
}

const S10C_SERVICES: &str = "S-1-5-80-0";

#[test]
fn s10c_8_config_and_state_give_users_nothing_and_services_read() {
    for sddl in [STRATA_CONFIG_SDDL, STRATA_STATE_SDDL] {
        s10c_assert_dacl(
            sddl,
            &[
                ("SY", Grant::Full),
                ("BA", Grant::Full),
                (S10C_SERVICES, Grant::Read),
            ],
        );
    }
}

#[test]
fn s10c_9_logs_let_services_modify_and_users_read() {
    s10c_assert_dacl(
        STRATA_LOGS_SDDL,
        &[
            ("SY", Grant::Full),
            ("BA", Grant::Full),
            (S10C_SERVICES, Grant::Modify),
            ("BU", Grant::Read),
        ],
    );
}

/// The render `run@<id>.json` names the program the server starts: no other service may write it,
/// nor read the folder.
#[test]
fn s10c_10_an_instance_s_state_is_its_own_account_s() {
    let sid = service_sid("strata_lan-2");
    s10c_assert_dacl(
        &strata_instance_state_sddl(&sid),
        &[
            ("SY", Grant::Full),
            ("BA", Grant::Full),
            (&sid, Grant::Modify),
        ],
    );
}

fn s10c_dirs(root: &Path) -> pai_core::paths::WindowsStrataDirs {
    pai_core::paths::windows_strata_dirs(root)
}

/// The folders a pass asked, with their rules, and the ones it reports failed.
type S10cAsked = Vec<(PathBuf, String)>;
type S10cFailed = Vec<(PathBuf, std::io::ErrorKind)>;

/// Runs the pass, recording each folder asked; `fail` is the folder that refuses.
fn s10c_secure(
    installed: bool,
    dirs: &pai_core::paths::WindowsStrataDirs,
    fail: Option<&Path>,
) -> (S10cAsked, S10cFailed) {
    let mut asked = Vec::new();
    let failed = secure_strata_folders(installed, dirs, &mut |path, sddl| {
        asked.push((path.to_path_buf(), sddl.to_string()));
        if Some(path) == fail {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    });
    asked.sort();
    (asked, failed)
}

#[test]
fn s10c_11_every_pass_sets_each_folder_s_rule_even_when_the_folder_is_there() {
    let root = tempfile::tempdir().unwrap();
    let dirs = s10c_dirs(root.path());
    // `config` as a save under S10b left it: already there.
    std::fs::create_dir_all(&dirs.config).unwrap();
    let mut wanted = vec![
        (dirs.config.clone(), STRATA_CONFIG_SDDL.to_string()),
        (dirs.logs.clone(), STRATA_LOGS_SDDL.to_string()),
        (dirs.state.clone(), STRATA_STATE_SDDL.to_string()),
    ];
    wanted.sort();
    for pass in 1..=2 {
        let (asked, failed) = s10c_secure(true, &dirs, None);
        assert_eq!(asked, wanted, "pass {pass}");
        assert_eq!(failed, [], "pass {pass}");
    }
}

#[test]
fn s10c_12_a_folder_that_refuses_is_reported_and_the_others_are_still_set() {
    let dirs = s10c_dirs(Path::new("any"));
    let (asked, failed) = s10c_secure(true, &dirs, Some(&dirs.config));
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert_eq!(
        failed,
        [(dirs.config.clone(), std::io::ErrorKind::PermissionDenied)]
    );
}

#[test]
fn s10c_13_a_node_without_strata_gets_no_folder() {
    let dirs = s10c_dirs(Path::new("any"));
    let (asked, failed) = s10c_secure(false, &dirs, None);
    assert_eq!((asked, failed), (Vec::new(), Vec::new()));
    // The control: with Strata the same pass asks.
    assert!(!s10c_secure(true, &dirs, None).0.is_empty());
}

/// A service control that records what it is asked and fails the step named `fail`.
#[derive(Default)]
struct S10cSteps {
    asked: Vec<String>,
    fail: &'static str,
}

impl S10cSteps {
    fn answer(&mut self, step: &str, what: String) -> Result<(), ServiceError> {
        self.asked.push(format!("{step} {what}"));
        if self.fail == step {
            return Err(ServiceError(step.into()));
        }
        Ok(())
    }
}

const S10C_SID: &str = "S-1-5-80-1-2-3-4-5";

impl StrataSteps for S10cSteps {
    fn create_service(&mut self, spec: &ServiceSpec) -> Result<(), ServiceError> {
        self.answer("create", spec.name.clone())
    }
    fn account_sid(&mut self, account: &str) -> Result<String, ServiceError> {
        self.answer("sid", account.into()).map(|()| S10C_SID.into())
    }
    fn secure_folder(&mut self, path: &Path, sddl: &str) -> Result<(), ServiceError> {
        self.answer("folder", format!("{} {sddl}", path.display()))
    }
}

fn s10c_ready(fail: &'static str) -> (Vec<String>, Result<(), ServiceError>) {
    let spec = service_spec(Engine::Strata, "lan-2", Path::new(EXE)).expect("a valid id");
    let mut steps = S10cSteps {
        fail,
        ..Default::default()
    };
    let answer = ready_strata_instance(&spec, Path::new("state-of-lan-2"), &mut steps);
    (steps.asked, answer)
}

/// The account resolves once its service exists, and the folder is there before any start.
#[test]
fn s10c_14_the_service_is_made_then_its_state_folder_for_its_account() {
    let (asked, answer) = s10c_ready("");
    assert_eq!(answer, Ok(()));
    assert_eq!(
        asked,
        [
            "create strata_lan-2".to_string(),
            r"sid NT SERVICE\strata_lan-2".to_string(),
            format!(
                "folder state-of-lan-2 {}",
                strata_instance_state_sddl(S10C_SID)
            ),
        ]
    );
}

#[test]
fn s10c_15_a_step_that_fails_stops_there_and_is_the_answer() {
    for (fail, steps) in [("create", 1), ("sid", 2), ("folder", 3)] {
        let (asked, answer) = s10c_ready(fail);
        assert_eq!(answer, Err(ServiceError(fail.into())), "{fail}");
        assert_eq!(asked.len(), steps, "{fail}: {asked:?}");
    }
}

/// `scm.rs` and `entry.rs` are `cfg(windows)`: their wiring is pinned from their text (the CI
/// runs them on a CRLF checkout too).
fn s10c_source(text: &str) -> String {
    text.replace("\r\n", "\n")
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// An instance made before its service existed, or under S10b, can be removed: the manager's
/// remove asks `status` then `remove`, which must not answer `not-on-this-os`.
#[test]
fn s10c_16_the_scm_answers_for_a_strata_instance_instead_of_refusing_it() {
    let scm = s10c_source(include_str!("windows/scm.rs"));
    for name in ["status", "remove", "stop", "boot_enabled"] {
        let open = format!("\n    fn {name}(&self, engine: Engine, id: &str)");
        let at = scm.find(&open).unwrap_or_else(|| panic!("fn {name}"));
        let body = &scm[at..];
        let body = &body[..body.find("\n    }\n").expect("its end")];
        assert!(
            !body.contains("llama_only"),
            "{name} refuses Strata:\n{body}"
        );
    }
    assert!(
        scm.contains("ready_strata_instance("),
        "a Strata service is made with its state folder"
    );
}

#[test]
fn s10c_17_the_manager_s_start_secures_the_folders_then_syncs_each_engine() {
    let entry = s10c_source(include_str!("windows/entry.rs"));
    let run = &entry[entry.find("\nfn run_manager(").expect("run_manager")..];
    let run = &run[..run.find("\n}\n").expect("its end")];
    for needle in [
        "secure_strata_folders(",
        "secure_folder",
        "record_sync(",
        "Engine::Strata",
    ] {
        assert!(run.contains(needle), "`{needle}` is never in:\n{run}");
    }
    assert!(
        run.find("secure_strata_folders(") < run.find("sync("),
        "{run}"
    );
}

// The Windows CI runs what follows: the real NTFS and the real SCM (an elevated runner).

/// A folder a save made with inherited rights, users reading it, gets the rule's DACL, and so
/// does the file already in it.
#[cfg(windows)]
#[test]
fn s10c_20_a_folder_that_inherited_users_read_loses_it() {
    let root = tempfile::tempdir().unwrap();
    let grant = std::process::Command::new("icacls")
        .arg(root.path())
        .args(["/grant", "*S-1-5-32-545:(OI)(CI)RX"])
        .output()
        .expect("icacls");
    assert!(grant.status.success(), "{grant:?}");
    let config = root.path().join("config");
    std::fs::create_dir(&config).unwrap();
    let file = config.join("models.ini");
    std::fs::write(&file, "[a]\n").unwrap();
    assert!(
        sddl_of(&config).contains(";BU)"),
        "the control: users read it"
    );

    super::folders::secure_folder(&config, STRATA_CONFIG_SDDL).unwrap();

    let folder = sddl_of(&config);
    assert!(folder.starts_with("D:P"), "{folder}");
    assert!(!folder.contains(";BU)"), "{folder}");
    let held = sddl_of(&file);
    assert!(!held.contains(";BU)"), "the file inside: {held}");
    assert!(held.contains(S10C_SERVICES), "services read it: {held}");
}

#[cfg(windows)]
#[test]
fn s10c_21_a_missing_folder_is_made_with_its_rule_and_a_bad_path_is_an_error() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("strata").join("state");
    super::folders::secure_folder(&state, STRATA_STATE_SDDL).unwrap();
    assert!(state.is_dir());
    assert!(sddl_of(&state).starts_with("D:P"), "{}", sddl_of(&state));
    let file = root.path().join("a-file");
    std::fs::write(&file, "x").unwrap();
    assert!(super::folders::secure_folder(&file.join("state"), STRATA_STATE_SDDL).is_err());
}

/// Takes the service away when the test ends, failed or not.
#[cfg(windows)]
struct S10cService(super::scm::ScmService, String);

#[cfg(windows)]
impl Drop for S10cService {
    fn drop(&mut self) {
        use crate::manager::service::ServiceControl;
        let _ = self.0.remove(Engine::Strata, &self.1);
        // Should `remove` itself be what is broken, the runner keeps no service.
        let _ = std::process::Command::new("sc.exe")
            .args(["delete", &format!("strata_{}", self.1)])
            .output();
    }
}

#[cfg(windows)]
#[test]
fn s10c_22_an_instance_with_no_service_reads_inactive_and_is_removed() {
    use crate::manager::service::ServiceControl;
    let scm = super::scm::ScmService::new(std::env::current_exe().unwrap());
    let id = "s10c-none";
    assert_eq!(scm.status(Engine::Strata, id), Ok(UnitState::Inactive));
    assert_eq!(scm.boot_enabled(Engine::Strata, id), Ok(false));
    assert_eq!(scm.stop(Engine::Strata, id), Ok(()));
    assert_eq!(scm.remove(Engine::Strata, id), Ok(()));
}

/// The design's CI check: the DACL of `state\<id>` read back from a real service's account. The
/// data root is redirected, so the folder is the test's own.
#[cfg(windows)]
#[test]
fn s10c_23_a_real_service_gets_its_account_and_its_state_folder() {
    pai_core::isolated::isolated(
        "manager::windows::tests::s10c_23_a_real_service_gets_its_account_and_its_state_folder",
        || {
            use crate::manager::service::ServiceControl;
            let id = "s10c-ci";
            let scm = super::scm::ScmService::new(std::env::current_exe().unwrap());
            let guard = S10cService(scm, id.to_string());
            guard
                .0
                .set_boot_enabled(Engine::Strata, id, false)
                .expect("the service");
            let qc = std::process::Command::new("sc.exe")
                .args(["qc", "strata_s10c-ci"])
                .output()
                .expect("sc.exe");
            let qc = String::from_utf8_lossy(&qc.stdout);
            assert!(qc.contains(r"NT SERVICE\strata_s10c-ci"), "{qc}");
            assert!(qc.contains("run-instance strata s10c-ci"), "{qc}");
            let state = pai_core::paths::instance_state_of(Engine::Strata, id).unwrap();
            let dacl = sddl_of(&state);
            assert!(dacl.starts_with("D:P"), "{dacl}");
            let sid = service_sid("strata_s10c-ci");
            let mut who: Vec<String> = aces(&dacl).into_iter().map(|a| a.3).collect();
            who.sort();
            let mut wanted = vec!["BA".to_string(), "SY".to_string(), sid];
            wanted.sort();
            assert_eq!(who, wanted, "no other service, no user: {dacl}");
        },
    );
}

/// Unlinks the junction before the temp tree goes, failed test or not.
#[cfg(windows)]
struct S10cJunction(PathBuf);

#[cfg(windows)]
impl Drop for S10cJunction {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[cfg(windows)]
fn s10c_junction(link: &Path, target: &Path) -> S10cJunction {
    let done = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("mklink");
    assert!(done.status.success(), "mklink /J: {done:?}");
    S10cJunction(link.to_path_buf())
}

/// An instance's account may write inside its state folder: a junction it leaves there, or one
/// in the folder's own place, gives the pass no hand on what is outside.
#[cfg(windows)]
#[test]
fn s10c_24_a_junction_is_not_followed_and_its_target_keeps_its_dacl() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let file = outside.join("kept");
    std::fs::write(&file, "x").unwrap();
    let before = (sddl_of(&outside), sddl_of(&file));
    let state = root.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let own = state.join("own");
    std::fs::write(&own, "x").unwrap();
    let _inside = s10c_junction(&state.join("link"), &outside);

    super::folders::secure_folder(&state, STRATA_STATE_SDDL).unwrap();

    assert!(
        sddl_of(&own).contains(S10C_SERVICES),
        "the control: the pass ran"
    );
    assert_eq!((sddl_of(&outside), sddl_of(&file)), before);

    let linked = root.path().join("linked-state");
    let _whole = s10c_junction(&linked, &outside);
    assert!(super::folders::secure_folder(&linked, STRATA_STATE_SDDL).is_err());
    assert_eq!((sddl_of(&outside), sddl_of(&file)), before);
}

/// A second hard link is the same file as the one outside, DACL included.
#[cfg(windows)]
#[test]
fn s10c_25_a_hard_linked_file_keeps_its_dacl() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("outside");
    std::fs::write(&outside, "x").unwrap();
    let before = sddl_of(&outside);
    let state = root.path().join("state");
    std::fs::create_dir(&state).unwrap();
    std::fs::hard_link(&outside, state.join("link")).unwrap();
    let own = state.join("own");
    std::fs::write(&own, "x").unwrap();

    super::folders::secure_folder(&state, STRATA_STATE_SDDL).unwrap();

    assert!(
        sddl_of(&own).contains(S10C_SERVICES),
        "the control: the pass ran"
    );
    assert_eq!(sddl_of(&outside), before);
}

/// D1 (security review): `GetFinalPathNameByHandleW` answers both the folder and the child with
/// the `\\?\` prefix, so a compare that drops it from one side secures no child.
#[test]
fn s10c_40_a_child_is_the_folder_s_entry_in_every_form_of_the_final_path() {
    for parent in [
        r"\\?\C:\ProgramData\private-ai\strata\config",
        r"C:\ProgramData\private-ai\strata\config",
        r"\\?\UNC\server\share\config",
        r"\\?\C:\",
    ] {
        let base = parent.trim_end_matches('\\');
        let child = format!(r"{base}\models.ini");
        assert!(same_child(parent, "models.ini", &child), "{child}");
        assert!(
            same_child(parent, "Models.INI", &child),
            "NTFS ignores case: {child}"
        );
        for other in [
            format!(r"{base}2\models.ini"),
            format!(r"{base}\models.ini.bak"),
            format!(r"{base}\sub\models.ini"),
            r"\\?\C:\Windows\models.ini".to_string(),
        ] {
            assert!(!same_child(parent, "models.ini", &other), "{other}");
        }
    }
}

/// D2 (security review): each `state\<id>` has its own account's DACL, so the pass stops at
/// `state\`.
#[test]
fn s10c_41_the_pass_walks_config_and_logs_and_never_state() {
    let dirs = s10c_dirs(Path::new("any"));
    assert!(walks_contents(&dirs, &dirs.config));
    assert!(walks_contents(&dirs, &dirs.logs));
    assert!(!walks_contents(&dirs, &dirs.state));
    let entry = s10c_source(include_str!("windows/entry.rs"));
    for needle in ["walks_contents(", "secure_folder_alone("] {
        assert!(entry.contains(needle), "the start's pass: `{needle}`");
    }
}

/// The text of the function that starts with `open`, to the brace closing it at its indent.
fn s10c_fn<'a>(code: &'a str, open: &str, close: &str) -> &'a str {
    let at = code.find(open).unwrap_or_else(|| panic!("no `{open}`"));
    let body = &code[at..];
    &body[..body.find(close).expect("its end")]
}

/// The first save creates `strata\config`: it gets its DACL then, not at the next start.
#[test]
fn s10c_42_a_save_makes_strata_s_config_folder_under_its_rule() {
    let service = s10c_source(include_str!("service.rs"));
    let make = s10c_fn(&service, "\nfn make_config_dir(", "\n}\n");
    for needle in ["secure_folder(", "STRATA_CONFIG_SDDL"] {
        assert!(make.contains(needle), "`{needle}`:\n{make}");
    }
    let save = s10c_fn(&service, "\n    fn check_and_write_strata(", "\n    }\n");
    assert!(save.contains("make_config_dir("), "{save}");
    assert!(!save.contains("create_dir_all("), "{save}");
}

/// D2 on NTFS: the start's pass over an existing `state\<id>` leaves its DACL.
#[cfg(windows)]
#[test]
fn s10c_44_the_pass_leaves_an_instance_s_state_folder_its_dacl() {
    use super::folders::{secure_folder, secure_folder_alone};
    let root = tempfile::tempdir().unwrap();
    let dirs = s10c_dirs(root.path());
    let own = dirs.state.join("a");
    let sddl = strata_instance_state_sddl(&service_sid("strata_a"));
    secure_folder(&own, &sddl).unwrap();
    let render = own.join("run@a.json");
    std::fs::write(&render, "{}").unwrap();
    let before = (sddl_of(&own), sddl_of(&render));

    let failed = secure_strata_folders(true, &dirs, &mut |path, sddl| {
        if walks_contents(&dirs, path) {
            secure_folder(path, sddl)
        } else {
            secure_folder_alone(path, sddl)
        }
    });

    assert_eq!(failed, []);
    assert!(sddl_of(&dirs.state).starts_with("D:P"), "the pass ran");
    assert_eq!((sddl_of(&own), sddl_of(&render)), before);
}

/// An entry whose DACL cannot be set (its owner is left read only) is reported, and the ones
/// after it still get the rule.
#[cfg(windows)]
#[test]
fn s10c_45_one_entry_that_fails_does_not_stop_the_others() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    std::fs::create_dir(&config).unwrap();
    for name in ["a.ini", "z.ini"] {
        std::fs::write(config.join(name), "x").unwrap();
    }
    drop(
        super::protected_file::create_new(&config.join("m-locked.ini"), "D:P(A;;FR;;;OW)").unwrap(),
    );

    let failed = super::folders::secure_folder(&config, STRATA_CONFIG_SDDL);

    let said = failed.expect_err("the locked entry").to_string();
    assert!(said.contains("m-locked.ini"), "{said}");
    for name in ["a.ini", "z.ini"] {
        let dacl = sddl_of(&config.join(name));
        assert!(dacl.contains(S10C_SERVICES), "{name}: {dacl}");
    }
}

/// All rights but the two that change an object's rights and owner, for whoever owns it: the
/// OWNER RIGHTS entry takes the owner's implicit ones away. Delete stays, so the test cleans up.
#[cfg(windows)]
const CLOSED_TO_ITS_OWNER: &str = "D:P(A;OICI;0x1301ff;;;OW)";

/// What the engine closed to us more tightly than we would (Strata's `home\Strata`) is left as
/// it is, and the walk goes on with the rest.
#[cfg(windows)]
#[test]
fn s10c_46_a_folder_we_are_denied_is_left_and_the_walk_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    let sddl = format!("D:P(A;OICI;FA;;;{})", dg3_me());
    super::folders::secure_folder_alone(&state, &sddl).unwrap();
    let home = state.join("home");
    std::fs::create_dir(&home).unwrap();
    let closed = home.join("Strata");
    super::folders::make_machine_root(&closed, CLOSED_TO_ITS_OWNER).unwrap();
    let after = state.join("z.ini");
    std::fs::write(&after, "x").unwrap();
    let before = sddl_of(&closed);
    assert!(!sddl_of(&after).starts_with("D:P"), "the control");

    super::folders::secure_instance_folder(&state, &sddl).unwrap();

    assert!(sddl_of(&after).starts_with("D:P"), "{}", sddl_of(&after));
    assert_eq!(sddl_of(&closed), before);
}

/// The folder itself refusing its rule is an error.
#[cfg(windows)]
#[test]
fn s10c_47_a_root_we_are_denied_is_an_error() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    super::folders::make_machine_root(&state, CLOSED_TO_ITS_OWNER).unwrap();

    use super::folders::{secure_folder, secure_instance_folder};
    for secure in [secure_folder, secure_instance_folder] {
        let failed = secure(&state, CLOSED_TO_ITS_OWNER);

        let kind = failed.expect_err("the root refuses").kind();
        assert_eq!(kind, std::io::ErrorKind::PermissionDenied);
    }
}

/// An instance's start takes the pass that leaves what its engine closed to us: the strict one
/// lets a Strata instance start once and never again.
#[test]
fn s10c_48_an_instance_s_start_secures_its_folder_leaving_what_denies_us() {
    let scm = s10c_source(include_str!("windows/scm.rs"));
    let body = s10c_fn(&scm, "\n    fn secure_folder(", "\n    }\n");
    assert!(body.contains("secure_instance_folder("), "{body}");
}

/// The real control opens the folder with the privileges, to SYSTEM and Administrators alone.
#[test]
fn kf2_the_windows_control_opens_the_closed_folder() {
    let scm = s10c_source(include_str!("windows/scm.rs"));
    let body = s10c_fn(&scm, "\n    fn open_state(", "\n    }\n");
    for needle in ["open_closed_folder(", "STRATA_OPENING_SDDL"] {
        assert!(body.contains(needle), "`{needle}`:\n{body}");
    }
}

/// Boot on makes a Strata service automatic, the service created first: the data root is
/// redirected, so its state folder is the test's own.
#[cfg(windows)]
#[test]
fn s10d_17_boot_on_of_a_strata_instance_sets_its_service_automatic() {
    pai_core::isolated::isolated(
        "manager::windows::tests::s10d_17_boot_on_of_a_strata_instance_sets_its_service_automatic",
        || {
            use crate::manager::service::ServiceControl;
            let id = "s10d-boot";
            let scm = super::scm::ScmService::new(std::env::current_exe().unwrap());
            let guard = S10cService(scm, id.to_string());
            guard
                .0
                .set_boot_enabled(Engine::Strata, id, true)
                .expect("the service");
            assert_eq!(guard.0.boot_enabled(Engine::Strata, id), Ok(true));
        },
    );
}

// ── S10d: launch, stop, logs of a Strata instance ───────────────────
// ARCHITECTURE.md, "Strata on Windows", decisions 4, 6, 7 and 8.

fn s10d_server() -> pai_core::strata_cfg::StrataServer {
    pai_core::strata_cfg::StrataServer {
        backend: "hip".into(),
        parallel: None,
        shutdown_timeout: Some(10),
        allowed_hosts: Vec::new(),
        answer_room: None,
        reasoning_close_retry: None,
    }
}

fn s10d_launch() -> pai_core::strata_cfg::WindowsLaunch {
    pai_core::strata_cfg::windows_launch(
        Path::new("inst"),
        Path::new("run@a.json"),
        "127.0.0.1",
        8581,
        &s10d_server(),
        Path::new("state-a"),
    )
}

fn s10d_env(cmd: &std::process::Command) -> std::collections::BTreeMap<String, Option<String>> {
    cmd.get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect()
}

#[test]
fn s10d_1_the_command_is_the_rendered_launch() {
    let launch = s10d_launch();
    let cmd = strata_command(&launch).expect("the command");
    assert_eq!(cmd.get_program(), launch.program.as_os_str());
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, launch.args);
    assert_eq!(cmd.get_current_dir(), Some(launch.cwd.as_path()));
    let env = s10d_env(&cmd);
    for (key, value) in &launch.env {
        assert_eq!(env.get(*key), Some(&Some(value.clone())), "{key}");
    }
    for key in &launch.env_remove {
        assert_eq!(env.get(*key), Some(&None), "{key} is not removed");
    }
}

/// `--owner-fd` is refused without the key: 64 hex digits, new at each launch, never an argument.
#[test]
fn s10d_2_each_launch_has_its_own_attest_key_in_the_environment_alone() {
    let launch = s10d_launch();
    let key = || {
        let cmd = strata_command(&launch).expect("the command");
        let key = s10d_env(&cmd)
            .remove("STRATA_OWNER_ATTEST_KEY")
            .flatten()
            .expect("STRATA_OWNER_ATTEST_KEY is set");
        assert_eq!(key.len(), 64, "length");
        assert!(key.bytes().all(|b| b.is_ascii_hexdigit()), "not hex");
        assert!(
            !cmd.get_args().any(|a| a.to_string_lossy().contains(&key)),
            "the key is an argument"
        );
        key
    };
    assert!(key() != key(), "two launches share a key");
}

#[test]
fn s10d_3_the_server_has_no_console_window() {
    let code = s10c_source(include_str!("windows.rs"));
    let body = s10c_fn(&code, "\npub fn strata_command(", "\n}\n");
    assert!(body.contains("creation_flags("), "{body}");
}

#[test]
fn s10d_4_the_stop_waits_the_drain_and_sixty_seconds_at_most_345() {
    use std::time::Duration;
    for (set, seconds) in [(None, 90), (Some(0), 60), (Some(30), 90), (Some(300), 345)] {
        assert_eq!(
            strata_stop_deadline(set),
            Duration::from_secs(seconds),
            "{set:?}"
        );
    }
    let margin = std::time::Duration::from_secs(15);
    assert!(strata_stop_deadline(Some(300)) + margin <= STRATA_PRESHUTDOWN_TIMEOUT);
    assert!(strata_stop_deadline(Some(300)) + margin <= restart_stop_wait(Engine::Strata));
}

/// What a fake server is asked, in order, on a simulated clock.
#[derive(Debug, Default)]
struct S10dSteps {
    steps: Vec<&'static str>,
    pauses: Vec<std::time::Duration>,
    checkpoints: Vec<u32>,
}

struct S10dChild {
    log: std::rc::Rc<std::cell::RefCell<S10dSteps>>,
    ends_after: Option<std::time::Duration>,
}

impl StrataChild for S10dChild {
    fn close_pipe(&mut self) {
        self.log.borrow_mut().steps.push("close");
    }

    fn wait(&mut self, pause: std::time::Duration) -> Option<Option<i32>> {
        let mut log = self.log.borrow_mut();
        log.steps.push("wait");
        log.pauses.push(pause);
        assert!(log.pauses.len() < 10_000, "the wait never ends");
        let waited: std::time::Duration = log.pauses.iter().sum();
        self.ends_after
            .filter(|ends| waited >= *ends)
            .map(|_| Some(3))
    }

    fn kill(&mut self) -> Option<i32> {
        self.log.borrow_mut().steps.push("kill");
        Some(1)
    }
}

fn s10d_stop(ends_after: Option<u64>, deadline: u64) -> (Option<i32>, S10dSteps) {
    let log = std::rc::Rc::new(std::cell::RefCell::new(S10dSteps::default()));
    let mut child = S10dChild {
        log: log.clone(),
        ends_after: ends_after.map(std::time::Duration::from_secs),
    };
    let marks = log.clone();
    let code = strata_stop(
        &mut child,
        std::time::Duration::from_secs(deadline),
        &mut |c| marks.borrow_mut().checkpoints.push(c),
    );
    let steps = std::mem::take(&mut *log.borrow_mut());
    (code, steps)
}

#[test]
fn s10d_5_the_pipe_is_closed_first_and_a_server_that_ends_is_not_killed() {
    let (code, log) = s10d_stop(Some(8), 70);
    assert_eq!(log.steps.first(), Some(&"close"), "{log:?}");
    assert_eq!(log.steps.iter().filter(|s| **s == "close").count(), 1);
    assert!(!log.steps.contains(&"kill"), "{log:?}");
    assert_eq!(code, Some(3), "the server's own exit code");
}

#[test]
fn s10d_6_a_server_that_does_not_end_is_killed_once_past_the_deadline_only() {
    let (code, log) = s10d_stop(None, 70);
    assert_eq!(log.steps.first(), Some(&"close"), "{log:?}");
    assert_eq!(log.steps.last(), Some(&"kill"), "{log:?}");
    assert_eq!(log.steps.iter().filter(|s| **s == "kill").count(), 1);
    let waited: std::time::Duration = log.pauses.iter().sum();
    let deadline = std::time::Duration::from_secs(70);
    assert!(
        waited >= deadline && waited < deadline + STOP_TICK,
        "{waited:?}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn s10d_7_the_stop_reports_progress_within_every_tick() {
    let (_, log) = s10d_stop(None, 70);
    assert!(!log.pauses.is_empty(), "never waited: {log:?}");
    assert!(
        log.pauses.iter().all(|p| !p.is_zero() && *p <= STOP_TICK),
        "{:?}",
        log.pauses
    );
    assert!(log.checkpoints.len() >= log.pauses.len(), "{log:?}");
    assert!(
        log.checkpoints.windows(2).all(|w| w[0] < w[1]),
        "{:?}",
        log.checkpoints
    );
}

/// A real child, ended and reaped on every path of the test.
struct S10dReal(std::process::Child);

impl Drop for S10dReal {
    fn drop(&mut self) {
        let _ = std::process::Child::kill(&mut self.0);
        let _ = std::process::Child::wait(&mut self.0);
    }
}

/// A launch of the OS shell running `script`, as the rendered launch of a server.
fn s10d_shell(cwd: &Path, unix: &str, windows: &str) -> pai_core::strata_cfg::WindowsLaunch {
    let (program, mut args, script) = if cfg!(windows) {
        (
            "powershell",
            vec!["-NoProfile", "-NonInteractive", "-Command"],
            windows,
        )
    } else {
        ("sh", vec!["-c"], unix)
    };
    args.push(script);
    pai_core::strata_cfg::WindowsLaunch {
        program: program.into(),
        args: args.into_iter().map(str::to_string).collect(),
        cwd: cwd.to_path_buf(),
        env: Vec::new(),
        env_remove: Vec::new(),
    }
}

/// The server reads its standard input to the end, then exits with its own code.
#[test]
fn s10d_8_closing_the_pipe_ends_a_real_child_with_its_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let launch = s10d_shell(
        dir.path(),
        "cat >/dev/null; exit 7",
        "[Console]::In.ReadToEnd() | Out-Null; exit 7",
    );
    let mut child = S10dReal(
        strata_command(&launch)
            .expect("the command")
            .spawn()
            .expect("the child"),
    );
    assert!(child.0.stdin.is_some(), "standard input is no pipe");
    assert_eq!(
        StrataChild::wait(&mut child.0, std::time::Duration::from_millis(300)),
        None,
        "it ended while the pipe was open"
    );
    let code = strata_stop(
        &mut child.0,
        std::time::Duration::from_secs(60),
        &mut |_| {},
    );
    assert_eq!(code, Some(7));
}

#[test]
fn s10d_9_a_real_child_that_ignores_the_pipe_is_ended_at_the_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let launch = s10d_shell(dir.path(), "exec sleep 120", "Start-Sleep -Seconds 120");
    let mut child = S10dReal(
        std::process::Command::new(&launch.program)
            .args(&launch.args)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("the child"),
    );
    let began = std::time::Instant::now();
    strata_stop(&mut child.0, std::time::Duration::from_secs(1), &mut |_| {});
    let took = began.elapsed();
    assert!(
        matches!(child.0.try_wait(), Ok(Some(_))),
        "the child still runs"
    );
    assert!(
        took >= std::time::Duration::from_secs(1),
        "killed early: {took:?}"
    );
    assert!(took < std::time::Duration::from_secs(30), "{took:?}");
}

/// Green from S10b and S10c: the server's log and the previous run's.
#[test]
fn s10d_10_a_strata_log_keeps_the_previous_run_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("strata@a.log");
    std::fs::write(&log, "first run").unwrap();
    drop(open_instance_log(&log).expect("the log"));
    let previous = dir.path().join("strata@a.previous.log");
    assert_eq!(std::fs::read_to_string(previous).unwrap(), "first run");
    assert_eq!(std::fs::read_to_string(log).unwrap(), "");
}

/// Start, restart and boot on answered `not-on-this-os` only for want of the launch.
#[test]
fn s10d_11_start_restart_and_boot_on_no_longer_refuse_strata() {
    let scm = s10c_source(include_str!("windows/scm.rs"));
    for name in ["start", "restart", "set_boot_enabled"] {
        let body = s10c_fn(&scm, &format!("\n    fn {name}("), "\n    }\n");
        assert!(
            !body.contains("llama_only"),
            "{name} refuses Strata:\n{body}"
        );
    }
    assert!(
        !scm.contains("not-on-this-os"),
        "the refusal is still there"
    );
}

#[test]
fn s10d_12_a_strata_restart_waits_for_its_own_service_as_long_as_its_preshutdown() {
    assert_eq!(restart_stop_wait(Engine::LlamaCpp), RESTART_STOP_WAIT);
    assert_eq!(
        restart_stop_wait(Engine::Strata),
        STRATA_PRESHUTDOWN_TIMEOUT
    );
    let scm = s10c_source(include_str!("windows/scm.rs"));
    let body = s10c_fn(&scm, "\n    fn restart(&self, engine", "\n    }\n");
    assert!(body.contains("restart_stop_wait(engine)"), "{body}");
    assert!(
        !body.contains("Engine::LlamaCpp"),
        "the delayed start asks llama.cpp's service:\n{body}"
    );
}

#[test]
fn s10d_13_run_instance_strata_runs_the_windows_service() {
    let manager = s10c_source(include_str!("../manager.rs"));
    let run = s10c_fn(&manager, "\nfn strata_run(", "\n}\n");
    assert!(run.contains("run_strata("), "{run}");
    assert!(!run.contains("not-on-this-os"), "{run}");
    assert!(
        manager.contains("windows_launch("),
        "the launch is not rendered"
    );
}

/// The launch is built once the service has registered; its output goes to Strata's log, the
/// stop is the pipe's, and no llama.cpp snapshot step runs.
#[test]
fn s10d_14_the_service_main_launches_logs_and_stops_strata() {
    let entry = s10c_source(include_str!("windows/entry.rs"));
    let main = s10c_fn(&entry, "\nfn strata_main(", "\n}\n");
    for needle in [
        "register(",
        "strata_command(",
        "strata_stop(",
        "strata_stop_deadline(",
        "StopPending",
        "exit_code(",
    ] {
        assert!(main.contains(needle), "`{needle}` is never in:\n{main}");
    }
    assert!(
        main.find("register(") < main.find("strata_command("),
        "{main}"
    );
    for needle in ["save_all", "restore_when_ready"] {
        assert!(!main.contains(needle), "`{needle}`:\n{main}");
    }
    for needle in ["instance_log_of(Engine::Strata", "open_instance_log("] {
        assert!(entry.contains(needle), "`{needle}`");
    }
}

/// `applied` is in the engine's state folder: on Windows Strata's is not llama.cpp's.
#[test]
fn s10d_15_the_applied_record_is_written_and_read_in_the_engine_s_folder() {
    let service = s10c_source(include_str!("service.rs"));
    for open in [
        "\npub fn write_strata_applied(",
        "\npub(super) fn read_applied(",
    ] {
        let body = s10c_fn(&service, open, "\n}\n");
        assert!(body.contains("applied_file_of("), "{body}");
    }
    let of = s10c_fn(&service, "\npub fn applied_file_of(", "\n}\n");
    assert!(of.contains("instance_state_of("), "{of}");
}

/// Strata may be installed on Windows, so its scan says it does not run there.
#[test]
fn s10d_16_the_scan_off_linux_can_answer_not_on_this_os() {
    let scan = s10c_source(include_str!("strata_scan.rs"));
    assert!(scan.contains(r#""not-on-this-os""#));
}

/// The service is LocalSystem: the tree kill runs the system's own `taskkill.exe`, never one the
/// search path finds.
#[test]
fn s10d_18_the_tree_kill_runs_system32_s_taskkill_by_its_path() {
    let code = s10c_source(include_str!("windows.rs"));
    for needle in [
        "SystemRoot",
        "System32",
        "taskkill.exe",
        "\"/f\"",
        "\"/t\"",
        "\"/pid\"",
    ] {
        assert!(code.contains(needle), "`{needle}` is never in windows.rs");
    }
    assert!(!code.contains(r#""taskkill""#), "a bare program name");
}

// ── NS6w-2: the checks of a models folder saved on Windows (decision 2) ──────

/// A scripted disk that records what it was asked.
struct Disk {
    fixed: bool,
    facts: Option<FolderFacts>,
    read: Option<bool>,
    asked: std::cell::RefCell<Vec<&'static str>>,
}

impl Disk {
    /// Every check passes for `folder`.
    fn good(folder: &str) -> Self {
        Self {
            fixed: true,
            facts: Some(FolderFacts {
                folder: true,
                reparse: false,
                final_path: Some(format!(r"\\?\{}", folder.trim_end_matches('\\'))),
                persistent_acls: true,
            }),
            read: Some(true),
            asked: Default::default(),
        }
    }
    fn facts(&mut self) -> &mut FolderFacts {
        self.facts.as_mut().expect("facts")
    }
    fn asked(&self) -> Vec<&'static str> {
        self.asked.borrow().clone()
    }
}

impl FolderDisk for Disk {
    type Handle = ();
    fn is_fixed_drive(&self, _folder: &str) -> bool {
        self.asked.borrow_mut().push("drive");
        self.fixed
    }
    fn open(&self, _folder: &str) -> std::io::Result<((), FolderFacts)> {
        self.asked.borrow_mut().push("open");
        match &self.facts {
            Some(facts) => Ok(((), facts.clone())),
            None => Err(std::io::ErrorKind::NotFound.into()),
        }
    }
    fn services_may_read(&self, _handle: &()) -> std::io::Result<bool> {
        self.asked.borrow_mut().push("services");
        self.read
            .ok_or_else(|| std::io::ErrorKind::PermissionDenied.into())
    }
}

const FOLDER: &str = r"D:\models";

/// The key `judge_models_folder` refuses `value` with on `disk`.
fn refused_key(value: &str, disk: &Disk) -> &'static str {
    judge_models_folder(value, disk).expect_err("a refusal").key
}

#[test]
fn ns6w2_a_folder_passing_every_check_is_accepted() {
    for folder in [FOLDER, r"D:\models\", r"d:\Models", "D:\\"] {
        let disk = Disk::good(folder);
        assert_eq!(judge_models_folder(folder, &disk), Ok(()), "{folder}");
        assert_eq!(disk.asked(), ["drive", "open", "services"], "{folder}");
    }
}

#[test]
fn ns6w2_row_1_a_path_that_is_no_drive_path_is_refused_with_the_disk_never_asked() {
    for value in [
        r"\\server\share",
        r"\\localhost\c$\models",
        "//server/share",
        r"\\?\D:\models",
        r"\\.\D:\models",
        r"\\?\UNC\server\share",
        r"D:\models\..\other",
        r"D:\models:stream",
        "D:models",
        r"\models",
    ] {
        let disk = Disk::good(FOLDER);
        let refusal = judge_models_folder(value, &disk).expect_err("a refusal");
        assert_eq!(refusal.key, "node-models-dir-not-local", "{value}");
        assert_eq!(refusal.values, [value]);
        assert!(disk.asked().is_empty(), "{value}: {:?}", disk.asked());
    }
}

#[test]
fn ns6w2_a_value_the_file_cannot_hold_is_refused_with_the_disk_never_asked() {
    for value in [
        r"D:\a;b",
        r"D:\a#b",
        "D:\\a\nb",
        r" D:\models",
        r"D:\models ",
    ] {
        let disk = Disk::good(FOLDER);
        assert_eq!(
            refused_key(value, &disk),
            "node-models-dir-refused",
            "{value:?}"
        );
        assert!(disk.asked().is_empty(), "{value:?}: {:?}", disk.asked());
    }
}

#[test]
fn ns6w2_row_2_a_drive_that_is_not_fixed_is_refused_and_never_opened() {
    let mut disk = Disk::good(FOLDER);
    (disk.fixed, disk.facts) = (false, None);
    assert_eq!(refused_key(FOLDER, &disk), "node-models-dir-not-local");
    assert_eq!(disk.asked(), ["drive"]);
}

#[test]
fn ns6w2_row_3_what_does_not_open_or_is_no_folder_is_missing() {
    let mut absent = Disk::good(FOLDER);
    absent.facts = None;
    let mut file = Disk::good(FOLDER);
    file.facts().folder = false;
    file.facts().persistent_acls = false;
    for disk in [absent, file] {
        assert_eq!(refused_key(FOLDER, &disk), "node-models-dir-missing");
        assert_eq!(disk.asked(), ["drive", "open"]);
    }
}

#[test]
fn ns6w2_row_4_a_link_anywhere_is_refused_naming_the_real_path() {
    for reparse in [true, false] {
        let mut disk = Disk::good(FOLDER);
        disk.facts().reparse = reparse;
        disk.facts().final_path = Some(r"\\?\E:\real\models".into());
        // The later checks fail too: the link is the answer.
        disk.facts().persistent_acls = false;
        disk.read = Some(false);
        let refusal = judge_models_folder(FOLDER, &disk).expect_err("a refusal");
        assert_eq!(refusal.key, "node-models-dir-link", "reparse {reparse}");
        assert_eq!(
            refusal.values,
            [FOLDER, r"E:\real\models"],
            "reparse {reparse}"
        );
        assert!(
            refusal.text().contains(r"E:\real\models"),
            "{}",
            refusal.text()
        );
        assert_eq!(disk.asked(), ["drive", "open"]);
    }
}

/// No plain drive path to type (none read, a UNC share, a volume with no drive
/// letter): not local, never a `link` naming a path that would be refused again.
#[test]
fn ns6w2_row_4_a_real_path_that_cannot_be_typed_is_not_local() {
    for final_path in [
        None,
        Some(r"\\?\UNC\server\share\models"),
        Some(r"\\?\Volume{0b1c2d3e-0000-0000-0000-100000000000}\models"),
    ] {
        for reparse in [true, false] {
            let mut disk = Disk::good(FOLDER);
            disk.facts().reparse = reparse;
            disk.facts().final_path = final_path.map(str::to_string);
            assert_eq!(
                refused_key(FOLDER, &disk),
                "node-models-dir-not-local",
                "{final_path:?}, reparse {reparse}"
            );
        }
    }
}

#[test]
fn ns6w2_row_5_a_volume_that_keeps_no_rights_is_not_local() {
    let mut disk = Disk::good(FOLDER);
    disk.facts().persistent_acls = false;
    disk.read = Some(false);
    assert_eq!(refused_key(FOLDER, &disk), "node-models-dir-not-local");
    assert_eq!(disk.asked(), ["drive", "open"]);
}

#[test]
fn ns6w2_row_6_services_that_cannot_read_or_cannot_be_judged_are_refused_with_the_command() {
    for read in [Some(false), None] {
        let mut disk = Disk::good(FOLDER);
        disk.read = read;
        let refusal = judge_models_folder(FOLDER, &disk).expect_err("a refusal");
        assert_eq!(refusal.key, "node-models-dir-services-no-read", "{read:?}");
        assert_eq!(refusal.values.first().map(String::as_str), Some(FOLDER));
        let command = r#"icacls "D:\models" /grant "*S-1-5-80-0:(OI)(CI)RX""#;
        assert!(refusal.text().contains(command), "{}", refusal.text());
    }
}

/// The command of the refusal never ends its quoted path in a backslash, which
/// would escape the quote: trailing ones go, and a drive root is written `D:\.`.
#[test]
fn ns6w2_the_command_quotes_no_trailing_backslash() {
    for (folder, quoted) in [
        (r"D:\models\", r#""D:\models""#),
        (r"D:\models\\", r#""D:\models""#),
        ("D:\\", r#""D:\.""#),
    ] {
        let mut disk = Disk::good(folder);
        disk.read = Some(false);
        let refusal = judge_models_folder(folder, &disk).expect_err("a refusal");
        assert_eq!(refusal.key, "node-models-dir-services-no-read", "{folder}");
        let command = format!(r#"icacls {quoted} /grant "*S-1-5-80-0:(OI)(CI)RX""#);
        assert!(
            refusal.text().contains(&command),
            "{folder}: {}",
            refusal.text()
        );
    }
}

/// The three new keys cross the pipe and the bus, and each has its own text.
#[test]
fn ns6w2_the_new_refusals_decode_and_have_their_texts() {
    for key in [
        "node-models-dir-not-local",
        "node-models-dir-link",
        "node-models-dir-services-no-read",
    ] {
        let wire = format!("{key}\u{1f}D:\\models\u{1f}E:\\models");
        let refusal = pai_core::checks::Refusal::decode(&wire)
            .unwrap_or_else(|| panic!("{key} does not decode"));
        let text = refusal.text();
        assert!(
            text.contains(r"D:\models") || text.contains(r"E:\models"),
            "{key}: {text}"
        );
    }
}

/// A path typed with forward slashes is accepted as typed.
#[test]
fn ns6w2_a_folder_typed_with_forward_slashes_is_accepted() {
    let disk = Disk::good(FOLDER);
    assert_eq!(judge_models_folder("D:/models", &disk), Ok(()));
    assert_eq!(disk.asked(), ["drive", "open", "services"]);
}

/// `..` written with forward slashes is refused like the backslash form.
#[test]
fn ns6w2_a_dot_dot_typed_with_forward_slashes_is_not_local() {
    let disk = Disk::good(FOLDER);
    assert_eq!(refused_key("D:/a/../b", &disk), "node-models-dir-not-local");
    assert!(disk.asked().is_empty(), "{:?}", disk.asked());
}

/// The manager sets no rights on a folder a save names (decision 4).
#[test]
fn ns6w2_the_models_folder_glue_sets_no_rights() {
    let glue = include_str!("windows/models_folder.rs");
    for call in [
        "SetSecurityInfo",
        "SetNamedSecurityInfo",
        "SetFileSecurity",
        "secure_folder",
        "Command::new",
    ] {
        assert!(!glue.contains(call), "models_folder.rs holds {call}");
    }
}

// ── GW8a: ready and restarting ───────────────────────────────────────
// ARCHITECTURE.md, "The gateway on Windows (GW8)", 7 and 8. SCM states:
// 1 stopped, 2 start pending, 3 stop pending, 4 running. The mark of a
// ready engine is `SERVICE_ACCEPT_PARAMCHANGE` (0x8).

/// The masks of a running instance: none, this release's before its engine
/// is ready (also every service an older `pai-manager` left running), and
/// Stop alone.
const UNMARKED: [u32; 3] = [0, 0x1 | 0x100, 0x1];
const MARKED: u32 = 0x1 | 0x8 | 0x100;

#[test]
fn gw8a_a_running_instance_without_the_ready_mark_is_activating() {
    for mask in UNMARKED {
        assert_eq!(
            instance_state(4, mask, 0, 0, false),
            UnitState::Activating,
            "mask {mask:#x}"
        );
    }
}

#[test]
fn gw8a_the_mark_reads_active_and_says_nothing_of_the_other_states() {
    assert_eq!(instance_state(4, MARKED, 0, 0, false), UnitState::Active);
    for mask in [0, 0x1, MARKED] {
        for (scm, win32, specific, want) in [
            (1, 0, 0, UnitState::Inactive),
            (1, 1077, 0, UnitState::Inactive),
            (1, 1067, 0, UnitState::Failed),
            (1, ERROR_SERVICE_SPECIFIC_ERROR, 1, UnitState::Failed),
            (2, 0, 0, UnitState::Activating),
            (3, 0, 0, UnitState::Deactivating),
        ] {
            assert_eq!(
                instance_state(scm, mask, win32, specific, false),
                want,
                "state {scm}, mask {mask:#x}, exit {win32}/{specific}"
            );
        }
    }
}

/// Between a restart's stop and its delayed start the SCM reads stopped:
/// the switcher must not start a neighbour then.
#[test]
fn gw8a_a_pending_restart_reads_activating_whatever_the_scm_says() {
    for (scm, mask, win32) in [
        (1, 0, 0),
        (1, 0, 1067),
        (2, 0, 0),
        (3, 0, 0),
        (4, MARKED, 0),
    ] {
        assert_eq!(
            instance_state(scm, mask, win32, 0, true),
            UnitState::Activating,
            "state {scm}, mask {mask:#x}, exit {win32}"
        );
    }
}

/// The second control is added by a ready engine alone: it keeps Stop and
/// Preshutdown, is not the mask of a service still loading nor of the
/// manager, and the control itself ends nothing.
#[test]
fn gw8a_the_ready_mask_adds_paramchange_to_the_running_instance_s() {
    assert_eq!(SERVICE_ACCEPT_PARAMCHANGE, 0x8);
    assert_eq!(ready_controls_accepted(true), MARKED);
    assert_eq!(ready_controls_accepted(false), 0);
    assert_eq!(controls_accepted(true) & 0x8, 0);
    assert_eq!(manager_controls_accepted(true) & 0x8, 0);
    assert!(!ends_instance(0x6), "SERVICE_CONTROL_PARAMCHANGE");
}

#[test]
fn gw8a_a_restart_is_pending_until_its_start_is_asked_or_a_stop_cancels_it() {
    let gate = RestartGate::default();
    assert!(!gate.is_pending("a"));
    let generation = gate.begin("a");
    assert!(gate.is_pending("a"), "from its begin");
    assert!(!gate.is_pending("b"), "that instance alone");
    gate.finish("a", generation);
    assert!(
        !gate.is_pending("a"),
        "its start asked, refused or timed out"
    );

    gate.begin("a");
    gate.cancel("a");
    assert!(!gate.is_pending("a"), "cancelled by a stop");
}

#[test]
fn gw8a_a_replaced_restart_does_not_end_the_newer_one_s_wait() {
    let gate = RestartGate::default();
    let old = gate.begin("a");
    gate.begin("a");
    gate.finish("a", old);
    assert!(gate.is_pending("a"));
}

/// `wait_for_ready` on a fake clock: the engine is ready from probe
/// `ready_at` on, the child over once `ends_at` probes have run. Answers the
/// outcome and the pauses.
fn ready_wait(
    ready_at: Option<usize>,
    ends_at: Option<usize>,
) -> (ReadyWait, Vec<std::time::Duration>) {
    use std::cell::{Cell, RefCell};
    let now = Cell::new(std::time::Duration::ZERO);
    let probes = Cell::new(0usize);
    let sleeps = RefCell::new(Vec::new());
    let outcome = wait_for_ready(
        &mut || {
            let n = probes.get();
            probes.set(n + 1);
            ready_at.is_some_and(|r| n >= r)
        },
        &mut || ends_at.is_some_and(|e| probes.get() >= e),
        &mut |d| {
            assert!(sleeps.borrow().len() < 1000, "the wait never ends");
            sleeps.borrow_mut().push(d);
            now.set(now.get() + d);
        },
        &mut || now.get(),
    );
    (outcome, sleeps.into_inner())
}

const TWO_SECONDS: std::time::Duration = std::time::Duration::from_secs(2);

#[test]
fn gw8a_an_engine_never_ready_ends_the_wait_at_600_s() {
    let (outcome, sleeps) = ready_wait(None, None);
    assert_eq!(outcome, ReadyWait::Deadline);
    assert_eq!(sleeps, vec![TWO_SECONDS; 300]);
}

/// A child that ended (or is being stopped: the caller says so the same way)
/// ends the wait, and is never marked ready, even if the port still answers.
#[test]
fn gw8a_a_child_that_ends_ends_the_wait_unready() {
    assert_eq!(
        ready_wait(None, Some(3)),
        (ReadyWait::ChildEnded, vec![TWO_SECONDS; 3])
    );
    assert_eq!(ready_wait(Some(0), Some(0)).0, ReadyWait::ChildEnded);
}

#[test]
fn gw8a_the_wait_probes_at_once_and_then_every_2_s_until_ready() {
    assert_eq!(ready_wait(Some(0), None), (ReadyWait::Ready, Vec::new()));
    assert_eq!(
        ready_wait(Some(3), None),
        (ReadyWait::Ready, vec![TWO_SECONDS; 3])
    );
}

#[test]
fn gw8a_a_200_from_a_port_the_child_does_not_own_is_not_ready() {
    use crate::manager::Health;
    assert!(!engine_ready(Health::Ready, &[], &[42]), "no owner read");
    assert!(
        !engine_ready(Health::Ready, &[7], &[42]),
        "a foreign listener"
    );
    assert!(!engine_ready(Health::Loading, &[42], &[42]));
    assert!(!engine_ready(Health::Unreachable, &[42], &[42]));
    assert!(engine_ready(Health::Ready, &[42], &[42]));
}

/// The engine ended at the bound leaves a failed instance, not a stopped one,
/// whatever it exits with.
#[test]
fn gw8a_an_engine_ended_for_not_being_ready_reads_failed() {
    let (win32, specific) = ready_deadline_report();
    assert_eq!(unit_state(1, win32, specific), UnitState::Failed);
}

/// Both mains' wiring (cfg(windows), pinned from the text).
#[test]
fn gw8a_the_instance_services_wait_for_readiness_and_set_the_mark() {
    let entry = entry_code();
    for want in [
        "wait_for_ready(",
        "engine_ready(",
        "strata_health_of(",
        "ready_controls_accepted",
        "ready_deadline_report(",
    ] {
        assert!(entry.contains(want), "entry.rs does not use {want}");
    }
    let windows = [entry, include_str!("windows/scm.rs").to_string()].concat();
    assert!(
        windows.contains("GetExtendedTcpTable"),
        "the listener's owner is never asked"
    );
}

#[test]
fn gw8a_the_handler_accepts_the_paramchange_control() {
    let register = entry_fn("register");
    assert!(register.contains("ParamChange"), "{register}");
}

#[test]
fn gw8a_the_status_of_an_instance_reads_the_mask_and_the_pending_restart() {
    let status = scm_fn("status");
    for want in ["instance_state(", "dwControlsAccepted", "is_pending("] {
        assert!(status.contains(want), "status lacks {want}:\n{status}");
    }
}

/// The restart is pending from before its stop is asked, so that stop must
/// not be the public one, which cancels; and the thread waits on the SCM's
/// own state, since `status` reads activating for as long as it waits.
#[test]
fn gw8a_the_restart_is_pending_from_before_its_stop_until_its_start() {
    let restart = scm_fn("restart");
    let begin = restart.find(".begin(").expect("restart opens at the gate");
    let stop = restart.find("stop(").expect("restart asks the stop");
    assert!(begin < stop, "pending only after the stop is asked");
    assert!(
        !restart.contains("self.stop("),
        "the public stop cancels the restart just begun"
    );
    assert!(restart.contains(".finish("), "the wait is never ended");
    let spawned = &restart[restart.find("thread::spawn").expect("a thread")..];
    assert!(
        !spawned.contains(".status("),
        "the thread waits on a state its own pending restart holds"
    );
}

/// An engine that ends by itself before it was ready, with code 0 too, and
/// no stop asked, leaves a failed instance (entry.rs, pinned from the text).
#[test]
fn gw8a_an_engine_gone_before_ready_reads_failed_even_with_code_0() {
    let code = entry_fn("final_exit_code");
    for want in [
        "!requested && !ready",
        "None | Some(0)",
        "ServiceExitCode::ServiceSpecific(ready_deadline_report().1)",
    ] {
        assert!(code.contains(want), "final_exit_code lacks {want}:\n{code}");
    }
    for main in ["instance_main", "strata_main"] {
        let body = entry_fn(main);
        assert!(
            body.contains("final_exit_code(requested, ready, code)"),
            "{main} stops with another exit code"
        );
        assert!(body.contains("let mut ready = false;"), "{main}");
        assert_eq!(body.matches("ready = true;").count(), 1, "{main}");
        let told = body.find("End::Ready").expect("the wait's answer");
        assert!(
            told < body.find("ready = true;").expect("counted"),
            "{main} is ready before the wait says so"
        );
    }
}

/// Never ready, so nothing to save, and the port may be another process's.
#[test]
fn gw8a_a_llama_cpp_never_ready_saves_no_snapshot_at_its_stop() {
    let body = entry_fn("instance_main");
    assert_eq!(body.matches("save_all(").count(), 1);
    let gate = body
        .find("if let Some((ep, dir)) = target.filter(|_| ready) {")
        .expect("the save is for a ready engine alone");
    assert!(gate < body.find("save_all(").expect("counted"));
}

// ── GW8b: the job object ─────────────────────────────────────────────
// ARCHITECTURE.md, "The gateway on Windows (GW8)", 7, 8 and slice GW8b.

/// A venv's `python.exe` may only launch the real interpreter: the listener
/// is then another process of the instance's job.
#[test]
fn gw8b_a_listener_that_is_any_process_of_the_job_is_ready() {
    use crate::manager::Health;
    assert!(engine_ready(Health::Ready, &[43], &[42, 43]));
    // One listener per family, two processes of the job.
    assert!(engine_ready(Health::Ready, &[43, 44], &[42, 43, 44]));
}

#[test]
fn gw8b_a_listener_outside_the_job_is_still_foreign() {
    use crate::manager::Health;
    let job = [42, 43];
    assert!(!engine_ready(Health::Ready, &[7], &job), "foreign");
    assert!(
        !engine_ready(Health::Ready, &[43, 7], &job),
        "a foreign listener beside the engine's"
    );
    assert!(!engine_ready(Health::Ready, &[], &job), "no owner read");
    assert!(!engine_ready(Health::Ready, &[42], &[]), "no process read");
    assert!(!engine_ready(Health::Loading, &[43], &job));
}

/// `ControlService` answers 1061 to a second Stop while the first is under
/// way (the service in stop pending, 3), or once it has ended (1): the stop
/// counts as done. A service starting (2) or running (4) that refuses the
/// control was not stopped.
#[test]
fn gw8b_a_stop_already_under_way_counts_as_done() {
    assert!(stop_already_under_way(1061, 3), "stop pending");
    assert!(stop_already_under_way(1061, 1), "stopped since");
    for state in [2, 4, 5, 6, 7] {
        assert!(!stop_already_under_way(1061, state), "state {state}");
    }
    for code in [5, 87, 1051, 1053] {
        assert!(!stop_already_under_way(code, 3), "code {code}");
    }
}

/// A job on a script: `left` is what each read answers, the last one for good.
struct ScriptedJob {
    left: Vec<Option<Vec<u32>>>,
    did: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

impl InstanceJob for ScriptedJob {
    fn terminate(&mut self) {
        self.did.borrow_mut().push("terminate".into());
    }

    fn processes(&mut self) -> Option<Vec<u32>> {
        let next = if self.left.len() > 1 {
            self.left.remove(0)
        } else {
            self.left[0].clone()
        };
        assert!(self.did.borrow().len() < 1000, "the wait never ends");
        self.did.borrow_mut().push(format!("read {next:?}"));
        next
    }
}

/// What `end_job` did over a job answering `left`, and the pauses.
fn ended(left: Vec<Option<Vec<u32>>>) -> (Vec<String>, Vec<std::time::Duration>) {
    ended_as(left, true)
}

/// [`ended`], for an `end_job` that answers `emptied`.
fn ended_as(left: Vec<Option<Vec<u32>>>, emptied: bool) -> (Vec<String>, Vec<std::time::Duration>) {
    let did = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut job = ScriptedJob {
        left,
        did: did.clone(),
    };
    let mut sleeps = Vec::new();
    let told = did.clone();
    let answer = end_job(
        &mut job,
        &mut |pause| {
            assert!(sleeps.len() < 1000, "the wait never ends");
            sleeps.push(pause);
        },
        &mut || told.borrow_mut().push("pending".into()),
    );
    assert_eq!(answer, emptied, "whether the job emptied");
    let did = did.borrow().clone();
    (did, sleeps)
}

#[test]
fn gw8b_the_job_is_terminated_and_waited_until_no_process_is_left() {
    let (did, sleeps) = ended(vec![Some(vec![42, 43]), Some(vec![43]), Some(vec![])]);
    assert_eq!(
        did.first().map(String::as_str),
        Some("terminate"),
        "{did:?}"
    );
    assert_eq!(
        did.last().map(String::as_str),
        Some("read Some([])"),
        "{did:?}"
    );
    assert_eq!(sleeps.len(), 2, "{sleeps:?}");
    assert!(
        sleeps.iter().all(|&p| !p.is_zero() && p <= STOP_TICK),
        "{sleeps:?}"
    );
    let pending = did.iter().filter(|d| *d == "pending").count();
    assert_eq!(pending, 2, "the SCM is told at each wait: {did:?}");
}

#[test]
fn gw8b_a_job_that_cannot_be_read_is_not_an_empty_one() {
    let (did, sleeps) = ended(vec![None, None, Some(vec![])]);
    assert_eq!(
        did.last().map(String::as_str),
        Some("read Some([])"),
        "{did:?}"
    );
    assert_eq!(sleeps.len(), 2, "{did:?}");
}

/// Every file of the Windows glue, comments left out.
fn windows_glue() -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/manager/windows");
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).expect("the windows folder") {
        let path = entry.expect("an entry").path();
        if path.to_string_lossy().ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Text pin (cfg(windows)): a job that ends its processes when its last handle
/// closes, so a dead `pai-manager` takes the engine with it, and that no
/// process may break away from.
#[test]
fn gw8b_the_job_dies_with_its_owner_and_keeps_every_process() {
    let glue = windows_glue();
    for want in [
        "CreateJobObjectW",
        "JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE",
        "AssignProcessToJobObject",
        "TerminateJobObject",
    ] {
        assert!(glue.contains(want), "the Windows glue lacks {want}");
    }
    assert!(!glue.contains("BREAKAWAY"), "a process may leave the job");
}

/// Text pin: both mains put their child in the job, and end it after the run,
/// however it ended, before the service reads stopped.
#[test]
fn gw8b_both_services_end_the_job_before_they_read_stopped() {
    for main in ["instance_main", "strata_main"] {
        let body = entry_fn(main);
        let spawned = body.find("spawn").expect("a spawn");
        let assigned = body
            .find("assign(")
            .unwrap_or_else(|| panic!("{main} puts no child in a job"));
        assert!(spawned < assigned, "{main} assigns before the spawn");
        let ended = body
            .rfind("end_job(")
            .unwrap_or_else(|| panic!("{main} never ends the job"));
        assert!(
            body.rfind("try_wait()").expect("the run's loop") < ended,
            "{main}: an engine that ends by itself leaves the job"
        );
        assert!(
            ended < body.rfind("ServiceState::Stopped").expect("counted"),
            "{main} reads stopped before the job is empty"
        );
    }
}

/// Text pin: one readiness for the mark and for the snapshot restore, over the
/// job's processes, not a bare `/health` 200.
#[test]
fn gw8b_the_restore_uses_the_same_readiness_as_the_mark() {
    let probe = entry_fn("probe_ready");
    for want in ["engine_ready(", "listener_owners(", ".processes("] {
        assert!(probe.contains(want), "probe_ready lacks {want}:\n{probe}");
    }
    assert!(
        entry_fn("watch_readiness").contains("probe_ready("),
        "the mark asks something else"
    );
    let main = entry_fn("instance_main");
    let restore = &main[main.find("restore_when_ready(").expect("the restore")..];
    let ready = &restore[..restore.find("child_over").expect("its second probe")];
    assert!(ready.contains("probe_ready("), "the restore asks:\n{ready}");
}

/// Text pin: a Stop asked while one is under way asks the service's state and
/// is not a failure, so the last Restart starts the instance.
#[test]
fn gw8b_ask_stop_takes_a_stop_under_way_as_done() {
    let ask = scm_fn("ask_stop");
    assert!(ask.contains("stop_already_under_way("), "{ask}");
}

#[test]
fn gw8b_a_job_still_not_empty_after_30_s_is_given_up() {
    for left in [Some(vec![43]), None] {
        let (did, sleeps) = ended_as(vec![left.clone()], false);
        assert_eq!(did.first().map(String::as_str), Some("terminate"));
        assert_eq!(
            sleeps.iter().sum::<std::time::Duration>(),
            std::time::Duration::from_secs(30),
            "{left:?}"
        );
    }
}

/// Its own code: the row reads failed, and not as an engine never ready.
#[test]
fn gw8b_a_job_that_did_not_empty_reads_failed_with_its_own_code() {
    let (win32, specific) = job_not_empty_report();
    assert_eq!(unit_state(1, win32, specific), UnitState::Failed);
    assert_ne!((win32, specific), ready_deadline_report());
}

/// Text pin: both mains report that code, and log it, when `end_job` gives up.
#[test]
fn gw8b_both_services_report_and_log_a_job_that_did_not_empty() {
    for main in ["instance_main", "strata_main"] {
        let body = entry_fn(main);
        let after = &body[body.rfind("end_job(").expect("counted")..];
        let gave_up = &after[after.find("if !emptied").expect("its answer is read")..];
        for want in [
            "\"manager-job-not-empty\"",
            "ServiceExitCode::ServiceSpecific(job_not_empty_report().1)",
        ] {
            assert!(gave_up.contains(want), "{main} lacks {want}:\n{gave_up}");
        }
    }
}

/// Text pin: a child that cannot be put in its job is killed, the reason
/// logged, and the launch fails before the service reads running.
#[test]
fn gw8b_a_child_that_cannot_be_held_fails_the_launch() {
    for main in ["instance_main", "strata_main"] {
        let body = entry_fn(main);
        let held = &body[body.find("job::assign(").expect("counted")..];
        let refused = &held[held.find("Err(e) =>").expect("a failure arm")..];
        let refused = &refused[..refused
            .find("ServiceState::Running")
            .expect("running comes after")];
        for want in [
            "end_unready(&mut child)",
            "job_failed(&id, &e)",
            "return failed(&status);",
        ] {
            assert!(refused.contains(want), "{main} lacks {want}:\n{refused}");
        }
    }
    assert!(entry_fn("end_unready").contains("child.kill()"));
    assert!(entry_fn("job_failed").contains("\"manager-job-failed\""));
}

/// Text pin: spawned suspended, put in the job with its limit already set,
/// then resumed, a resume that fails failing the whole.
#[test]
fn gw8b_the_engine_is_spawned_suspended_assigned_then_resumed() {
    for (main, flags) in [
        ("instance_main", "creation_flags(CREATE_SUSPENDED)"),
        (
            "strata_main",
            "creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)",
        ),
    ] {
        let body = entry_fn(main);
        let flagged = body
            .find(flags)
            .unwrap_or_else(|| panic!("{main} lacks {flags}"));
        assert!(
            flagged < body.find(".spawn()").expect("a spawn"),
            "{main} flags the command after its spawn"
        );
    }
    let glue = windows_glue();
    let at = |want: &str| {
        glue.find(want)
            .unwrap_or_else(|| panic!("the Windows glue lacks `{want}`"))
    };
    let limited = at("SetInformationJobObject(\n");
    let assigned = at("AssignProcessToJobObject(handle");
    let resumed = at("resume(child.id())?;");
    assert!(limited < assigned && assigned < resumed);
    at("ResumeThread(");
}

// ── GW8d: the gateway's switch and the engine switcher ────
// ARCHITECTURE.md, "The gateway on Windows (GW8)", 5 and 8. The names are of
// services no machine has, so nothing real is started, stopped or changed.

/// Every step on a service the SCM does not have fails naming it: none answers
/// for a gateway that is not there. Its state alone reads "not there".
#[cfg(windows)]
#[test]
fn gw8d_the_switch_s_steps_reach_the_scm_and_name_the_service() {
    use super::scm::ScmComponents;
    let name = "private-ai-no-such-service";
    let scm = ScmComponents;
    assert_eq!(scm.state_of(name).expect("a state"), None);
    for (step, answer) in [
        ("on", scm.set_start_type(name, true)),
        ("off", scm.set_start_type(name, false)),
        ("start", scm.start(name)),
        ("stop", scm.stop(name)),
    ] {
        let said = answer.expect_err(step).0;
        assert!(said.contains(name), "{step}: {said}");
    }
}

/// The SCM keeps no failed mark to reset and reads no unit files again: both
/// steps succeed, or the switch would end there.
#[cfg(windows)]
#[test]
fn gw8d_the_steps_the_scm_has_not_succeed() {
    use crate::manager::service::{Component, ComponentControl};
    let scm = super::scm::ScmComponents;
    assert!(scm.reset_failed(Component::Gateway).is_ok());
    assert!(ComponentControl::reload(&scm).is_ok());
}

/// The engine switcher runs beside the pipe, as beside the bus on Linux.
#[test]
fn gw8d_run_manager_starts_the_engine_switcher() {
    let body = entry_fn("run_manager");
    let switcher = body.find(".run_switcher()").expect("the switcher");
    assert!(body.find("start_up()").expect("start_up") < switcher);
    assert!(switcher < body.find("pipe_server::serve").expect("the serve"));
}

// ── DG3: the machine folders the manager's start accepts ────────────
// ARCHITECTURE.md, "Machine folders made before ours (DG)", points 2 and 4.

const DG3_SYSTEM: &str = "S-1-5-18";
const DG3_ADMINS: &str = "S-1-5-32-544";
const DG3_USERS: &str = "S-1-5-32-545";
const DG3_STRANGER: &str = "S-1-5-21-1-2-3-1001";

/// A root as the installers leave it.
fn dg3_good() -> MachineFolder {
    let entries = [
        (DG3_SYSTEM, 0x1f01ff),
        (DG3_ADMINS, 0x1f01ff),
        (DG3_USERS, 0x1200a9),
    ];
    MachineFolder {
        owner: DG3_SYSTEM.into(),
        real_folder: true,
        entries: Some(entries.map(|(sid, mask)| (sid.to_string(), mask)).into()),
    }
}

fn dg3_owned_by(owner: &str) -> MachineFolder {
    MachineFolder {
        owner: owner.into(),
        ..dg3_good()
    }
}

fn dg3_link() -> MachineFolder {
    MachineFolder {
        real_folder: false,
        ..dg3_good()
    }
}

/// [`dg3_good`] with one more entry.
fn dg3_allowing(sid: &str, mask: u32) -> MachineFolder {
    let mut folder = dg3_good();
    folder.entries.as_mut().unwrap().push((sid.into(), mask));
    folder
}

/// The verdict on `folder` as a root and as a fixed folder: accepted or not. A refusal names it.
fn dg3_verdicts(read: impl Fn() -> std::io::Result<MachineFolder>) -> [bool; 2] {
    [MachineFolderKind::Root, MachineFolderKind::Fixed].map(|kind| {
        let folder = Path::new(r"D:\Data\private-ai");
        match judge_machine_folder(folder, kind, read()) {
            Ok(()) => true,
            Err(said) => {
                assert!(said.contains(r"D:\Data\private-ai"), "{said}");
                false
            }
        }
    })
}

#[test]
fn dg3_a_folder_of_system_or_the_administrators_is_accepted() {
    for owner in [DG3_SYSTEM, DG3_ADMINS] {
        assert_eq!(dg3_verdicts(|| Ok(dg3_owned_by(owner))), [true, true]);
    }
}

#[test]
fn dg3_another_owner_a_link_and_an_unreadable_folder_are_refused() {
    let denied = || Err(std::io::ErrorKind::PermissionDenied.into());
    assert_eq!(dg3_verdicts(denied), [false, false], "unreadable");
    assert_eq!(dg3_verdicts(|| Ok(dg3_link())), [false, false], "a link");
    // A SID that only starts like an accepted one is another.
    for owner in [DG3_STRANGER, DG3_USERS, "S-1-5-32-5440"] {
        let verdicts = dg3_verdicts(|| Ok(dg3_owned_by(owner)));
        assert_eq!(verdicts, [false, false], "{owner}");
    }
    let said = judge_machine_folder(
        Path::new("any"),
        MachineFolderKind::Root,
        Ok(dg3_owned_by(DG3_STRANGER)),
    );
    let said = said.unwrap_err();
    assert!(said.contains(DG3_STRANGER), "the owner is named: {said}");
}

/// A root's entries give nobody else more than read and execute; a fixed folder's are not judged.
#[test]
fn dg3_an_entry_above_reading_is_refused_on_a_root_alone() {
    for (sid, mask) in [
        // Add a file, write attributes, take the owner, change the DACL, everything.
        (DG3_USERS, 0x2),
        (DG3_USERS, 0x100),
        (DG3_STRANGER, 0x8_0000),
        ("S-1-5-80-0", 0x4_0000),
        ("S-1-1-0", 0x1000_0000),
        // CREATOR OWNER, whose entry is inherit-only.
        ("S-1-3-0", 0x1f01ff),
    ] {
        let verdicts = dg3_verdicts(|| Ok(dg3_allowing(sid, mask)));
        assert_eq!(verdicts, [false, true], "{sid} {mask:#x}");
    }
    let no_dacl = || {
        Ok(MachineFolder {
            entries: None,
            ..dg3_good()
        })
    };
    assert_eq!(dg3_verdicts(no_dacl), [false, true], "no DACL");
}

#[test]
fn dg3_the_roots_and_their_fixed_folders() {
    let data = Path::new("data");
    let root = |name: &str, fixed: &[&str]| MachineRoot {
        root: data.join(name),
        fixed: fixed.iter().map(|f| data.join(name).join(f)).collect(),
    };
    let framework = [
        "config", "logs", "models", "observer", "web", "gateway", "strata",
    ];
    assert_eq!(
        machine_roots(data),
        [
            root("private-ai", &framework),
            root("llama.cpp", &["config", "logs", "models", "state"]),
        ]
    );
}

/// Runs the check over a disk where every folder is good but `odd`: None there is a missing one,
/// which reads as `made` once it is made. The answer, and the folders made.
fn dg3_check(
    odd: &[(&str, Option<MachineFolder>)],
    made: std::io::Result<MachineFolder>,
) -> (Result<(), RootsRefused>, Vec<PathBuf>) {
    let at = |name: &str| name.split('/').fold(PathBuf::new(), |p, part| p.join(part));
    let roots = [
        MachineRoot {
            root: at("fw"),
            fixed: vec![at("fw/logs")],
        },
        MachineRoot {
            root: at("engine"),
            fixed: vec![at("engine/models")],
        },
    ];
    let done = std::cell::RefCell::new(Vec::new());
    let answer = check_machine_roots(
        &roots,
        &mut |path| match odd.iter().find(|(name, _)| at(name) == path) {
            Some((_, Some(folder))) => Ok(folder.clone()),
            Some((_, None)) if done.borrow().iter().any(|p: &PathBuf| p == path) => {
                Ok(made.as_ref().expect("only read when made").clone())
            }
            Some((_, None)) => Err(std::io::ErrorKind::NotFound.into()),
            None => Ok(dg3_good()),
        },
        &mut |path| {
            if let Err(e) = &made {
                return Err(e.kind().into());
            }
            done.borrow_mut().push(path.to_path_buf());
            Ok(())
        },
    );
    (answer, done.into_inner())
}

/// The manager's log is in the framework's root, `logs` included: a refusal there is not logged.
#[test]
fn dg3_every_root_and_fixed_folder_is_judged_and_the_framework_s_decide_on_the_log() {
    assert_eq!(dg3_check(&[], Ok(dg3_good())), (Ok(()), Vec::new()));
    for (name, may_log) in [
        ("fw", false),
        ("fw/logs", false),
        ("engine", true),
        ("engine/models", true),
    ] {
        let (answer, _) = dg3_check(&[(name, Some(dg3_link()))], Ok(dg3_good()));
        let refused = answer.expect_err(name);
        assert_eq!(refused.may_log, may_log, "{name}");
        let last = name.rsplit('/').next().unwrap();
        assert!(refused.reason.contains(last), "{refused:?}");
    }
    // Only a root's entries are judged.
    let open = Some(dg3_allowing(DG3_USERS, 0x1301bf));
    let good = || Ok(dg3_good());
    assert!(dg3_check(&[("engine/models", open.clone())], good())
        .0
        .is_ok());
    assert!(dg3_check(&[("engine", open)], good()).0.is_err());
}

#[test]
fn dg3_a_missing_root_is_made_then_judged_and_a_missing_fixed_folder_is_nothing() {
    let missing = [("engine", None), ("engine/models", None), ("fw/logs", None)];
    let made = vec![PathBuf::from("engine")];
    assert_eq!(dg3_check(&missing, Ok(dg3_good())), (Ok(()), made));
    // Somebody else made it first.
    let (answer, _) = dg3_check(&missing, Ok(dg3_owned_by(DG3_STRANGER)));
    assert!(answer.is_err(), "taken for ours");
    let (answer, _) = dg3_check(&missing, Err(std::io::ErrorKind::PermissionDenied.into()));
    let refused = answer.expect_err("a root that cannot be made");
    assert!(refused.reason.contains("engine"), "{refused:?}");
}

/// Its owner may have taken it away for that moment, to put it back later. A folder that is there
/// is read once, so what is judged is what was read.
#[test]
fn dg3_a_root_still_missing_once_made_is_refused_and_no_folder_is_read_twice() {
    let roots = machine_roots(Path::new("data"));
    let gone = |_: &Path| Err(std::io::ErrorKind::NotFound.into());
    let answer = check_machine_roots(&roots, &mut { gone }, &mut |_| Ok(()));
    let refused = answer.expect_err("a root that is not there passes");
    assert!(refused.reason.contains("private-ai"), "{refused:?}");

    let mut read = Vec::new();
    let mut good = |path: &Path| {
        read.push(path.to_path_buf());
        Ok(dg3_good())
    };
    let answer = check_machine_roots(&roots, &mut good, &mut |path| panic!("{path:?} made"));
    assert_eq!(answer, Ok(()));
    let mut wanted: Vec<PathBuf> = Vec::new();
    for root in roots {
        wanted.push(root.root);
        wanted.extend(root.fixed);
    }
    read.sort();
    wanted.sort();
    assert_eq!(read, wanted);
}

/// `uninstall-services` runs as SYSTEM: on a refused root, or fixed folder, the record is neither
/// written nor deleted, and the reason is told.
#[test]
fn dg3_the_removal_leaves_the_boot_record_of_a_refused_root_alone() {
    let data = tempfile::tempdir().expect("tempdir");
    let root = machine_roots(data.path()).remove(1);
    let config = root.root.join("config");
    std::fs::create_dir_all(&config).expect("config");
    let record = config.join("instances.boot");
    let remember = |odd: &Path, folder: MachineFolder, on: bool| {
        std::fs::write(&record, "llama.cpp_a").expect("the record");
        let mut read = |path: &Path| {
            assert!(path.starts_with(&root.root), "{path:?} is not the engine's");
            Ok(if path == odd {
                folder.clone()
            } else {
                dg3_good()
            })
        };
        // On, `strata_b` is to be added; off, the last name goes and the file with it.
        let done = remember_boot_on(Some(&root), &mut read, &record, &a_and_b(), |_, _| Ok(on));
        (done, std::fs::read_to_string(&record).ok())
    };
    let left = Some("llama.cpp_a".to_string());
    for (odd, folder) in [
        (&root.root, dg3_allowing(DG3_USERS, 0x2)),
        (&root.root, dg3_owned_by(DG3_STRANGER)),
        (&config, dg3_link()),
    ] {
        for on in [true, false] {
            let (done, text) = remember(odd, folder.clone(), on);
            assert_eq!(text, left, "{odd:?}, on: {on}");
            let said = format!("{:?}", done.expect_err("the refusal is not told"));
            assert!(said.contains("llama.cpp"), "{said}");
        }
    }
    // The control: a good root's record is written, and deleted.
    let (done, text) = remember(Path::new("none"), dg3_good(), true);
    assert_eq!((done, text), (Ok(()), Some("llama.cpp_a\nstrata_b".into())));
    let (done, text) = remember(Path::new("none"), dg3_good(), false);
    assert_eq!((done, text), (Ok(()), None));
}

/// What the record says before the last folder is judged is not used.
#[test]
fn dg3_the_removal_reads_the_boot_record_once_the_root_is_judged() {
    let data = tempfile::tempdir().expect("tempdir");
    let root = machine_roots(data.path()).remove(1);
    let record = root.root.join("config").join("instances.boot");
    std::fs::create_dir_all(record.parent().unwrap()).expect("config");
    std::fs::write(&record, "llama.cpp_old").expect("the record");
    let mut read = |path: &Path| {
        if Some(path) == root.fixed.last().map(PathBuf::as_path) {
            std::fs::write(&record, "llama.cpp_a").expect("the record");
        }
        Ok(dg3_good())
    };
    let done = remember_boot_on(Some(&root), &mut read, &record, &a_and_b(), |_, _| Ok(true));
    assert_eq!(done, Ok(()));
    let text = std::fs::read_to_string(&record).expect("the record");
    assert_eq!(text, "llama.cpp_a\nstrata_b");
}

#[test]
fn dg3_the_removal_makes_no_missing_root() {
    let data = tempfile::tempdir().expect("tempdir");
    let root = machine_roots(data.path()).remove(1);
    let record = root.root.join("config").join("instances.boot");
    let mut gone = |_: &Path| Err(std::io::ErrorKind::NotFound.into());
    let done = remember_boot_on(Some(&root), &mut gone, &record, &a_and_b(), |_, _| Ok(true));
    assert_eq!(done, Ok(()), "there is nothing to write");
    assert!(!root.root.exists());
}

/// The glue: the removal asks through the judge, makes no root, and goes on to delete the
/// services whatever it answered.
#[test]
fn dg3_the_removal_judges_the_root_and_deletes_the_services_all_the_same() {
    let scm = s10c_source(include_str!("windows/scm.rs"));
    let body = s10c_fn(&scm, "\n    pub fn remember_boot(", "\n    }\n");
    for needle in ["remember_boot_on(", "machine_roots(", "read_machine_folder"] {
        assert!(body.contains(needle), "no `{needle}` in:\n{body}");
    }
    assert!(!body.contains("make_machine_root"), "{body}");

    let role = s10c_source(include_str!("../manager.rs"));
    let arm = s10c_fn(&role, "ManagerCommand::UninstallServices => {", "Ok(0)");
    let from = arm.find("remember_boot()").expect("the record");
    let until = arm.find(".sync(engine, &[])").expect("the deletion");
    let between = &arm[from..until];
    assert!(!between.contains("return") && !between.contains('?'));
}

/// Before the log, which is the first thing the start may write, and a refusal ends the start.
#[test]
fn dg3_the_manager_s_start_checks_the_roots_before_its_first_write() {
    let body = entry_fn("run_manager");
    let check = body.find("check_machine_roots(").expect("no check");
    let end = body
        .find("end_on_refusal(")
        .expect("a refusal ends nothing");
    let log = body.find("let log").expect("the log");
    assert!(check < log && end < log, "{body}");
    let arguments = call_arguments(&body, "end_on_refusal");
    let after = &body[end + "end_on_refusal(".len() + arguments.len()..];
    assert!(after.starts_with(")?;"), "the refusal is passed over");
}

/// The installers' DACL, and SYSTEM the owner.
#[test]
fn dg3_a_root_is_made_with_the_installers_dacl_and_system_its_owner() {
    for (wxs, component) in [
        (
            include_str!("../../../../installer/private-ai-framework.wxs"),
            "Id=\"MachineDataRoot\"",
        ),
        (
            include_str!("../../../../installer/llama.cpp.wxs"),
            "Id=\"EngineDataRoot\"",
        ),
    ] {
        let tail = &wxs[wxs.find(component).expect(component)..];
        let sddl = &tail[tail.find("Sddl=\"").unwrap() + "Sddl=\"".len()..];
        let sddl = &sddl[..sddl.find('"').unwrap()];
        // AI only says that inheritance was worked out: on a new folder it says nothing.
        let wanted = format!("O:SY{}", sddl.replacen("D:PAI", "D:P", 1));
        assert_eq!(MACHINE_ROOT_SDDL, wanted, "{component}");
    }
}

/// The SID of the account the test runs as.
#[cfg(windows)]
fn dg3_me() -> String {
    let system = std::env::var_os("SystemRoot").expect("SystemRoot");
    let out = std::process::Command::new(Path::new(&system).join(r"System32\whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .expect("whoami");
    let text = String::from_utf8_lossy(&out.stdout);
    let sid = text.trim().trim_end_matches('"').rsplit('"').next();
    let sid = sid.unwrap_or_default().to_string();
    assert!(sid.starts_with("S-1-"), "{text}");
    sid
}

#[cfg(windows)]
fn dg3_icacls(folder: &Path, args: &[&str]) {
    let done = std::process::Command::new("icacls")
        .arg(folder)
        .args(args)
        .output()
        .expect("icacls");
    assert!(done.status.success(), "{done:?}");
}

/// A real folder of the test's own account, and a junction to it: what is read, and the refusal.
#[cfg(windows)]
#[test]
fn dg3_a_real_folder_of_another_account_and_a_junction_to_it_are_refused() {
    use super::folders::read_machine_folder;
    let me = dg3_me();
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("private-ai");
    // The whole DACL is set: `icacls` keeps the explicit entries a new folder may come with
    // where its parent gives it nothing to inherit. Everyone's entry is inherit-only.
    let sddl = format!("D:P(A;OICI;FA;;;{me})(A;OICIIO;0x1200a9;;;WD)");
    super::folders::secure_folder_alone(&folder, &sddl).unwrap();
    // An elevated runner's folders are the Administrators': the owner is set by hand.
    dg3_icacls(&folder, &["/setowner", &format!("*{me}")]);

    let read = read_machine_folder(&folder).unwrap();
    assert_eq!(read.owner, me);
    assert!(read.real_folder);
    let mut entries = read.entries.clone().expect("a DACL");
    entries.sort();
    let mut wanted = vec![(me, 0x1f01ff), ("S-1-1-0".to_string(), 0x1200a9)];
    wanted.sort();
    assert_eq!(entries, wanted, "the inherit-only entry included");
    let refused = judge_machine_folder(&folder, MachineFolderKind::Root, Ok(read));
    assert!(refused.is_err());

    let link = root.path().join("link");
    let _junction = s10c_junction(&link, &folder);
    let read = read_machine_folder(&link).unwrap();
    assert!(!read.real_folder, "the link is followed");
    assert!(judge_machine_folder(&link, MachineFolderKind::Fixed, Ok(read)).is_err());
    // A file in a folder's place is no folder, and a missing one reads as missing.
    let file = root.path().join("file");
    std::fs::write(&file, "x").unwrap();
    assert!(!read_machine_folder(&file).unwrap().real_folder);
    let missing = read_machine_folder(&root.path().join("none")).unwrap_err();
    assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
}

/// A junction to a folder of another owner, Windows' own: what is read is the junction's. The
/// path is opened once, so nothing can be put in its place between two readings.
#[cfg(windows)]
#[test]
fn dg3_a_junction_is_read_itself_from_one_handle() {
    use super::folders::read_machine_folder;
    let root = tempfile::tempdir().unwrap();
    let windows = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot"));
    let link = root.path().join("link");
    let _junction = s10c_junction(&link, &windows);
    let beside = root.path().join("beside");
    std::fs::create_dir(&beside).unwrap();

    let read = read_machine_folder(&link).unwrap();
    let target = read_machine_folder(&windows).unwrap();
    let beside = read_machine_folder(&beside).unwrap();
    assert_ne!(target.owner, beside.owner, "the control: another owner");
    assert_ne!(target.entries, beside.entries, "the control: other entries");
    assert!(target.real_folder && !read.real_folder);
    assert_eq!((read.owner, read.entries), (beside.owner, beside.entries));

    let folders = s10c_source(include_str!("windows/folders.rs"));
    let body = s10c_fn(&folders, "\npub fn read_machine_folder(", "\n}\n");
    let body = &body[body.find('{').expect("its body")..];
    let words = body.split(|c: char| !c.is_alphanumeric() && c != '_');
    assert_eq!(words.filter(|w| *w == "path").count(), 1, "{body}");
}

/// A root's entry of a type the check does not know is refused, however little it allows; one
/// that denies takes rights away and passes. A fixed folder's entries are still not judged.
#[cfg(windows)]
#[test]
fn dg3_an_entry_of_an_unknown_type_is_refused_and_one_that_denies_passes() {
    let me = dg3_me();
    let root = tempfile::tempdir().unwrap();
    let verdicts = |name: &str, entry: &str| {
        let folder = root.path().join(name);
        let sddl = format!("D:P{entry}(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x1200a9;;;{me})");
        super::folders::secure_folder_alone(&folder, &sddl).unwrap();
        [MachineFolderKind::Root, MachineFolderKind::Fixed].map(|kind| {
            let read = super::folders::read_machine_folder(&folder);
            // The owner is the test's own account: only the entries are asked about here.
            let read = read.map(|read| MachineFolder {
                owner: DG3_SYSTEM.into(),
                ..read
            });
            judge_machine_folder(&folder, kind, read)
        })
    };
    // Guests, denied everything.
    assert_eq!(verdicts("denies", "(D;;FA;;;BG)"), [Ok(()), Ok(())]);
    // Everybody may read, on a condition.
    let [as_root, as_fixed] = verdicts("callback", "(XA;;FR;;;WD;(Member_of {SID(BA)}))");
    let said = as_root.expect_err("an entry of an unknown type is passed over");
    assert!(said.contains("callback"), "the folder is named: {said}");
    assert_eq!(as_fixed, Ok(()));
}

/// The owner and the DACL come with the folder: when the owner is refused, as SYSTEM is to an
/// account that is not it, no folder is left. SYSTEM making it is seen in CI alone.
#[cfg(windows)]
#[test]
fn dg3_a_root_is_made_with_its_owner_and_dacl_or_not_at_all() {
    use super::folders::{make_machine_root, read_machine_folder};
    let me = dg3_me();
    let root = tempfile::tempdir().unwrap();
    let mine = root.path().join("mine");
    let sddl = format!("O:{me}D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;{me})");
    make_machine_root(&mine, &sddl).unwrap();
    let dacl = sddl_of(&mine);
    assert!(dacl.starts_with("D:P"), "it inherits: {dacl}");
    assert_eq!(read_machine_folder(&mine).unwrap().owner, me);
    // One that is there is left as it is.
    make_machine_root(&mine, "D:P(A;;FA;;;WD)").expect("one already there");
    assert_eq!(sddl_of(&mine), dacl);

    let system = root.path().join("system");
    match make_machine_root(&system, MACHINE_ROOT_SDDL) {
        Ok(()) => assert_eq!(read_machine_folder(&system).unwrap().owner, DG3_SYSTEM),
        Err(_) => assert!(!system.exists(), "made before its owner was set"),
    }
}

// ── ST1 (ARCHITECTURE.md, "The observer on Windows", (5b)): the copy of the engine's output ──

/// Each chunk is one read; `seen` is told its number (from 1) before it is handed out, 0 the end.
struct St1Chunks<F: FnMut(u64)> {
    chunks: std::collections::VecDeque<Vec<u8>>,
    handed: u64,
    seen: F,
}

impl<F: FnMut(u64)> std::io::Read for St1Chunks<F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(mut chunk) = self.chunks.pop_front() else {
            return Ok(0);
        };
        self.handed += 1;
        (self.seen)(self.handed);
        let n = chunk.len().min(buf.len());
        buf[..n].copy_from_slice(&chunk[..n]);
        if n < chunk.len() {
            self.chunks.push_front(chunk.split_off(n));
            self.handed -= 1;
        }
        Ok(n)
    }
}

fn st1_chunks<F: FnMut(u64)>(chunks: &[&[u8]], seen: F) -> St1Chunks<F> {
    St1Chunks {
        chunks: chunks.iter().map(|c| c.to_vec()).collect(),
        handed: 0,
        seen,
    }
}

/// 2026-12-26T11:01:47.000000Z in microseconds after 1970.
const ST1_AT: u64 = 1_798_282_907_000_000;

/// What the copy writes of `chunks` when the clock never moves.
fn st1_copy(chunks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    copy_stamped(&mut st1_chunks(chunks, |_| {}), &mut out, &mut || ST1_AT);
    out
}

fn st1_line(text: &[u8]) -> Vec<u8> {
    let mut line = b"2026-12-26T11:01:47.000000Z ".to_vec();
    line.extend_from_slice(text);
    line.push(b'\n');
    line
}

/// The stamp is the time the line's end was read, not its beginning.
#[test]
fn st1_two_lines_arriving_in_parts_are_each_stamped_at_their_end() {
    let part = std::cell::Cell::new(0u64);
    let mut from = st1_chunks(&[b"fir", b"st\nsec", b"ond\n"], |n| part.set(n));
    let mut out = Vec::new();
    copy_stamped(&mut from, &mut out, &mut || ST1_AT + part.get());
    assert_eq!(
        String::from_utf8_lossy(&out),
        "2026-12-26T11:01:47.000002Z first\n2026-12-26T11:01:47.000003Z second\n"
    );
}

#[test]
fn st1_an_empty_line_is_the_stamp_and_the_space() {
    assert_eq!(st1_copy(&[b"\n"]), st1_line(b""));
}

/// Pieces of 32 KiB, each a line with its stamp; a line of exactly 32 KiB is one.
#[test]
fn st1_a_line_over_32_kib_is_written_in_stamped_pieces() {
    const PIECE: usize = 32 * 1024;
    let mut long = vec![b'a'; 2 * PIECE + 100];
    long.push(b'\n');
    long.extend(vec![b'b'; PIECE]);
    long.push(b'\n');
    let mut wanted = st1_line(&vec![b'a'; PIECE]);
    wanted.extend(st1_line(&vec![b'a'; PIECE]));
    wanted.extend(st1_line(&[b'a'; 100]));
    wanted.extend(st1_line(&vec![b'b'; PIECE]));
    let got = st1_copy(&[&long]);
    let lengths = |text: &[u8]| {
        text.split_inclusive(|b| *b == b'\n')
            .map(<[u8]>::len)
            .collect::<Vec<_>>()
    };
    assert_eq!(lengths(&got), lengths(&wanted));
    assert!(got == wanted, "same lengths, other bytes");
}

#[test]
fn st1_a_last_line_with_no_newline_is_written() {
    let mut wanted = st1_line(b"one");
    wanted.extend(st1_line(b"tail"));
    assert_eq!(st1_copy(&[b"one\nta", b"il"]), wanted);
}

/// A log that cannot be written (a full disk) never stops the reading: the server's prints
/// would fail against a closed pipe.
#[test]
fn st1_every_write_failing_the_output_is_still_read_to_its_end() {
    struct Full;
    impl std::io::Write for Full {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::StorageFull.into())
        }
    }
    let mut from = st1_chunks(&[b"one\n", b"two\n", b"three"], |_| {});
    copy_stamped(&mut from, &mut Full, &mut || ST1_AT);
    assert!(from.chunks.is_empty(), "unread: {:?}", from.chunks);
}

/// Once writes work again the lines are written again; the ones of the meantime are gone.
#[test]
fn st1_the_lines_are_written_again_once_writes_work() {
    struct Sometimes<'a>(&'a std::cell::Cell<bool>, Vec<u8>);
    impl std::io::Write for Sometimes<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if !self.0.get() {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            self.1.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let works = std::cell::Cell::new(false);
    let mut from = st1_chunks(&[b"lost\n", b"kept\n"], |n| works.set(n >= 2));
    let mut to = Sometimes(&works, Vec::new());
    copy_stamped(&mut from, &mut to, &mut || ST1_AT);
    assert_eq!(
        String::from_utf8_lossy(&to.1),
        String::from_utf8_lossy(&st1_line(b"kept"))
    );
}

// ── KF1: opening what an engine closed to its own account ──────────
// ARCHITECTURE.md, "The folder the engine keeps to itself".

/// The owner has no entry: it may read and set the DACL, not list the folder. The second entry
/// gives everyone `SYNCHRONIZE` alone, which every open asks and an owner is not given by itself.
#[cfg(windows)]
const KF1_NO_OWNER_ENTRY: &str = "D:P(A;OICI;FA;;;SY)(A;;0x100000;;;WD)";

/// Whether the process token holds the restore privilege (an elevated run), enabled or not.
#[cfg(windows)]
fn kf1_holds_restore() -> bool {
    let system = std::env::var_os("SystemRoot").expect("SystemRoot");
    let out = std::process::Command::new(Path::new(&system).join(r"System32\whoami.exe"))
        .arg("/priv")
        .output()
        .expect("whoami");
    String::from_utf8_lossy(&out.stdout).contains("SeRestorePrivilege")
}

#[cfg(windows)]
#[test]
fn kf1_without_the_privileges_it_is_an_error_and_no_dacl_changes() {
    use windows_sys::Win32::Foundation::ERROR_NOT_ALL_ASSIGNED;
    if kf1_holds_restore() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let file = state.join("kept");
    std::fs::write(&file, "x").unwrap();
    let before = (sddl_of(&state), sddl_of(&file));
    let sddl = format!("D:P(A;OICI;FA;;;{})", dg3_me());

    let failed = super::folders::open_closed_folder(&state, &sddl);

    let error = failed.expect_err("no privilege is held");
    assert_eq!(
        error.raw_os_error(),
        Some(ERROR_NOT_ALL_ASSIGNED as i32),
        "{error}"
    );
    assert_eq!((sddl_of(&state), sddl_of(&file)), before);
}

#[cfg(windows)]
#[test]
fn kf1_the_walk_opens_a_folder_whose_owner_has_no_entry_and_it_can_be_removed() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    let closed = state.join("home");
    std::fs::create_dir_all(&closed).unwrap();
    std::fs::write(closed.join("token"), "x").unwrap();
    super::folders::secure_folder_alone(&closed, KF1_NO_OWNER_ENTRY).unwrap();
    assert!(std::fs::read_dir(&closed).is_err(), "the control: closed");

    let sddl = format!("D:P(A;OICI;FA;;;{})", dg3_me());
    super::folders::secure_folder(&state, &sddl).unwrap();

    std::fs::remove_dir_all(&state).unwrap();
}

#[cfg(windows)]
#[test]
fn kf1_a_junction_in_a_closed_folder_leaves_its_target_its_dacl_and_files() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let file = outside.join("kept");
    std::fs::write(&file, "x").unwrap();
    let before = (sddl_of(&outside), sddl_of(&file));
    let state = root.path().join("state");
    let closed = state.join("home");
    std::fs::create_dir_all(&closed).unwrap();
    let _link = s10c_junction(&closed.join("link"), &outside);
    super::folders::secure_folder_alone(&closed, KF1_NO_OWNER_ENTRY).unwrap();

    let sddl = format!("D:P(A;OICI;FA;;;{})", dg3_me());
    super::folders::secure_folder(&state, &sddl).unwrap();
    std::fs::remove_dir_all(&state).unwrap();

    assert_eq!((sddl_of(&outside), sddl_of(&file)), before);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "x");
}

#[cfg(windows)]
#[test]
#[ignore = "needs an elevated administrator: the restore and backup privileges"]
fn kf1_elevated_a_folder_that_denies_its_owner_is_opened() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    let closed = state.join("home");
    std::fs::create_dir_all(&closed).unwrap();
    std::fs::write(closed.join("token"), "x").unwrap();
    super::folders::secure_folder(&closed, CLOSED_TO_ITS_OWNER).unwrap();
    let sddl = format!("D:P(A;OICI;FA;;;{})", dg3_me());
    assert!(
        super::folders::secure_folder_alone(&closed, &sddl).is_err(),
        "the control: the owner may not set it"
    );

    super::folders::open_closed_folder(&state, &sddl).unwrap();

    std::fs::remove_dir_all(&state).unwrap();
}

/// No impersonation token is left on the thread, after a success and after a failure.
#[cfg(windows)]
#[test]
#[ignore = "needs an elevated administrator: the restore and backup privileges"]
fn kf1_elevated_the_thread_holds_no_privilege_afterwards() {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NO_TOKEN, HANDLE};
    use windows_sys::Win32::Security::TOKEN_QUERY;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};
    let no_token = || {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: the pseudo handle of this thread and a valid out pointer.
        let opened = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut token) };
        // SAFETY: reads this thread's last error.
        opened == 0 && unsafe { GetLastError() } == ERROR_NO_TOKEN
    };
    let root = tempfile::tempdir().unwrap();
    let sddl = format!("D:P(A;OICI;FA;;;{})", dg3_me());

    super::folders::open_closed_folder(&root.path().join("state"), &sddl).unwrap();
    assert!(no_token(), "after a success");

    let file = root.path().join("file");
    std::fs::write(&file, "x").unwrap();
    assert!(super::folders::open_closed_folder(&file, &sddl).is_err());
    assert!(no_token(), "after a failure");
}
