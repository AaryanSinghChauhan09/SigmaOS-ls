use pretty_assertions::assert_eq;
use sigmaos_ls::{human_size, list_dir, mode_string, LsOpts};
use std::fs;

#[test]
fn lists_sorted() {
    let dir = std::env::temp_dir().join(format!("sigls-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("b"), b"x").unwrap();
    fs::write(dir.join("a"), b"y").unwrap();
    fs::create_dir(dir.join("c")).unwrap();
    let entries = list_dir(dir.to_str().unwrap(), &LsOpts::default()).unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].name, "a");
    assert_eq!(entries[2].name, "c");
    assert!(entries[2].is_dir);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mode_string_dir() {
    let e = sigmaos_ls::Entry {
        name: "d".into(),
        path: String::new(),
        is_dir: true,
        is_symlink: false,
        size: 0,
        mode: 0o755,
        uid: 0,
        gid: 0,
        mtime: 0,
        nlink: 2,
    };
    assert!(mode_string(&e).starts_with('d'));
}

#[test]
fn human() {
    assert_eq!(human_size(2048), "2.0K");
}
