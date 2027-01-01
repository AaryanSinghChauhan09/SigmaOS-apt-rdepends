// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI integration tests for the apt-rdepends binary.

use std::process::Command;

const AVAIL: &str =
    "Package: bash\nVersion: 5.2-1\nDepends: libc6 (>= 2.36), libtinfo6 | libncurses6\n\n\
Package: libc6\nVersion: 2.36-9\nDepends: libgcc-s1\n\n\
Package: libgcc-s1\nVersion: 12.2.0-14\n\n\
Package: libtinfo6\nVersion: 6.4-4\nDepends: libc6\n\n\
Package: libncurses6\nVersion: 6.4-4\nDepends: libc6\n";

fn write_avail(dir: &std::path::Path) -> std::path::PathBuf {
    let p = dir.join("avail.txt");
    std::fs::write(&p, AVAIL).unwrap();
    p
}

#[test]
fn forward_tree() {
    let dir = std::env::temp_dir().join(format!("ard-fwd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avail = write_avail(&dir);
    let out = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .arg(format!("--avail={}", avail.display()))
        .arg("bash")
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("bash (= 5.2-1)"));
    assert!(s.contains("libc6 (= 2.36-9)"));
    assert!(s.contains("libtinfo6 (= 6.4-4)"));
    assert!(s.contains("libncurses6 (= 6.4-4)"));
    assert!(s.contains("libgcc-s1 (= 12.2.0-14)"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reverse_tree() {
    let dir = std::env::temp_dir().join(format!("ard-rev-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avail = write_avail(&dir);
    let out = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .args(["-r", &format!("--avail={}", avail.display()), "libc6"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("libc6 (= 2.36-9)"));
    assert!(s.contains("bash (= 5.2-1)"));
    assert!(s.contains("libtinfo6 (= 6.4-4)"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn unknown_package_fails() {
    let dir = std::env::temp_dir().join(format!("ard-unk-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avail = write_avail(&dir);
    let out = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .arg(format!("--avail={}", avail.display()))
        .arg("nosuchpkg")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let e = String::from_utf8(out.stderr).unwrap();
    assert!(e.contains("not in the package database"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn depth_limit() {
    let dir = std::env::temp_dir().join(format!("ard-d-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avail = write_avail(&dir);
    let out = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .args(["--depth=1", &format!("--avail={}", avail.display()), "bash"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("bash"));
    assert!(s.contains("libc6"));
    assert!(!s.contains("libgcc-s1"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn help_exits_zero() {
    let out = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("usage:"));
}

#[test]
fn version_and_json_output_work() {
    // Arrange
    let dir = std::env::temp_dir().join(format!("ard-json-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let avail = write_avail(&dir);

    // Act
    let ver = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .arg("--version")
        .output()
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_apt-rdepends"))
        .args(["--json", &format!("--avail={}", avail.display()), "bash"])
        .output()
        .unwrap();

    // Assert
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("apt-rdepends"));
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"nodes\":["));
    assert!(stdout.contains("\"package\":\"bash\""));
    std::fs::remove_dir_all(&dir).ok();
}
