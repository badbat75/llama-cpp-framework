//! FW3: the question asked to the real firewall of the machine; it only reads.

use super::there;
use ::windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

const NO_RULE: &str = "Private AI test: a rule nobody makes 7f3c91d2";

#[test]
fn fw3_the_firewall_says_a_rule_is_not_there() {
    assert_eq!(there(NO_RULE), Ok(false));
}

/// A thread that holds COM in the other mode is asked from, and keeps it.
#[test]
fn fw3_a_thread_with_com_of_its_own_can_ask() {
    // SAFETY: this thread's COM, released below once.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .expect("COM on this thread");
    let answers = [there(NO_RULE), there(NO_RULE)];
    // SAFETY: the pair of the call above.
    let still = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    unsafe {
        CoUninitialize();
        CoUninitialize();
    }
    assert_eq!(answers, [Ok(false), Ok(false)]);
    assert_eq!(still.0, 1, "S_FALSE: COM was still held");
}
