//! Keeps the build on `vendor/wgpu-hal` until a wgpu release has its fix (root `Cargo.toml`, `[patch.crates-io]`).

/// Cargo only warns when a patch no longer fits the version it picked (a `cargo update` to 30.0.2), and the crash
/// at a display's resolution change on Windows would be back unseen. A package of the repo has no `source` in the lock.
#[test]
fn the_build_uses_the_patched_wgpu_hal() {
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).unwrap().replace('\r', "");
    let entries: Vec<&str> = lock.split("[[package]]").filter(|entry| entry.contains("\nname = \"wgpu-hal\"\n")).collect();
    assert_eq!(entries.len(), 1, "one wgpu-hal in the build");
    assert!(
        !entries[0].contains("\nsource = "),
        "wgpu-hal comes from crates.io again. If that release has wgpu's fix #11000 (`pending_acquire` in its \
         vulkan/swapchain/native.rs), delete vendor/wgpu-hal, the patch in Cargo.toml and this test; if not, go back to 30.0.1"
    );
}
