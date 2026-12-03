// SPDX-License-Identifier: GPL-3.0-or-later
use std::process::Command;

#[test]
fn invalid_pack_fails_instead_of_skipping_its_previews() {
    let root = std::env::temp_dir().join(format!("rusty-preview-invalid-{}", std::process::id()));
    let pack = root.join("broken-pack");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(pack.join("pack.json"), "not valid JSON").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_render-previews"))
        .args(["--root", root.to_str().unwrap(), "--set", "all", "--yes"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Invalid content pack"));
}
