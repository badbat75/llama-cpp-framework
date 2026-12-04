//! The model profile revision (LO1): a last line ending in a lone `\r` is the
//! same section as the same line with its `\n` added.

use super::*;

#[test]
fn a_lone_cr_at_the_end_has_the_revision_of_the_line_break() {
    let without = section_revision("models.ini", "[alpha]\nctx-size = 8\r", "alpha");
    let with = section_revision("models.ini", "[alpha]\nctx-size = 8\r\n", "alpha");
    assert_eq!(without, with);
}
