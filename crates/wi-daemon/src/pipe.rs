//! Named-pipe path helper scoped per Windows user SID hash.

/// Returns `\\.\pipe\wi-v1-<16-hex-sid-hash>` so concurrent user sessions never collide.
pub fn user_pipe_path(user_sid: &str) -> String {
    let hash = blake3::hash(user_sid.as_bytes());
    let short = &hash.to_hex()[..16];
    format!(r"\\.\pipe\wi-v1-{short}")
}
