//! Which configuration keys hold what is never stored or sent on: one rule for
//! every record made of configuration keys.

/// Keys never stored: credentials and the endpoints of other services.
pub fn is_secret(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    let compact: String = k.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    compact.contains("apikey")
        || k.contains("secret")
        || k.contains("password")
        || k.contains("auth")
        || k.ends_with("token")
        || k.ends_with("url")
}
