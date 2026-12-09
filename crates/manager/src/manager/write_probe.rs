//! CM8 (`ARCHITECTURE.md`, "DW1 to DW7 and the dedup key"): the `probe-write`
//! child and the warning it fed are retired. The module keeps only the
//! supplementary group list for the instance account, used by the download
//! jobs, the adoption and the file removal.

/// The groups the instance account runs with: the account's primary gid, its
/// `getgrouplist` result, and the gids of `render` and `video` when they exist.
/// De-duplicated, first occurrence kept.
pub fn probe_group_list(
    primary: u32,
    account_groups: &[u32],
    render: Option<u32>,
    video: Option<u32>,
) -> Vec<u32> {
    let mut list: Vec<u32> = Vec::new();
    for gid in std::iter::once(primary)
        .chain(account_groups.iter().copied())
        .chain(render)
        .chain(video)
    {
        if !list.contains(&gid) {
            list.push(gid);
        }
    }
    list
}

#[cfg(test)]
#[path = "write_probe_tests.rs"]
mod tests;
