//! The section text a model profile revision covers (LO1): a last line ending in a lone `\r`
//! is the same section as the same line with its `\n` added.

use super::*;

#[test]
fn a_lone_cr_at_the_end_has_the_text_of_the_line_break() {
    let without = section_body("[alpha]\nctx-size = 8\r", "alpha");
    let with = section_body("[alpha]\nctx-size = 8\r\n", "alpha");
    assert_eq!(without, with);
    assert_eq!(without, "[alpha]\nctx-size = 8");
}
