//! The number a patched MaaCore may be published with (`core-patch/may-publish.sh`, which `core.yml` runs).
#![cfg(unix)]

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn core_patch() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core-patch")
}

/// The script of this folder asked about a release with these files in it: its answer, or what it refuses with.
fn ask(folder: &Path, tag: &str, published: &[&str]) -> Result<String, String> {
    let mut asked = Command::new("sh").arg(folder.join("may-publish.sh")).arg(tag).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // A refusal may come before the names are read.
    let _ = asked.stdin.take().unwrap().write_all(published.iter().map(|name| format!("{name}\n")).collect::<String>().as_bytes());
    let output = asked.wait_with_output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if output.status.success() { Ok(text(&output.stdout)) } else { Err(text(&output.stderr)) }
}

#[test]
fn a_published_number_only_goes_up() {
    let folder = tempfile::tempdir().unwrap();
    let (at, files) = (folder.path(), folder.path().join("files"));
    std::fs::create_dir_all(&files).unwrap();
    std::fs::copy(core_patch().join("may-publish.sh"), at.join("may-publish.sh")).unwrap();
    std::fs::write(at.join("base"), "v6.24.0\n").unwrap();
    let number = |patch: u32| std::fs::write(files.join("MaaCPFS.h"), format!("inline constexpr uint32_t PatchNumber = {patch};\n")).unwrap();
    let file = |patch: &str| format!("MaaCore-v6.24.0-{patch}maacpfs-linux-x86_64.gz");

    number(1);
    assert_eq!(ask(at, "v6.24.0", &[]), Ok("1".into()), "the first for this MAA release");
    let there = [file(""), file("patch9-"), file("patch10-")];
    let there: Vec<&str> = there.iter().map(String::as_str).collect();
    assert!(ask(at, "v6.24.0", &there).unwrap_err().contains("raise PatchNumber above 10"));
    number(10);
    assert_eq!(ask(at, "v6.24.0", &there), Ok("10".into()), "the systems that failed the first time");
    number(11);
    assert_eq!(ask(at, "v6.24.0", &there), Ok("11".into()));
    // For a new MAA release before `base` was moved and the number set back.
    assert!(ask(at, "v6.25.0", &[]).unwrap_err().contains("put v6.25.0 into core-patch/base"));
    // A list that cannot be read is not an empty one.
    let unread = Command::new("sh").arg(at.join("may-publish.sh")).arg("v6.24.0").stdin(std::fs::File::open(at).unwrap()).output().unwrap();
    assert!(!unread.status.success());
    std::fs::write(files.join("MaaCPFS.h"), "").unwrap();
    assert!(ask(at, "v6.24.0", &[]).unwrap_err().contains("no patch number"));
}

#[test]
fn the_number_of_this_patch_is_found() {
    let base = std::fs::read_to_string(core_patch().join("base")).unwrap();
    assert!(ask(&core_patch(), base.trim(), &[]).unwrap().parse::<u32>().unwrap() >= 1);
}
