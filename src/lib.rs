//! ls — list directory contents.
#![forbid(unsafe_code)]

use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub mtime: i64,
    pub nlink: u64,
}

#[derive(Debug, Default, Clone)]
pub struct LsOpts {
    pub all: bool,
    pub almost_all: bool,
    pub long: bool,
    pub classify: bool,
    pub human: bool,
    pub inode: bool,
    pub numeric: bool,
    pub reverse: bool,
    pub recursive: bool,
    pub size_sort: bool,
    pub time_sort: bool,
    pub one_per_line: bool,
    pub color: bool,
}

/// List a directory.
pub fn list_dir(path: &str, opts: &LsOpts) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for e in fs::read_dir(path)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if !opts.all && !opts.almost_all && name.starts_with('.') {
            continue;
        }
        if (name == "." || name == "..") && !opts.all {
            continue;
        }
        let p = e.path();
        let md = fs::symlink_metadata(&p)?;
        let ft = md.file_type();
        out.push(Entry {
            name,
            path: p.to_string_lossy().into_owned(),
            is_dir: ft.is_dir(),
            is_symlink: ft.is_symlink(),
            size: md.len(),
            mode: md.permissions().mode(),
            uid: md.uid(),
            gid: md.gid(),
            mtime: md.mtime(),
            nlink: md.nlink(),
        });
    }
    sort_entries(&mut out, opts);
    Ok(out)
}

fn sort_entries(v: &mut [Entry], opts: &LsOpts) {
    if opts.size_sort {
        v.sort_by_key(|a| std::cmp::Reverse(a.size));
    } else if opts.time_sort {
        v.sort_by_key(|a| std::cmp::Reverse(a.mtime));
    } else {
        v.sort_by(|a, b| a.name.cmp(&b.name));
    }
    if opts.reverse {
        v.reverse();
    }
}

/// Format mode string.
pub fn mode_string(e: &Entry) -> String {
    let mut s = String::new();
    s.push(if e.is_dir {
        'd'
    } else if e.is_symlink {
        'l'
    } else {
        '-'
    });
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    for (bit, ch) in bits {
        s.push(if e.mode & bit != 0 { ch } else { '-' });
    }
    s
}

/// Format a long listing line.
pub fn format_long(e: &Entry, human: bool) -> String {
    let mode = mode_string(e);
    let size = if human {
        human_size(e.size)
    } else {
        e.size.to_string()
    };
    format!(
        "{} {:>3} {:>4} {:>4} {:>8} {}",
        mode, e.nlink, e.uid, e.gid, size, e.name
    )
}

/// Human-readable size.
pub fn human_size(n: u64) -> String {
    const U: [&str; 5] = ["", "K", "M", "G", "T"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n}")
    } else {
        format!("{v:.1}{}", U[i])
    }
}

/// Format time as "Mon DD HH:MM".
pub fn fmt_time(t: i64) -> String {
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let _ = y;
    format!(
        "{} {:02} {:02}:{:02}",
        months[(m - 1) as usize],
        d,
        secs / 3600,
        (secs % 3600) / 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
