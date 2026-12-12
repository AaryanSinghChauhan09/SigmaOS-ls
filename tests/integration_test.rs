use pretty_assertions::assert_eq;
use sigmaos_ls::{parse_args, run, LsMode, LsOptions};
use std::fs;
use std::path::PathBuf;

fn fixture(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigls-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("b.txt"), b"hello").unwrap();
    fs::write(dir.join("a.rs"), b"fn main() {}\n").unwrap();
    fs::write(dir.join("sub/c.md"), b"# c\n").unwrap();
    dir
}

fn run_ls(args: &[&str]) -> (String, String, i32) {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (opts, files) = parse_args(&owned).unwrap();
    run(&files, &opts)
}

#[test]
fn arrange_act_assert_plain_listing() {
    // Arrange
    let dir = fixture("plain");
    let path = dir.to_str().unwrap().to_string();

    // Act
    let (out, err, code) = run_ls(&["-1", &path]);

    // Assert
    assert_eq!(code, 0);
    assert_eq!(err, "");
    assert_eq!(out, "a.rs\nb.txt\nsub\n");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn long_format_has_total_and_fields() {
    // Arrange
    let dir = fixture("long");
    let path = dir.to_str().unwrap().to_string();

    // Act
    let (out, _, code) = run_ls(&["-l", &path]);

    // Assert
    assert_eq!(code, 0);
    assert!(out.starts_with("total "));
    assert!(out.contains(" a.rs\n"));
    assert!(out.contains('d'));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn recursive_lists_subdirs() {
    // Arrange
    let dir = fixture("rec");
    let path = dir.to_str().unwrap().to_string();

    // Act
    let (out, _, code) = run_ls(&["-R", &path]);

    // Assert
    assert_eq!(code, 0);
    assert!(out.contains(&format!("{}:", path)));
    assert!(out.contains(&format!("{}/sub:", path.trim_end_matches('/'))));
    assert!(out.contains("c.md"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn quoting_style_c_quotes_names() {
    // Arrange
    let dir = std::env::temp_dir().join(format!("sigls-q-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("sp ace"), b"x").unwrap();
    let path = dir.to_str().unwrap().to_string();

    // Act
    let (out, _, _) = run_ls(&["-Q", &path]);

    // Assert
    assert!(out.contains("\"a.txt\"") || out.contains("\"sp ace\""));
    assert!(out.contains("\"sp ace\""));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_operand_errors() {
    // Arrange / Act
    let (out, err, code) = run_ls(&["/nonexistent-sigls-path-xyz"]);

    // Assert
    assert_eq!(code, 2);
    assert_eq!(out, "");
    assert!(err.contains("cannot access"));
    assert!(err.contains("'/nonexistent-sigls-path-xyz'"));
}

#[test]
fn dir_mode_is_columns_with_escape() {
    // Arrange
    let dir = fixture("dirmode");
    let path = dir.to_str().unwrap().to_string();
    let opts = LsOptions {
        mode: LsMode::Dir,
        quote: sigmaos_ls::QuoteStyle::Escape,
        format: sigmaos_ls::Format::Vertical,
        ..Default::default()
    };
    let files = vec![path];

    // Act
    let (out, _, code) = sigmaos_ls::run_prog("dir", &files, &opts);

    // Assert
    assert_eq!(code, 0);
    assert!(out.contains("a.rs"));
    let _ = fs::remove_dir_all(&dir);
}
