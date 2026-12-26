//! Tests of the parts that ask nothing of Windows: they run on every OS.

use super::*;

#[test]
fn dg7_the_environment_is_the_exact_list_sorted_by_name() {
    let got = environment(
        r"C:\Windows",
        r"C:\Windows\SystemTemp",
        r"C:\ProgramData",
        r"C:\Program Files",
    )
    .unwrap();
    let got: Vec<(&str, &str)> = got.iter().map(|(n, v)| (*n, v.as_str())).collect();
    assert_eq!(
        got,
        [
            ("ALLUSERSPROFILE", r"C:\ProgramData"),
            ("ComSpec", r"C:\Windows\System32\cmd.exe"),
            ("Path", r"C:\Windows\System32"),
            (
                "PATHEXT",
                ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC"
            ),
            ("ProgramData", r"C:\ProgramData"),
            ("ProgramFiles", r"C:\Program Files"),
            (
                "PSModulePath",
                r"C:\Windows\System32\WindowsPowerShell\v1.0\Modules"
            ),
            ("SystemDrive", "C:"),
            ("SystemRoot", r"C:\Windows"),
            ("TEMP", r"C:\Windows\SystemTemp"),
            ("TMP", r"C:\Windows\SystemTemp"),
            ("windir", r"C:\Windows"),
        ]
    );
}

#[test]
fn dg7_a_folder_that_does_not_start_with_a_drive_makes_no_environment() {
    let good = r"C:\good";
    assert!(environment(good, good, good, good).is_some());
    for bad in ["", "data", r"\data", "C:", "C:data", r"%SystemDrive%\data"] {
        assert_eq!(environment(bad, good, good, good), None, "{bad:?}");
        assert_eq!(environment(good, good, bad, good), None, "{bad:?}");
        assert_eq!(environment(good, good, good, bad), None, "{bad:?}");
    }
}

#[test]
fn dg7_the_block_ends_each_variable_and_itself_with_a_nul() {
    let got = block(&[("A", "1".to_string()), ("b", "è".to_string())]);
    assert_eq!(got, "A=1\0b=è\0\0".encode_utf16().collect::<Vec<u16>>());
}

#[test]
fn dg7_the_temporary_folder_is_system_temp_else_temp() {
    let system_temp = r"C:\Windows\SystemTemp";
    assert_eq!(
        temp_folder(r"C:\Windows", |p| p == system_temp),
        system_temp
    );
    assert_eq!(temp_folder(r"C:\Windows", |_| false), r"C:\Windows\Temp");
}

#[test]
fn dg7_a_quoted_absolute_program_is_taken_without_its_quotes() {
    assert_eq!(
        program(r#""C:\Program Files\a b\c.exe" --say "D:\x y""#),
        Some(r"C:\Program Files\a b\c.exe")
    );
    assert_eq!(program(r#""C:\a\c.exe""#), Some(r"C:\a\c.exe"));
}

#[test]
fn dg7_any_other_command_line_names_no_program() {
    for refused in [
        "",
        " ",
        r#""""#,
        r"C:\Windows\System32\cmd.exe /c exit",
        r"C:\Program Files\a\c.exe",
        r#""C:\a\c.exe"#,
        r#""c.exe" /x"#,
        r#""a\c.exe""#,
        r#""..\c.exe""#,
        r#""\a\c.exe""#,
        r#""C:c.exe""#,
        r#"c.exe "C:\a\c.exe""#,
    ] {
        assert_eq!(program(refused), None, "{refused:?}");
    }
}

#[test]
fn dg7_a_panic_is_a_failed_action_and_an_answer_passes() {
    assert_eq!(guarded(|| 7), 7);
    assert_eq!(guarded(|| panic!("a test's panic")), INSTALL_FAILURE);
}
