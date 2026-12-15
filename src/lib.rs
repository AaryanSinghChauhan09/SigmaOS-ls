//! ls — list directory contents (GNU-compatible behavior).
#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- options

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Default: columns on tty, one-per-line otherwise (ls only).
    Auto,
    One,
    /// -C: fill down columns.
    Vertical,
    /// -x: fill across rows.
    Across,
    /// -m: comma separated.
    Commas,
    /// -l: long format.
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeField {
    Modify,
    Access,
    Change,
    Birth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Extension,
    Width,
    Size,
    Version,
    None,
    /// -t or derived from -c/-u without -l.
    Time,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStyle {
    /// Raw bytes (piped ls default).
    Literal,
    /// -b / dir / vdir default: C escapes, no quotes.
    Escape,
    /// -Q: "..." always.
    C,
    /// --quoting-style=c-maybe.
    CMaybe,
    /// TTY ls default: '...' only when needed, $'..' for control chars.
    ShellEscape,
    /// --quoting-style=shell.
    Shell,
    /// --quoting-style=shell-always.
    ShellAlways,
    /// --quoting-style=shell-escape-always.
    ShellEscapeAlways,
    /// --quoting-style=locale / clocale: '...' C-style.
    Locale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Indicator {
    None,
    /// -p: '/' for directories only.
    Slash,
    /// --file-type: indicators but no '*'.
    FileType,
    /// -F: full classify including '*'.
    Classify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deref {
    Never,
    /// -L
    Always,
    /// -H
    Args,
    /// --dereference-command-line-symlink-to-dir
    ArgsToDir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LsMode {
    Ls,
    Dir,
    Vdir,
}

#[derive(Debug, Clone)]
pub struct LsOptions {
    pub mode: LsMode,
    pub all: bool,
    pub almost_all: bool,
    /// Last of -a/-A seen: 0 none, 1 almost-all, 2 all.
    pub dot_mode: u8,
    pub long: bool,
    pub no_group: bool,
    pub no_owner: bool,
    pub author: bool,
    pub numeric: bool,
    pub inode: bool,
    pub blocks: bool,
    pub human: bool,
    pub hide_control: bool,
    pub classify: Indicator,
    pub quote: QuoteStyle,
    /// True when quoting was explicitly selected by a flag/option.
    pub quote_set: bool,
    pub sort: Option<SortKey>,
    pub reverse: bool,
    pub recursive: bool,
    pub directory: bool,
    pub unsorted_f: bool,
    pub format: Format,
    pub format_explicit: bool,
    pub width: i64,
    pub tabsize: i64,
    pub color: ColorMode,
    pub time_field: TimeField,
    pub time_style: String,
    pub group_dirs_first: bool,
    pub dereference: Deref,
    pub context: bool,
    pub eol_nul: bool,
    pub dired: bool,
    /// human_output_opts bits for -s blocks and -l sizes.
    pub human_opts: u32,
    /// output_block_size for -s/total (default 1024).
    pub block_size: u64,
    /// file_output_block_size for -l sizes (default 1).
    pub file_block_size: u64,
    /// Separate human opts for file sizes (set by -h/--si/--block-size).
    pub file_human_opts: u32,
    pub kibibytes: bool,
    pub block_size_explicit: bool,
    pub ignores: Vec<String>,
    pub hide: Vec<String>,
}

// human() option bits (mirroring gnulib human.h)
pub const H_AUTOSCALE: u32 = 1;
pub const H_SI: u32 = 2;
pub const H_BASE_1024: u32 = 4;
pub const H_B: u32 = 8;
/// human_group_digits ('-prefixed --block-size specs); unused by human_readable.
pub const H_GROUP_DIGITS: u32 = 16;

impl Default for LsOptions {
    fn default() -> Self {
        Self {
            mode: LsMode::Ls,
            all: false,
            almost_all: false,
            dot_mode: 0,
            long: false,
            no_group: false,
            no_owner: false,
            author: false,
            numeric: false,
            inode: false,
            blocks: false,
            human: false,
            hide_control: false,
            classify: Indicator::None,
            quote: QuoteStyle::Literal,
            quote_set: false,
            sort: None,
            reverse: false,
            recursive: false,
            directory: false,
            unsorted_f: false,
            format: Format::Auto,
            format_explicit: false,
            width: -1,
            tabsize: -1,
            color: ColorMode::Auto,
            time_field: TimeField::Modify,
            time_style: String::new(),
            group_dirs_first: false,
            dereference: Deref::Never,
            context: false,
            eol_nul: false,
            dired: false,
            human_opts: 0,
            block_size: 0,
            file_block_size: 1,
            file_human_opts: 0,
            kibibytes: false,
            block_size_explicit: false,
            ignores: Vec::new(),
            hide: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------- entries

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileType {
    Unknown,
    Fifo,
    Char,
    Dir,
    Block,
    Normal,
    Symlink,
    Sock,
    /// Command-line directory operand pending content listing.
    ArgDir,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    /// Path used for stat/readlink (dir prefix + name for dir entries).
    pub path: PathBuf,
    /// Display name for dir headers (realname for deref'd symlink dirs).
    pub realname: Option<String>,
    pub stat_ok: bool,
    pub filetype: FileType,
    pub ino: u64,
    pub nlink: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub size: i64,
    pub blocks: i64,
    pub atime: (i64, i64),
    pub mtime: (i64, i64),
    pub ctime: (i64, i64),
    pub btime: Option<(i64, i64)>,
    pub rdev_major: u64,
    pub rdev_minor: u64,
    pub target: Option<String>,
    /// stat() of symlink target succeeded.
    pub linkok: bool,
    pub linkmode: u32,
    pub dev: u64,
}

impl Entry {
    fn is_dir_mode(mode: u32) -> bool {
        mode & 0o170000 == 0o040000
    }
    fn is_link_mode(mode: u32) -> bool {
        mode & 0o170000 == 0o120000
    }

    pub fn type_char(&self) -> char {
        if !self.stat_ok {
            return match self.filetype {
                FileType::Dir | FileType::ArgDir => 'd',
                FileType::Symlink => 'l',
                FileType::Normal => '-',
                FileType::Fifo => 'p',
                FileType::Sock => 's',
                FileType::Char => 'c',
                FileType::Block => 'b',
                FileType::Unknown => '?',
            };
        }
        match self.mode & 0o170000 {
            0o040000 => 'd',
            0o120000 => 'l',
            0o100000 => '-',
            0o010000 => 'p',
            0o140000 => 's',
            0o020000 => 'c',
            0o060000 => 'b',
            _ => '?',
        }
    }

    pub fn is_dir(&self) -> bool {
        if self.stat_ok {
            Self::is_dir_mode(self.mode)
        } else {
            matches!(self.filetype, FileType::Dir | FileType::ArgDir)
        }
    }
    pub fn is_symlink(&self) -> bool {
        if self.stat_ok {
            Self::is_link_mode(self.mode)
        } else {
            self.filetype == FileType::Symlink
        }
    }
    pub fn is_linked_directory(&self) -> bool {
        self.filetype == FileType::Dir
            || self.filetype == FileType::ArgDir
            || (self.linkok && Self::is_dir_mode(self.linkmode))
    }
    pub fn any_exec(&self) -> bool {
        self.stat_ok && self.mode & 0o111 != 0
    }
    pub fn time(&self, f: TimeField) -> (i64, i64) {
        match f {
            TimeField::Modify => self.mtime,
            TimeField::Access => self.atime,
            TimeField::Change => self.ctime,
            TimeField::Birth => self.btime.unwrap_or((-1, -1)),
        }
    }
}

// ---------------------------------------------------------------- stat

fn statx_path(path: &Path, follow: bool) -> Option<rustix::fs::Statx> {
    use rustix::fs::{statx, AtFlags, StatxFlags, CWD};
    let flags = if follow {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    let mask = StatxFlags::BASIC_STATS | StatxFlags::BTIME;
    statx(CWD, path, flags, mask).ok()
}

fn entry_from_statx(name: String, path: PathBuf, follow: bool) -> Option<Entry> {
    let sx = statx_path(&path, follow)?;
    let mode = sx.stx_mode as u32;
    let ft = if mode_is_dir(mode) {
        FileType::Dir
    } else if mode & 0o170000 == 0o120000 {
        FileType::Symlink
    } else if mode & 0o170000 == 0o010000 {
        FileType::Fifo
    } else if mode & 0o170000 == 0o140000 {
        FileType::Sock
    } else if mode & 0o170000 == 0o020000 {
        FileType::Char
    } else if mode & 0o170000 == 0o060000 {
        FileType::Block
    } else {
        FileType::Normal
    };
    let target = if ft == FileType::Symlink {
        fs::read_link(&path)
            .ok()
            .map(|t| t.to_string_lossy().into_owned())
    } else {
        None
    };
    let btime = if sx.stx_mask & rustix::fs::StatxFlags::BTIME.bits() != 0 {
        Some((sx.stx_btime.tv_sec, sx.stx_btime.tv_nsec as i64))
    } else {
        None
    };
    // linkok/linkmode filled by caller when needed
    Some(Entry {
        name,
        path,
        realname: None,
        stat_ok: true,
        filetype: ft,
        ino: sx.stx_ino,
        nlink: sx.stx_nlink as u64,
        mode,
        uid: sx.stx_uid,
        gid: sx.stx_gid,
        size: sx.stx_size as i64,
        blocks: sx.stx_blocks as i64,
        atime: (sx.stx_atime.tv_sec, sx.stx_atime.tv_nsec as i64),
        mtime: (sx.stx_mtime.tv_sec, sx.stx_mtime.tv_nsec as i64),
        ctime: (sx.stx_ctime.tv_sec, sx.stx_ctime.tv_nsec as i64),
        btime,
        rdev_major: sx.stx_rdev_major as u64,
        rdev_minor: sx.stx_rdev_minor as u64,
        target,
        linkok: false,
        linkmode: 0,
        dev: ((sx.stx_dev_major as u64) << 32) | sx.stx_dev_minor as u64,
    })
}

fn filetype_of_mode(mode: u32) -> FileType {
    match mode & 0o170000 {
        0o040000 => FileType::Dir,
        0o120000 => FileType::Symlink,
        0o010000 => FileType::Fifo,
        0o140000 => FileType::Sock,
        0o020000 => FileType::Char,
        0o060000 => FileType::Block,
        _ => FileType::Normal,
    }
}

fn statx_err(path: &Path, follow: bool) -> String {
    match statx_path(path, follow) {
        Some(_) => String::new(),
        None => {
            // reproduce errno via a plain stat attempt
            match fs::symlink_metadata(path) {
                Err(e) => errstr(&e),
                Ok(md) => {
                    if follow {
                        match fs::metadata(path) {
                            Err(e) => errstr(&e),
                            Ok(_) => String::new(),
                        }
                    } else {
                        let _ = md;
                        String::new()
                    }
                }
            }
        }
    }
}

/// Quote an operand name for diagnostics (GNU locale-style 'name').
fn quote_diag(name: &str) -> String {
    format!("'{}'", name.replace('\'', "'\\''"))
}

fn mode_is_dir(mode: u32) -> bool {
    mode & 0o170000 == 0o040000
}

/// lstat an entry; on failure produce a stat_ok=false placeholder.
fn gobble(name: String, path: PathBuf, follow: bool, arg_dir: bool) -> Entry {
    match entry_from_statx(name.clone(), path.clone(), follow) {
        Some(mut e) => {
            if arg_dir && e.filetype == FileType::Dir {
                e.filetype = FileType::ArgDir;
            }
            e
        }
        None => {
            // Keep whatever type info we can; stat failed.
            let ft = if arg_dir {
                FileType::ArgDir
            } else {
                FileType::Unknown
            };
            Entry {
                name,
                path,
                realname: None,
                stat_ok: false,
                filetype: ft,
                ino: 0,
                nlink: 0,
                mode: 0,
                uid: 0,
                gid: 0,
                size: 0,
                blocks: 0,
                atime: (0, 0),
                mtime: (0, 0),
                ctime: (0, 0),
                btime: None,
                rdev_major: 0,
                rdev_minor: 0,
                target: None,
                linkok: false,
                linkmode: 0,
                dev: 0,
            }
        }
    }
}

// ---------------------------------------------------------------- dbs

fn load_passwd() -> HashMap<u32, String> {
    let mut m = HashMap::new();
    if let Ok(s) = fs::read_to_string("/etc/passwd") {
        for line in s.lines() {
            let mut it = line.split(':');
            if let (Some(name), Some(_), Some(uid)) = (it.next(), it.next(), it.next()) {
                if let Ok(u) = uid.parse::<u32>() {
                    m.insert(u, name.to_string());
                }
            }
        }
    }
    m
}

fn load_group() -> HashMap<u32, String> {
    let mut m = HashMap::new();
    if let Ok(s) = fs::read_to_string("/etc/group") {
        for line in s.lines() {
            let mut it = line.split(':');
            let name = it.next();
            let _pw = it.next();
            if let (Some(name), Some(gid)) = (name, it.next()) {
                if let Ok(g) = gid.parse::<u32>() {
                    m.insert(g, name.to_string());
                }
            }
        }
    }
    m
}

// ---------------------------------------------------------------- quoting

/// C-style escape for one byte (escape/c quoting).
fn escape_byte(out: &mut String, b: u8) {
    match b {
        0x07 => out.push_str("\\a"),
        0x08 => out.push_str("\\b"),
        b'\t' => out.push_str("\\t"),
        b'\n' => out.push_str("\\n"),
        0x0b => out.push_str("\\v"),
        0x0c => out.push_str("\\f"),
        b'\r' => out.push_str("\\r"),
        b'\\' => out.push_str("\\\\"),
        0x20..=0x7e => out.push(b as char),
        _ => out.push_str(&format!("\\{:03o}", b)),
    }
}

/// escape_quoting_style: escapes non-printables and (for ls) space/backslash.
/// UTF-8 printable multibyte sequences pass through unchanged.
fn escape_name(name: &str, quote_space: bool, extra: &[u8]) -> String {
    let mut out = String::new();
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b' ' && quote_space {
            out.push_str("\\ ");
            i += 1;
            continue;
        }
        if extra.contains(&b) {
            out.push('\\');
            out.push(b as char);
            i += 1;
            continue;
        }
        if b < 0x80 {
            if (0x20..=0x7e).contains(&b) {
                out.push(b as char);
            } else {
                escape_byte(&mut out, b);
            }
            i += 1;
        } else {
            // try to decode a UTF-8 sequence; keep if printable
            let s = &name[i..];
            let mut chars = s.chars();
            match chars.next() {
                Some(c) if !c.is_control() => {
                    out.push(c);
                    i += c.len_utf8();
                }
                _ => {
                    escape_byte(&mut out, b);
                    i += 1;
                }
            }
        }
    }
    out
}

/// c-quote preserving printable UTF-8 multibyte.
fn c_quote_name_u(name: &str) -> String {
    let mut out = String::from("\"");
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'"' => {
                out.push_str("\\\"");
                i += 1;
            }
            b'\\' => {
                out.push_str("\\\\");
                i += 1;
            }
            0x20..=0x7e => {
                out.push(b as char);
                i += 1;
            }
            _ if b >= 0x80 => {
                let s = &name[i..];
                let c = s.chars().next().unwrap();
                if !c.is_control() {
                    out.push(c);
                    i += c.len_utf8();
                } else {
                    escape_byte(&mut out, b);
                    i += 1;
                }
            }
            _ => {
                escape_byte(&mut out, b);
                i += 1;
            }
        }
    }
    out.push('"');
    out
}

/// Does the name need shell quoting? Empirical gnulib shell-escape set.
fn shell_needs_quote(name: &str) -> bool {
    if name.is_empty() {
        return true;
    }
    let bytes = name.as_bytes();
    if bytes[0] == b'~' {
        return true;
    }
    for c in name.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' => {}
            '_' | '-' | '.' | '/' | ':' | ',' | '@' | '%' | '+' | '{' | '}' | '=' => {}
            c if (c as u32) >= 0x80 && !c.is_control() => {}
            _ => return true,
        }
    }
    false
}

/// ANSI-C $'...' segment for a run of chars needing escapes.
fn ansi_c_segment(chars: &[(char, bool)]) -> String {
    // chars: (ch, is_control_or_nonprint)
    let mut out = String::from("$'");
    for &(c, _) in chars {
        match c {
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\{:03o}", c as u32));
            }
            c if c.is_control() => {
                out.push_str(&format!("\\{:03o}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// shell / shell-escape quoting (gnulib quotearg approximation).
/// escape_ctrl: use $'..' ANSI-C segments for control chars (shell-escape);
/// otherwise embed them literally (shell).
fn shell_quote_name(name: &str, always: bool, escape_ctrl: bool) -> String {
    if !always && !shell_needs_quote(name) {
        return name.to_string();
    }
    // choose "..." when name contains ' but not "
    let has_squote = name.contains('\'');
    let has_dquote = name.contains('"');
    if has_squote && !has_dquote {
        // double-quote style
        let mut out = String::from("\"");
        for c in name.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '$' => out.push_str("\\$"),
                '`' => out.push_str("\\`"),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                c if c.is_control() => out.push_str(&format!("\\{:03o}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
        return out;
    }
    // '...' with $'..' segments for control chars; ' → '\'' mixing
    let mut out = String::new();
    let mut literal = String::new();
    let mut ansi = String::new();
    let mut in_ansi = false;
    let flush_lit = |out: &mut String, lit: &mut String| {
        if !lit.is_empty() {
            out.push('\'');
            out.push_str(lit);
            out.push('\'');
            lit.clear();
        }
    };
    let flush_ansi = |out: &mut String, ansi: &mut String| {
        if !ansi.is_empty() {
            out.push_str(&ansi_c_segment(
                &ansi.chars().map(|c| (c, true)).collect::<Vec<_>>(),
            ));
            ansi.clear();
        }
    };
    for c in name.chars() {
        let ctrl = (c.is_control() || (c as u32) == 0x7f) && escape_ctrl;
        if ctrl {
            flush_lit(&mut out, &mut literal);
            in_ansi = true;
            ansi.push(c);
        } else if in_ansi {
            flush_ansi(&mut out, &mut ansi);
            in_ansi = false;
            if c == '\'' {
                out.push_str("'\\''");
            } else {
                literal.push(c);
            }
        } else if c == '\'' {
            flush_lit(&mut out, &mut literal);
            out.push_str("'\\''");
        } else {
            literal.push(c);
        }
    }
    if in_ansi {
        flush_ansi(&mut out, &mut ansi);
    } else {
        flush_lit(&mut out, &mut literal);
    }
    if out.is_empty() {
        out.push_str("''");
    }
    out
}

/// Quote a name per resolved style. Returns (display_string, display_width).
fn quote_name(
    name: &str,
    style: QuoteStyle,
    hide_control: bool,
    ind_extra: &[u8],
) -> (String, usize) {
    match style {
        QuoteStyle::Literal => {
            if hide_control {
                let s: String = name
                    .chars()
                    .map(|c| if c.is_control() { '?' } else { c })
                    .collect();
                let w = s.chars().count();
                (s, w)
            } else {
                let w = name.chars().count();
                (name.to_string(), w)
            }
        }
        QuoteStyle::Escape => {
            let s = escape_name(name, true, ind_extra);
            let w = s.chars().count();
            (s, w)
        }
        QuoteStyle::C => {
            let s = c_quote_name_u(name);
            let w = s.chars().count();
            (s, w)
        }
        QuoteStyle::Locale => {
            let inner = c_quote_name_u(name);
            let inner = &inner[1..inner.len() - 1];
            let s = format!("\u{2018}{inner}\u{2019}");
            let w = s.chars().count();
            (s, w)
        }
        QuoteStyle::CMaybe => {
            let needs = name
                .chars()
                .any(|c| c.is_control() || c == '"' || c == '\\');
            if needs {
                let s = c_quote_name_u(name);
                let w = s.chars().count();
                (s, w)
            } else {
                let w = name.chars().count();
                (name.to_string(), w)
            }
        }
        QuoteStyle::ShellEscape
        | QuoteStyle::ShellEscapeAlways
        | QuoteStyle::Shell
        | QuoteStyle::ShellAlways => {
            let always = matches!(
                style,
                QuoteStyle::ShellAlways | QuoteStyle::ShellEscapeAlways
            );
            let esc = matches!(
                style,
                QuoteStyle::ShellEscape | QuoteStyle::ShellEscapeAlways
            );
            if hide_control && !always {
                // qmark path: control chars become '?', then normal quoting
                let n2: String = name
                    .chars()
                    .map(|c| if c.is_control() { '?' } else { c })
                    .collect();
                let s = shell_quote_name(&n2, false, esc);
                let w = s.chars().count();
                return (s, w);
            }
            let s = shell_quote_name(name, always, esc);
            let w = s.chars().count();
            (s, w)
        }
    }
}

// ---------------------------------------------------------------- colors

struct ColorDb {
    map: HashMap<String, String>,
}

impl ColorDb {
    fn from_env() -> ColorDb {
        let mut map = HashMap::new();
        if let Ok(s) = std::env::var("LS_COLORS") {
            for part in s.split(':') {
                if let Some((k, v)) = part.split_once('=') {
                    if !k.is_empty() {
                        map.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
        ColorDb { map }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(|s| s.as_str())
    }

    /// color code for a (name, mode) pair — used for symlink targets.
    fn code_for_mode(&self, name: &str, mode: u32) -> Option<String> {
        if mode & 0o170000 == 0o100000 {
            if let Some(dot) = name.rfind('.') {
                if dot > 0 {
                    let ext = format!("*.{}", &name[dot + 1..]);
                    if let Some(c) = self.get(&ext) {
                        return Some(c.to_string());
                    }
                }
            }
        }
        let key = match mode & 0o170000 {
            0o040000 => "di",
            0o120000 => "ln",
            0o010000 => "pi",
            0o060000 => "bd",
            0o020000 => "cd",
            0o140000 => "so",
            0o100000 if mode & 0o111 != 0 => "ex",
            _ => "fi",
        };
        self.get(key).map(|s| s.to_string())
    }

    /// color code for an entry (returns the SGR params or None)
    fn code_for(&self, e: &Entry) -> Option<String> {
        // extension match first for regular files
        if e.stat_ok && e.mode & 0o170000 == 0o100000 {
            if let Some(dot) = e.name.rfind('.') {
                if dot > 0 {
                    let ext = format!("*.{}", &e.name[dot + 1..]);
                    if let Some(c) = self.get(&ext) {
                        return Some(c.to_string());
                    }
                }
            }
        }
        let key = if e.is_symlink() {
            if e.linkok {
                "ln"
            } else {
                return self
                    .get("or")
                    .map(|s| s.to_string())
                    .or_else(|| self.get("mi").map(|s| s.to_string()));
            }
        } else if !e.stat_ok {
            "mi"
        } else {
            match e.mode & 0o170000 {
                0o040000 => {
                    // sticky/other-writable variants
                    let mode = e.mode & 0o7777;
                    if mode & 0o1000 != 0 && mode & 0o002 != 0 {
                        "tw"
                    } else if mode & 0o002 != 0 {
                        "ow"
                    } else if mode & 0o1000 != 0 {
                        "st"
                    } else {
                        "di"
                    }
                }
                0o120000 => "ln",
                0o010000 => "pi",
                0o060000 => "bd",
                0o020000 => "cd",
                0o140000 => "so",
                0o100000 => {
                    let m = e.mode & 0o7777;
                    if m & 0o4000 != 0 {
                        "su"
                    } else if m & 0o2000 != 0 {
                        "sg"
                    } else if m & 0o111 != 0 {
                        "ex"
                    } else {
                        "fi"
                    }
                }
                _ => "fi",
            }
        };
        self.get(key).map(|s| s.to_string())
    }
}

// ---------------------------------------------------------------- human

/// gnulib human_readable approximation.
/// n units of from_block_size bytes -> expressed in to_block_size units,
/// then autoscale with suffixes when H_AUTOSCALE.
/// Faithful port of gnulib human_readable() for the option surface ls uses.
/// inexact_style is always human_ceiling (0): ls never passes a rounding
/// flag, and gnulib's enum makes "no flag" == human_ceiling.
fn human_readable(n: u64, opts: u32, from: u64, to: u64) -> String {
    const EXP_MAX: i64 = 10; // power_letter has 11 entries (0..='Q')
    if to == 0 {
        return n.to_string();
    }
    let ceiling = true; // inexact_style == human_ceiling
    let autoscale = opts & H_AUTOSCALE != 0;
    let base: u128 = if opts & H_BASE_1024 != 0 { 1024 } else { 1000 };
    let si = opts & H_SI != 0;
    // human_suppress_point_zero / human_group_digits / human_B /
    // human_space_before_unit are never set by ls.

    // Integer-arithmetic path (gnulib use_integer_arithmetic).
    // Returns (amt, tenths, rounding, exponent) or None → float path.
    let mut ip: Option<(u128, i64, i64, i64)> = None;
    if to <= from {
        if from % to == 0 {
            let mult = from / to;
            if let Some(amt) = n.checked_mul(mult) {
                ip = Some((amt as u128, 0, 0, -1));
            }
        }
    } else if from != 0 && to % from == 0 {
        let divisor = to / from;
        let r10 = (n % divisor) as u128 * 10;
        let r2 = (r10 % divisor as u128) * 2;
        let d = divisor as u128;
        ip = Some((
            (n / divisor) as u128,
            (r10 / d) as i64,
            if r2 < d {
                i64::from(0 < r2)
            } else {
                2 + i64::from(d < r2 + 1 - 1) // 2 + (divisor < r2)
            },
            -1,
        ));
    }

    if let Some((mut amt, mut tenths, mut rounding, mut exponent)) = ip {
        let mut frac_digit: Option<u8> = None;
        if autoscale {
            exponent = 0;
            if base <= amt {
                loop {
                    let r10 = (amt % base) * 10 + tenths as u128;
                    let r2 = (r10 % base) * 2 + (rounding as u128 >> 1);
                    amt /= base;
                    tenths = (r10 / base) as i64;
                    rounding = if r2 < base {
                        i64::from(r2 + rounding as u128 != 0)
                    } else {
                        2 + i64::from(base < r2 + rounding as u128)
                    };
                    exponent += 1;
                    if !(base <= amt && exponent < EXP_MAX) {
                        break;
                    }
                }
                if amt < 10 {
                    // ceiling: bump tenths on any remainder
                    if ceiling && 0 < rounding {
                        tenths += 1;
                        rounding = 0;
                        if tenths == 10 {
                            amt += 1;
                            tenths = 0;
                        }
                    }
                    // human_suppress_point_zero is never set by ls, so the
                    // decimal is always emitted when amt < 10 ("3.0M").
                    if amt < 10 {
                        frac_digit = Some(b'0' + tenths as u8);
                        tenths = 0;
                        rounding = 0;
                    }
                }
            }
        }
        // final rounding (nearest never applies; ceiling bumps on remainder)
        if ceiling && 0 < tenths + rounding {
            amt += 1;
            if autoscale && amt == base && exponent < EXP_MAX {
                exponent += 1;
                frac_digit = Some(b'0');
                amt = 1;
            }
        }
        let mut s = amt.to_string();
        if let Some(d) = frac_digit {
            s.push('.');
            s.push(d as char);
        }
        if si {
            let mut exponent = exponent;
            if exponent < 0 {
                // gnulib: derive the suffix exponent from to_block_size.
                exponent = 0;
                let mut power: u128 = 1;
                while power < to as u128 {
                    exponent += 1;
                    if exponent == EXP_MAX {
                        break;
                    }
                    power *= base;
                }
            }
            if exponent > 0 {
                // 'k' for kilo when !base_1024 && exponent == 1
                let c = if opts & H_BASE_1024 == 0 && exponent == 1 {
                    'k'
                } else {
                    power_letter(exponent)
                };
                s.push(c);
            }
        }
        return s;
    }

    // Floating-point fallback (rare: to/from not integer-divisible).
    let damt = n as f64 * (from as f64 / to as f64);
    if !autoscale {
        let v = adjust_value(ceiling, damt);
        return format!("{:.0}", v);
    }
    let basef = base as f64;
    let mut e = 1.0f64;
    let mut exponent = 0i64;
    while e * basef <= damt && exponent < EXP_MAX {
        e *= basef;
        exponent += 1;
    }
    let d = damt / e;
    let adj = adjust_value(ceiling, d);
    let mut buf = format!("{:.1}", adj);
    let nonint = 2usize; // decimal_pointlen(1) + 1
    if 1 + nonint + usize::from(opts & H_BASE_1024 == 0) < buf.len() {
        let v2 = adjust_value(ceiling, d * 10.0) / 10.0;
        buf = format!("{:.0}", v2);
    }
    if si {
        let mut exponent = exponent;
        if exponent < 0 {
            exponent = 0;
            let mut power: u128 = 1;
            while power < to as u128 {
                exponent += 1;
                if exponent == EXP_MAX {
                    break;
                }
                power *= base;
            }
        }
        if exponent > 0 {
            let c = if opts & H_BASE_1024 == 0 && exponent == 1 {
                'k'
            } else {
                power_letter(exponent)
            };
            buf.push(c);
        }
    }
    buf
}

fn power_letter(exponent: i64) -> char {
    const LETTERS: &[char] = &['\0', 'K', 'M', 'G', 'T', 'P', 'E', 'Z', 'Y', 'R', 'Q'];
    LETTERS[exponent as usize]
}

/// gnulib adjust_value for human_ceiling: smallest integer >= value.
fn adjust_value(ceiling: bool, value: f64) -> f64 {
    if ceiling && value < u64::MAX as f64 {
        value.ceil()
    } else {
        value
    }
}

// ---------------------------------------------------------------- collation

fn base_letter(c: char) -> Option<char> {
    c.to_lowercase().next()
}

fn l1_weight(c: char) -> Option<u32> {
    // glibc en_IN L1: digits < letters; most punctuation ignored
    if c.is_ascii_digit() {
        Some(c as u32)
    } else if c.is_ascii_alphabetic() {
        Some(base_letter(c).unwrap() as u32)
    } else {
        None
    }
}

fn l2_weight(c: char) -> i64 {
    // secondary: punctuation negative by ascii, uppercase positive
    if c.is_ascii_uppercase() {
        1000 + c as i64
    } else if c.is_ascii_lowercase() || c.is_ascii_digit() {
        c as i64
    } else {
        -(c as i64) - 1
    }
}

fn collate(name: &str) -> (Vec<u32>, Vec<i64>) {
    let mut l1 = Vec::new();
    let mut l2 = Vec::new();
    for c in name.chars() {
        if let Some(w) = l1_weight(c) {
            l1.push(w);
            l2.push(l2_weight(c));
        } else {
            // ignored at L1 but contributes to L2
            l2.push(-(c as i64) - 1);
        }
    }
    (l1, l2)
}

/// en_IN strcoll approximation: L1 alnum weights, L2 per-char, then bytes.
pub fn name_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (a1, a2) = collate(a);
    let (b1, b2) = collate(b);
    a1.cmp(&b1)
        .then_with(|| a2.cmp(&b2))
        .then_with(|| a.as_bytes().cmp(b.as_bytes()))
}

// ---------------------------------------------------------------- version sort

fn file_prefixlen(s: &str) -> usize {
    let b = s.as_bytes();
    let n = b.len();
    let mut prefixlen = 0usize;
    let mut i = 0usize;
    loop {
        if i == n {
            return prefixlen;
        }
        i += 1;
        prefixlen = i;
        while i + 1 < n && b[i] == b'.' && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'~') {
            i += 2;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'~') {
                i += 1;
            }
        }
    }
}

fn verrevcmp(s1: &[u8], s2: &[u8]) -> i32 {
    fn order(s: &[u8], pos: usize) -> i32 {
        if pos >= s.len() {
            return -1;
        }
        let c = s[pos];
        if c.is_ascii_digit() {
            0
        } else if c.is_ascii_alphabetic() {
            c as i32
        } else if c == b'~' {
            -2
        } else {
            c as i32 + 256 + 1
        }
    }
    let (mut p1, mut p2) = (0usize, 0usize);
    while p1 < s1.len() || p2 < s2.len() {
        let mut first_diff = 0i32;
        while (p1 < s1.len() && !s1[p1].is_ascii_digit())
            || (p2 < s2.len() && !s2[p2].is_ascii_digit())
        {
            let c1 = order(s1, p1);
            let c2 = order(s2, p2);
            if c1 != c2 {
                return c1 - c2;
            }
            p1 += 1;
            p2 += 1;
        }
        while p1 < s1.len() && s1[p1] == b'0' {
            p1 += 1;
        }
        while p2 < s2.len() && s2[p2] == b'0' {
            p2 += 1;
        }
        while p1 < s1.len() && p2 < s2.len() && s1[p1].is_ascii_digit() && s2[p2].is_ascii_digit() {
            if first_diff == 0 {
                first_diff = s1[p1] as i32 - s2[p2] as i32;
            }
            p1 += 1;
            p2 += 1;
        }
        if p1 < s1.len() && s1[p1].is_ascii_digit() {
            return 1;
        }
        if p2 < s2.len() && s2[p2].is_ascii_digit() {
            return -1;
        }
        if first_diff != 0 {
            return first_diff;
        }
    }
    0
}

fn filevercmp(a: &str, b: &str) -> std::cmp::Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.is_empty() {
        return if bb.is_empty() {
            std::cmp::Ordering::Equal
        } else {
            std::cmp::Ordering::Less
        };
    }
    if bb.is_empty() {
        return std::cmp::Ordering::Greater;
    }
    // leading '.' specials
    if ab[0] == b'.' {
        if bb[0] != b'.' {
            return std::cmp::Ordering::Less;
        }
        let adot = ab.len() == 1;
        let bdot = bb.len() == 1;
        if adot {
            return if bdot {
                std::cmp::Ordering::Equal
            } else {
                std::cmp::Ordering::Less
            };
        }
        if bdot {
            return std::cmp::Ordering::Greater;
        }
        let adotdot = ab.len() >= 2 && ab[1] == b'.' && ab.len() == 2;
        let bdotdot = bb.len() >= 2 && bb[1] == b'.' && bb.len() == 2;
        if adotdot {
            return if bdotdot {
                std::cmp::Ordering::Equal
            } else {
                std::cmp::Ordering::Less
            };
        }
        if bdotdot {
            return std::cmp::Ordering::Greater;
        }
    } else if bb[0] == b'.' {
        return std::cmp::Ordering::Greater;
    }
    let aplen = file_prefixlen(a);
    let bplen = file_prefixlen(b);
    let one_pass = aplen == ab.len() && bplen == bb.len();
    let r = verrevcmp(&ab[..aplen], &bb[..bplen]);
    let result = if r != 0 || one_pass {
        r
    } else {
        verrevcmp(ab, bb)
    };
    result.cmp(&0)
}

// ---------------------------------------------------------------- sorting

fn name_width(e: &Entry, opts: &LsOptions) -> usize {
    // display width of quoted name + indicator (approximation: chars)
    let (q, w) = quote_name(&e.name, opts.quote, opts.hide_control, &[]);
    let _ = q;
    let mut w = w;
    if indicator_char(e, opts.classify) != '\0' {
        w += 1;
    }
    w
}

fn indicator_char(e: &Entry, ind: Indicator) -> char {
    match ind {
        Indicator::None => 0 as char,
        _ => type_indicator(e.stat_ok, e.mode, e.filetype, ind),
    }
}

fn type_indicator(stat_ok: bool, mode: u32, ft: FileType, style: Indicator) -> char {
    // mirrors get_type_indicator
    let is_reg = if stat_ok {
        mode & 0o170000 == 0o100000
    } else {
        ft == FileType::Normal
    };
    if is_reg {
        if stat_ok && style == Indicator::Classify && mode & 0o111 != 0 {
            '*'
        } else {
            '\0'
        }
    } else {
        let is_dir = if stat_ok {
            mode & 0o170000 == 0o040000
        } else {
            matches!(ft, FileType::Dir | FileType::ArgDir)
        };
        if is_dir {
            '/'
        } else if style == Indicator::Slash {
            '\0'
        } else {
            let kind = if stat_ok {
                mode & 0o170000
            } else {
                match ft {
                    FileType::Symlink => 0o120000,
                    FileType::Fifo => 0o010000,
                    FileType::Sock => 0o140000,
                    _ => 0,
                }
            };
            match kind {
                0o120000 => '@',
                0o010000 => '|',
                0o140000 => '=',
                _ => '\0',
            }
        }
    }
}

fn effective_sort(opts: &LsOptions, format: Format) -> SortKey {
    if let Some(s) = opts.sort {
        return s;
    }
    let time_nondefault = !matches!(opts.time_field, TimeField::Modify | TimeField::Birth);
    // GNU: sort_time derived only for ctime/atime/btime (not btime? it includes btime)
    let derived = matches!(
        opts.time_field,
        TimeField::Access | TimeField::Change | TimeField::Birth
    );
    if format != Format::Long && derived {
        SortKey::Time
    } else {
        let _ = time_nondefault;
        SortKey::Name
    }
}

fn cmp_name_key(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    name_cmp(&a.name, &b.name)
}

fn cmp_entries(a: &Entry, b: &Entry, opts: &LsOptions, sort: SortKey) -> std::cmp::Ordering {
    if opts.group_dirs_first {
        let d = (b.is_linked_directory() as i32) - (a.is_linked_directory() as i32);
        if d != 0 {
            return d.cmp(&0);
        }
    }
    let ord = match sort {
        SortKey::None => std::cmp::Ordering::Equal,
        SortKey::Name => cmp_name_key(a, b),
        SortKey::Extension => {
            let ea = extension_of(&a.name);
            let eb = extension_of(&b.name);
            name_cmp(ea, eb).then_with(|| cmp_name_key(a, b))
        }
        SortKey::Width => name_width(a, opts)
            .cmp(&name_width(b, opts))
            .then_with(|| cmp_name_key(a, b)),
        SortKey::Size => b.size.cmp(&a.size).then_with(|| cmp_name_key(a, b)),
        SortKey::Version => filevercmp(&a.name, &b.name).then_with(|| a.name.cmp(&b.name)),
        SortKey::Time => {
            let (as_, an) = a.time(opts.time_field);
            let (bs, bn) = b.time(opts.time_field);
            (bs, bn).cmp(&(as_, an)).then_with(|| cmp_name_key(a, b))
        }
    };
    if opts.reverse {
        ord.reverse()
    } else {
        ord
    }
}

fn extension_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 || name.starts_with('.') && name[1..].contains('.') => &name[i..],
        _ => "",
    }
}

// ---------------------------------------------------------------- fnmatch

/// shell glob: *, ?, [...], [!...]
pub fn wildcard_match(pat: &str, name: &str) -> bool {
    fn rec(p: &[u8], n: &[u8]) -> bool {
        if p.is_empty() {
            return n.is_empty();
        }
        match p[0] {
            b'*' => {
                // collapse consecutive stars
                let mut i = 0;
                while i < p.len() && p[i] == b'*' {
                    i += 1;
                }
                if i == p.len() {
                    return true;
                }
                for k in 0..=n.len() {
                    if rec(&p[i..], &n[k..]) {
                        return true;
                    }
                }
                false
            }
            b'?' => !n.is_empty() && n[0] != b'/' && rec(&p[1..], &n[1..]),
            b'[' => {
                if n.is_empty() {
                    return false;
                }
                let mut i = 1;
                let mut neg = false;
                if i < p.len() && (p[i] == b'!' || p[i] == b'^') {
                    neg = true;
                    i += 1;
                }
                let mut matched = false;
                let mut first = true;
                while i < p.len() && (p[i] != b']' || first) {
                    first = false;
                    if i + 2 < p.len() && p[i + 1] == b'-' && p[i + 2] != b']' {
                        if p[i] <= n[0] && n[0] <= p[i + 2] {
                            matched = true;
                        }
                        i += 3;
                    } else {
                        if p[i] == n[0] {
                            matched = true;
                        }
                        i += 1;
                    }
                }
                if i >= p.len() {
                    return false; // unterminated [
                }
                if matched == neg {
                    return false;
                }
                rec(&p[i + 1..], &n[1..])
            }
            b'\\' if p.len() > 1 => !n.is_empty() && n[0] == p[1] && rec(&p[2..], &n[1..]),
            c => !n.is_empty() && n[0] == c && rec(&p[1..], &n[1..]),
        }
    }
    rec(pat.as_bytes(), name.as_bytes())
}

// ---------------------------------------------------------------- context

struct Ctx {
    users: HashMap<u32, String>,
    groups: HashMap<u32, String>,
    colors: ColorDb,
    color_on: bool,
    first_color: std::cell::Cell<bool>,
    now: (i64, i64),
    prog: String,
}

impl Ctx {
    fn owner(&self, e: &Entry, numeric: bool) -> String {
        if !e.stat_ok {
            return "?".to_string();
        }
        if numeric {
            return e.uid.to_string();
        }
        self.users
            .get(&e.uid)
            .cloned()
            .unwrap_or_else(|| e.uid.to_string())
    }
    fn group(&self, e: &Entry, numeric: bool) -> String {
        if !e.stat_ok {
            return "?".to_string();
        }
        if numeric {
            return e.gid.to_string();
        }
        self.groups
            .get(&e.gid)
            .cloned()
            .unwrap_or_else(|| e.gid.to_string())
    }
}

// ---------------------------------------------------------------- widths

#[derive(Default, Clone, Copy)]
struct Widths {
    ino: usize,
    blk: usize,
    nlink: usize,
    owner: usize,
    group: usize,
    size: usize,
    maj: usize,
    min: usize,
}

fn blk_str(e: &Entry, opts: &LsOptions) -> String {
    if !e.stat_ok {
        return "?".to_string();
    }
    human_readable(
        e.blocks.max(0) as u64,
        opts.human_opts,
        512,
        opts.block_size,
    )
}

fn size_str(e: &Entry, opts: &LsOptions) -> String {
    if !e.stat_ok {
        return "?".to_string();
    }
    // unsigned_file_size wraps negatives
    let size = if e.size < 0 {
        (e.size as i128 + (i64::MAX as i128 - i64::MIN as i128 + 1)) as u64
    } else {
        e.size as u64
    };
    human_readable(size, opts.file_human_opts, 1, opts.file_block_size)
}

fn compute_widths(entries: &[Entry], opts: &LsOptions, ctx: &Ctx) -> Widths {
    let mut w = Widths::default();
    let long_or_blocks = opts.long || opts.blocks;
    for e in entries {
        if opts.inode {
            w.ino = w.ino.max(if e.stat_ok {
                e.ino.to_string().len()
            } else {
                1
            });
        }
        if long_or_blocks {
            w.blk = w.blk.max(blk_str(e, opts).chars().count());
        }
        if opts.long {
            w.nlink = w.nlink.max(if e.stat_ok {
                e.nlink.to_string().len()
            } else {
                1
            });
            if !opts.no_owner {
                w.owner = w.owner.max(ctx.owner(e, opts.numeric).chars().count());
            }
            if !opts.no_group {
                w.group = w.group.max(ctx.group(e, opts.numeric).chars().count());
            }
            if e.stat_ok && (e.mode & 0o170000 == 0o020000 || e.mode & 0o170000 == 0o060000) {
                w.maj = w.maj.max(e.rdev_major.to_string().len());
                w.min = w.min.max(e.rdev_minor.to_string().len());
                w.size = w.size.max(w.maj + 2 + w.min);
            } else {
                w.size = w.size.max(size_str(e, opts).chars().count());
            }
        }
    }
    w
}

// ---------------------------------------------------------------- name output

/// indicator char for display (0 = none)
fn ind_char(e: &Entry, opts: &LsOptions) -> char {
    if opts.classify == Indicator::None {
        return '\0';
    }
    type_indicator(e.stat_ok, e.mode, e.filetype, opts.classify)
}

/// quote name + indicator, return (text, display_width)
fn name_frill(e: &Entry, opts: &LsOptions) -> (String, usize) {
    let extra: &[u8] = if opts.classify >= Indicator::FileType {
        b"*=>@|"
    } else {
        b""
    };
    let (mut s, mut w) = quote_name(&e.name, opts.quote, opts.hide_control, extra);
    let c = ind_char(e, opts);
    if c != '\0' {
        s.push(c);
        w += 1;
    }
    (s, w)
}

/// full "name and frills" length for column layout:
/// [ino][blk][scontext] + name_width + indicator
fn frills_len(e: &Entry, opts: &LsOptions, w: &Widths) -> usize {
    let mut len = 0usize;
    if opts.inode {
        len += 1 + w.ino;
    }
    if opts.blocks {
        len += 1 + w.blk;
    }
    if opts.context {
        len += 1 + 1; // scontext width ~1 ("?")
    }
    let (_, nw) = name_frill(e, opts);
    len + nw
}

fn paint(code: Option<&str>, text: &str, ctx: &Ctx) -> String {
    if !ctx.color_on {
        return text.to_string();
    }
    match code {
        Some(c) if !c.is_empty() => {
            // GNU emits a single \x1b[0m restore before the first color seq
            let pre = if ctx.first_color.replace(false) {
                "\x1b[0m"
            } else {
                ""
            };
            format!("{pre}\x1b[{c}m{text}\x1b[0m")
        }
        _ => text.to_string(),
    }
}

fn colored_name(e: &Entry, opts: &LsOptions, ctx: &Ctx, target: bool) -> String {
    let (text, _) = if target {
        if let Some(t) = &e.target {
            quote_name(t, opts.quote, opts.hide_control, b"")
        } else {
            (String::new(), 0)
        }
    } else {
        // name without indicator; the indicator is appended after any
        // color reset so it stays uncolored (GNU behavior)
        let extra: &[u8] = if opts.classify >= Indicator::FileType {
            b"*=>@|"
        } else {
            b""
        };
        quote_name(&e.name, opts.quote, opts.hide_control, extra)
    };
    let code = if target {
        // color by the link target's own attributes
        if e.linkok {
            ctx.colors.code_for_mode(&e.name, e.linkmode)
        } else {
            ctx.colors
                .get("or")
                .or_else(|| ctx.colors.get("mi"))
                .map(|s| s.to_string())
        }
    } else {
        ctx.colors.code_for(e)
    };
    let mut out = paint(code.as_deref(), &text, ctx);
    if !target {
        let c = ind_char(e, opts);
        if c != '\0' {
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------- date

const MON: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn date_field(e: &Entry, opts: &LsOptions, ctx: &Ctx) -> String {
    use chrono::{Datelike, TimeZone, Timelike};
    let (sec, nsec) = match opts.time_field {
        TimeField::Modify => e.mtime,
        TimeField::Access => e.atime,
        TimeField::Change => e.ctime,
        TimeField::Birth => e.btime.unwrap_or((-1, -1)),
    };
    if sec < 0 {
        return format!("{:>12}", "?");
    }
    let dt = match chrono::Local.timestamp_opt(sec, nsec.max(0) as u32) {
        chrono::LocalResult::Single(d) => d,
        _ => match chrono::Local.timestamp_opt(sec, 0) {
            chrono::LocalResult::Single(d) => d,
            _ => return format!("{:>12}", "?"),
        },
    };
    let style = if opts.time_style.is_empty() {
        std::env::var("TIME_STYLE").unwrap_or_else(|_| "locale".to_string())
    } else {
        opts.time_style.clone()
    };
    let style = style.strip_prefix("posix-").unwrap_or(&style);
    if let Some(fmt) = style.strip_prefix('+') {
        return strftime(fmt, dt);
    }
    // recent vs old split applies to locale and iso styles
    const SIX_MONTHS: i64 = 15_778_476; // 31556952/2
    let recent = sec <= ctx.now.0 && ctx.now.0 - sec < SIX_MONTHS;
    match style {
        "full-iso" => return dt.format("%Y-%m-%d %H:%M:%S%.9f %z").to_string(),
        "long-iso" => return dt.format("%Y-%m-%d %H:%M").to_string(),
        "iso" => {
            return if recent {
                dt.format("%m-%d %H:%M").to_string()
            } else {
                dt.format("%Y-%m-%d").to_string()
            };
        }
        _ => {}
    }
    let mon = MON[dt.month0() as usize];
    let day = dt.day();
    let hour = dt.hour();
    let min = dt.minute();
    if recent {
        format!("{} {:>2} {:02}:{:02}", mon, day, hour, min)
    } else {
        format!("{} {:>2}  {}", mon, day, dt.year())
    }
}

/// Minimal strftime for --time-style=+FORMAT.
fn strftime(fmt: &str, dt: chrono::DateTime<chrono::Local>) -> String {
    use chrono::{Datelike, Timelike};
    let mut out = String::new();
    let b = fmt.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        i += 1;
        // flags
        let mut pad = '0';
        let mut nopad = false;
        let mut upper = false;
        loop {
            if i >= b.len() {
                break;
            }
            match b[i] {
                b'-' => nopad = true,
                b'_' => pad = ' ',
                b'0' => pad = '0',
                b'^' => upper = true,
                b'#' => {}
                _ => break,
            }
            i += 1;
        }
        if i >= b.len() {
            out.push('%');
            break;
        }
        let c = b[i] as char;
        i += 1;
        let num = |v: u32, w: usize| -> String {
            if nopad {
                v.to_string()
            } else if pad == ' ' {
                format!("{:>w$}", v, w = w)
            } else {
                format!("{:0>w$}", v, w = w)
            }
        };
        let spc = |v: u32, w: usize| -> String {
            if nopad {
                v.to_string()
            } else {
                format!("{:>w$}", v, w = w)
            }
        };
        let s = match c {
            '%' => "%".to_string(),
            'Y' => format!("{:04}", dt.year()),
            'y' => format!("{:02}", dt.year() % 100),
            'C' => format!("{:02}", dt.year() / 100),
            'm' => num(dt.month(), 2),
            'd' => num(dt.day(), 2),
            'e' => spc(dt.day(), 2),
            'j' => num(dt.ordinal(), 3),
            'H' => num(dt.hour(), 2),
            'k' => spc(dt.hour(), 2),
            'I' => num(
                if dt.hour() % 12 == 0 {
                    12
                } else {
                    dt.hour() % 12
                },
                2,
            ),
            'l' => spc(
                if dt.hour() % 12 == 0 {
                    12
                } else {
                    dt.hour() % 12
                },
                2,
            ),
            'M' => num(dt.minute(), 2),
            'S' => num(dt.second(), 2),
            's' => dt.timestamp().to_string(),
            'p' => if dt.hour() < 12 { "AM" } else { "PM" }.to_string(),
            'P' => if dt.hour() < 12 { "am" } else { "pm" }.to_string(),
            'a' => ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
                [(dt.weekday().num_days_from_sunday()) as usize]
                .to_string(),
            'A' => [
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
            ][(dt.weekday().num_days_from_sunday()) as usize]
                .to_string(),
            'b' | 'h' => MON[dt.month0() as usize].to_string(),
            'B' => [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ][dt.month0() as usize]
                .to_string(),
            'u' => dt.weekday().number_from_monday().to_string(),
            'w' => dt.weekday().num_days_from_sunday().to_string(),
            'z' => dt.format("%:z").to_string().replace(':', ""),
            'Z' => dt.format("%Z").to_string(),
            'F' => format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day()),
            'D' => format!("{:02}/{:02}/{:02}", dt.month(), dt.day(), dt.year() % 100),
            'R' => format!("{:02}:{:02}", dt.hour(), dt.minute()),
            'T' | 'X' => format!("{:02}:{:02}:{:02}", dt.hour(), dt.minute(), dt.second()),
            'r' => dt.format("%I:%M:%S %p").to_string(),
            'n' => "\n".to_string(),
            't' => "\t".to_string(),
            '+' => return strftime("%a %b %e %H:%M:%S %Z %Y", dt),
            _ => {
                out.push('%');
                out.push(c);
                continue;
            }
        };
        out.push_str(&if upper { s.to_uppercase() } else { s });
    }
    out
}

// ---------------------------------------------------------------- mode string

fn mode_string(e: &Entry) -> String {
    if !e.stat_ok {
        let mut s = String::new();
        s.push(e.type_char());
        s.push_str("?????????");
        return s;
    }
    let mut s = String::with_capacity(10);
    s.push(e.type_char());
    let mode = e.mode;
    let bits = [
        (0o400, 0o200, 0o100, 0o4000u32),
        (0o040, 0o020, 0o010, 0o2000u32),
        (0o004, 0o002, 0o001, 0o1000u32),
    ];
    for (r, w, x, special) in bits {
        s.push(if mode & r != 0 { 'r' } else { '-' });
        s.push(if mode & w != 0 { 'w' } else { '-' });
        let has_special = mode & special != 0;
        if mode & x != 0 {
            s.push(if has_special {
                if special == 0o4000 || special == 0o2000 {
                    's'
                } else {
                    't'
                }
            } else {
                'x'
            });
        } else {
            s.push(if has_special {
                if special == 0o4000 || special == 0o2000 {
                    'S'
                } else {
                    'T'
                }
            } else {
                '-'
            });
        }
    }
    s
}

// ---------------------------------------------------------------- long line

/// Returns the line plus the byte range of the quoted file name within it
/// (used by --dired to emit //DIRED// offset pairs).
fn long_line(e: &Entry, opts: &LsOptions, ctx: &Ctx, w: &Widths) -> (String, (usize, usize)) {
    let mut s = String::new();
    if opts.inode {
        let v = if e.stat_ok {
            e.ino.to_string()
        } else {
            "?".to_string()
        };
        s.push_str(&format!("{:>w$} ", v, w = w.ino));
    }
    if opts.blocks {
        s.push_str(&format!("{:>w$} ", blk_str(e, opts), w = w.blk));
    }
    s.push_str(&mode_string(e));
    s.push(' ');
    let nl = if e.stat_ok {
        e.nlink.to_string()
    } else {
        "?".to_string()
    };
    s.push_str(&format!("{:>w$} ", nl, w = w.nlink));
    if !opts.no_owner {
        let o = ctx.owner(e, opts.numeric);
        if e.stat_ok && opts.numeric {
            s.push_str(&format!("{:>w$}", o, w = w.owner));
        } else {
            s.push_str(&o);
            for _ in o.chars().count()..w.owner {
                s.push(' ');
            }
        }
        s.push(' ');
    }
    if !opts.no_group {
        let g = ctx.group(e, opts.numeric);
        if e.stat_ok && opts.numeric {
            s.push_str(&format!("{:>w$}", g, w = w.group));
        } else {
            s.push_str(&g);
            for _ in g.chars().count()..w.group {
                s.push(' ');
            }
        }
        s.push(' ');
    }
    if opts.author {
        let a = ctx.owner(e, opts.numeric);
        s.push_str(&a);
        for _ in a.chars().count()..w.owner {
            s.push(' ');
        }
        s.push(' ');
    }
    // GNU prints the security context after owner/group/author, before size.
    if opts.context {
        s.push_str("? ");
    }
    // size
    if e.stat_ok && (e.mode & 0o170000 == 0o020000 || e.mode & 0o170000 == 0o060000) {
        let maj = e.rdev_major.to_string();
        let min = e.rdev_minor.to_string();
        let blanks = w.size.saturating_sub(w.maj + 2 + w.min);
        s.push_str(&format!(
            "{:>mw$}, {:>nw$} ",
            maj,
            min,
            mw = w.maj + blanks,
            nw = w.min
        ));
    } else {
        let sz = if e.stat_ok {
            size_str(e, opts)
        } else {
            "?".to_string()
        };
        let sw = sz.chars().count();
        for _ in sw..w.size {
            s.push(' ');
        }
        s.push_str(&sz);
        s.push(' ');
    }
    if e.stat_ok {
        s.push_str(&date_field(e, opts, ctx));
    } else {
        s.push_str(&format!("{:>12}", "?"));
    }
    s.push(' ');
    // long format: name printed without classify indicator; the indicator
    // belongs on the symlink target (or is omitted for broken links)
    let name_start = s.len();
    let (name_only, name_rng) = {
        let extra: &[u8] = &[];
        let (t, _) = quote_name(&e.name, opts.quote, opts.hide_control, extra);
        let quoted_len = t.len();
        let painted = if ctx.color_on {
            let code = ctx.colors.code_for(e);
            paint(code.as_deref(), &t, ctx)
        } else {
            t
        };
        // GNU records the quoted-name span only: color escapes wrap around
        // it, so locate `t` inside the painted text.
        let suffix = if painted.len() > quoted_len && painted.ends_with("\x1b[0m") {
            4
        } else {
            0
        };
        let inner = painted.len() - quoted_len - suffix;
        (painted, (name_start + inner, quoted_len))
    };
    s.push_str(&name_only);
    if e.is_symlink() {
        if e.target.is_some() {
            s.push_str(" -> ");
            s.push_str(&colored_name(e, opts, ctx, true));
            if opts.classify != Indicator::None && e.linkok {
                let c = type_indicator(true, e.linkmode, FileType::Normal, opts.classify);
                if c != '\0' {
                    s.push(c);
                }
            }
        }
    } else {
        let c = ind_char(e, opts);
        if c != '\0' {
            s.push(c);
        }
    }
    let (ns, nlen) = name_rng;
    (s, (ns, ns + nlen))
}

// ---------------------------------------------------------------- columns

struct ColumnInfo {
    col_arr: Vec<usize>,
    line_len: usize,
    valid: bool,
}

/// GNU calculate_columns + printing for -C (vertical) and -x (horizontal).
#[allow(clippy::too_many_arguments)]
fn emit_columns(
    items: &[Entry],
    opts: &LsOptions,
    ctx: &Ctx,
    w: &Widths,
    vertical: bool,
    line_length: usize,
    tabsize: usize,
    eol: char,
) -> String {
    let n = items.len();
    if n == 0 {
        return String::new();
    }
    // name lengths
    let lens: Vec<usize> = items.iter().map(|e| frills_len(e, opts, w)).collect();
    let max_idx = line_length / 3 + usize::from(line_length % 3 != 0);
    let max_cols = max_idx.min(n);
    // candidate column counts 1..=max_cols
    let mut infos: Vec<ColumnInfo> = Vec::with_capacity(max_cols);
    for i in 0..max_cols {
        infos.push(ColumnInfo {
            col_arr: vec![3; i + 1],
            line_len: (i + 1) * 3,
            valid: true,
        });
    }
    for (filesno, &name_len) in lens.iter().enumerate() {
        for (i, info) in infos.iter_mut().enumerate() {
            if !info.valid {
                continue;
            }
            let ncols = i + 1;
            let idx = if vertical {
                filesno / ((n + i) / ncols)
            } else {
                filesno % ncols
            };
            let real = name_len + if idx == i { 0 } else { 2 };
            if info.col_arr[idx] < real {
                info.line_len += real - info.col_arr[idx];
                info.col_arr[idx] = real;
                info.valid = info.line_len < line_length;
            }
        }
    }
    // find max valid cols
    let mut cols = 1usize;
    for c in (2..=max_cols).rev() {
        if infos[c - 1].valid {
            cols = c;
            break;
        }
    }
    let line_fmt = &infos[cols - 1];
    column_output(
        items,
        opts,
        ctx,
        w,
        vertical,
        cols,
        &line_fmt.col_arr,
        lens,
        tabsize,
        eol,
    )
}

/// Build columnar output with tab-aware indent (display-column tracked).
#[allow(clippy::too_many_arguments)]
fn column_output(
    items: &[Entry],
    opts: &LsOptions,
    ctx: &Ctx,
    w: &Widths,
    vertical: bool,
    cols: usize,
    col_arr: &[usize],
    lens: Vec<usize>,
    tabsize: usize,
    eol: char,
) -> String {
    let n = items.len();
    let mut out = String::new();
    // writer that tracks display column for tab decisions
    struct W {
        s: String,
        col: usize,
        tabsize: usize,
    }
    impl W {
        fn push_str(&mut self, t: &str) {
            for c in t.chars() {
                if c == '\t' {
                    self.col = (self.col / self.tabsize.max(1) + 1) * self.tabsize.max(1);
                } else {
                    self.col += 1;
                }
                self.s.push(c);
            }
        }
        fn newline(&mut self, eol: char) {
            self.s.push(eol);
            self.col = 0;
        }
        fn indent(&mut self, from: usize, to: usize) {
            let (mut f, t) = (from, to);
            while f < t {
                if self.tabsize != 0 && t / self.tabsize > (f + 1) / self.tabsize {
                    self.s.push('\t');
                    f += self.tabsize - f % self.tabsize;
                    self.col = f;
                } else {
                    self.s.push(' ');
                    f += 1;
                    self.col = f;
                }
            }
        }
    }
    let mut wr = W {
        s: String::new(),
        col: 0,
        tabsize,
    };

    if vertical {
        let rows = n / cols + usize::from(n % cols != 0);
        for row in 0..rows {
            let mut filesno = row;
            let mut col = 0usize;
            let mut pos = 0usize;
            wr.col = 0;
            loop {
                let e = &items[filesno];
                let name_len = lens[filesno];
                let max_len = col_arr[col];
                col += 1;
                let (text, _) = print_frills(e, opts, ctx, w);
                wr.push_str(&text);
                filesno += rows;
                if filesno >= n {
                    break;
                }
                wr.indent(pos + name_len, pos + max_len);
                pos += max_len;
            }
            wr.newline(eol);
        }
    } else {
        // horizontal: filesno % cols
        let mut pos = 0usize;
        let mut prev_len = 0usize;
        let mut prev_max = col_arr[0];
        wr.col = 0;
        for filesno in 0..n {
            let col = filesno % cols;
            if col == 0 && filesno != 0 {
                wr.newline(eol);
                pos = 0;
            } else if filesno != 0 {
                wr.indent(pos + prev_len, pos + prev_max);
                pos += prev_max;
            }
            let e = &items[filesno];
            let (text, _) = print_frills(e, opts, ctx, w);
            wr.push_str(&text);
            prev_len = lens[filesno];
            prev_max = col_arr[col];
        }
        wr.newline(eol);
    }
    out.push_str(&wr.s);
    out
}

/// print name + inode/block/context prefixes (non-long formats)
fn print_frills(e: &Entry, opts: &LsOptions, ctx: &Ctx, w: &Widths) -> (String, usize) {
    let mut s = String::new();
    if opts.inode {
        let v = if e.stat_ok {
            e.ino.to_string()
        } else {
            "?".to_string()
        };
        s.push_str(&format!("{:>w$} ", v, w = w.ino));
    }
    if opts.blocks {
        s.push_str(&format!("{:>w$} ", blk_str(e, opts), w = w.blk));
    }
    if opts.context {
        s.push_str("? ");
    }
    let name = colored_name(e, opts, ctx, false);
    s.push_str(&name);
    (s, frills_len(e, opts, w))
}

// ---------------------------------------------------------------- emit formats

#[allow(clippy::too_many_arguments)]
fn emit_entries(
    entries: &[Entry],
    opts: &LsOptions,
    ctx: &Ctx,
    format: Format,
    w: &Widths,
    line_length: usize,
    tabsize: usize,
    dired: bool,
) -> (String, Vec<(usize, usize)>) {
    let eol = if opts.eol_nul { '\0' } else { '\n' };
    if entries.is_empty() {
        return (String::new(), Vec::new());
    }
    if format == Format::Long {
        let mut out = String::new();
        let mut rec = Vec::with_capacity(entries.len());
        for e in entries {
            if dired {
                out.push_str("  ");
            }
            let base = out.len();
            let (line, (ns, ne)) = long_line(e, opts, ctx, w);
            out.push_str(&line);
            rec.push((base + ns, base + ne));
            out.push(eol);
        }
        return (out, rec);
    }
    match format {
        Format::One => {
            let mut out = String::new();
            for e in entries {
                let (t, _) = print_frills(e, opts, ctx, w);
                out.push_str(&t);
                out.push(eol);
            }
            (out, Vec::new())
        }
        Format::Commas => {
            // print_with_separator(',')
            let mut out = String::new();
            let mut pos = 0usize;
            for (i, e) in entries.iter().enumerate() {
                let len = frills_len(e, opts, w);
                if i != 0 {
                    if line_length == 0
                        || (pos + len + 2 < line_length && pos <= usize::MAX - len - 2)
                    {
                        pos += 2;
                        out.push_str(", ");
                    } else {
                        pos = 0;
                        out.push(',');
                        out.push(eol);
                    }
                }
                let (t, _) = print_frills(e, opts, ctx, w);
                out.push_str(&t);
                pos += len;
            }
            out.push(eol);
            (out, Vec::new())
        }
        Format::Vertical | Format::Across => {
            if line_length == 0 {
                // GNU: -w 0 / huge width means "infinity" — print_with_separator
                // joins every entry with two spaces on a single line.
                let mut out = String::new();
                for (i, e) in entries.iter().enumerate() {
                    if i != 0 {
                        out.push(' ');
                        out.push(' ');
                    }
                    let (t, _) = print_frills(e, opts, ctx, w);
                    out.push_str(&t);
                }
                out.push(eol);
                (out, Vec::new())
            } else {
                (
                    emit_columns(
                        entries,
                        opts,
                        ctx,
                        w,
                        format == Format::Vertical,
                        line_length,
                        tabsize,
                        eol,
                    ),
                    Vec::new(),
                )
            }
        }
        Format::Auto | Format::Long => unreachable!(),
    }
}

// ---------------------------------------------------------------- ignored

#[derive(Clone, Copy, PartialEq, Eq)]
enum IgnoreMode {
    Default,
    DotAndDotDot,
    Minimal,
}

fn file_ignored(name: &str, mode: IgnoreMode, opts: &LsOptions) -> bool {
    match mode {
        // -a / -f: show everything (still subject to --ignore)
        IgnoreMode::Minimal => {}
        // -A: show dotfiles but not the implied . and ..
        IgnoreMode::DotAndDotDot => {
            if name == "." || name == ".." {
                return true;
            }
        }
        // default: hide all dotfiles
        IgnoreMode::Default => {
            if name.starts_with('.') {
                return true;
            }
        }
    }
    if mode != IgnoreMode::Minimal && opts.hide.iter().any(|p| wildcard_match(p, name)) {
        return true;
    }
    opts.ignores.iter().any(|p| wildcard_match(p, name))
}

// ---------------------------------------------------------------- engine

struct PendingDir {
    name: Option<String>, // None = loop-detection marker
    realname: Option<String>,
    path: PathBuf,
    command_line_arg: bool,
    dev: u64,
    ino: u64,
}

struct Engine<'a> {
    opts: &'a LsOptions,
    ctx: Ctx,
    format: Format,
    sort: SortKey,
    line_length: usize,
    tabsize: usize,
    ignore_mode: IgnoreMode,
    pending: Vec<PendingDir>, // head = index 0 (prepend semantics)
    active_dirs: HashSet<(u64, u64)>,
    out: String,
    err: String,
    status: i32,
    first_dir_printed: bool,
    print_dir_name: bool,
    seen_any_dir: bool,
    /// --dired active (only meaningful with long format; GNU masks it).
    dired: bool,
    /// //DIRED// byte-offset pairs for entry names.
    dired_names: Vec<(usize, usize)>,
    /// //SUBDIRED// byte-offset pairs for directory header names.
    dired_subdirs: Vec<(usize, usize)>,
}

impl<'a> Engine<'a> {
    fn eol(&self) -> char {
        if self.opts.eol_nul {
            '\0'
        } else {
            '\n'
        }
    }

    fn fail(&mut self, serious: bool, msg: &str) {
        self.err.push_str(&format!("{}: {}\n", self.ctx.prog, msg));
        if serious {
            self.status = 2;
        } else if self.status == 0 {
            self.status = 1;
        }
    }

    fn sort_entries(&self, entries: &mut [Entry]) {
        let opts = self.opts;
        let sort = self.sort;
        // stable sort
        entries.sort_by(|a, b| cmp_entries(a, b, opts, sort));
    }

    /// extract directory entries into pending queue (prepend, reverse order)
    fn extract_dirs(&mut self, entries: &mut Vec<Entry>, prefix: &str, arg: bool) {
        // marker for loop detection when recursing
        if self.opts.recursive && !prefix.is_empty() {
            // marker handled by caller via active_dirs; skip explicit marker
        }
        let ignore_dd = !prefix.is_empty();
        // iterate in reverse, prepend -> preserves sorted order at front
        for i in (0..entries.len()).rev() {
            let is_dir =
                entries[i].filetype == FileType::Dir || entries[i].filetype == FileType::ArgDir;
            if is_dir {
                let name = &entries[i].name;
                if ignore_dd && (name == "." || name == "..") {
                    continue;
                }
                let qname = if prefix.is_empty() || name.starts_with('/') {
                    name.clone()
                } else {
                    format!("{}/{}", prefix.trim_end_matches('/'), name)
                };
                let realname = entries[i]
                    .realname
                    .clone()
                    .or_else(|| entries[i].target.clone());
                let path = entries[i].path.clone();
                self.pending.insert(
                    0,
                    PendingDir {
                        name: Some(qname),
                        realname,
                        path,
                        command_line_arg: arg,
                        dev: entries[i].dev,
                        ino: entries[i].ino,
                    },
                );
            }
        }
        entries.retain(|e| e.filetype != FileType::ArgDir);
        // GNU removes only arg_directory from display; directory entries
        // (non-operand) stay listed when not recursive? NO — extract is only
        // called when recursive for dir contents, or for operands. For
        // operands, arg dirs are removed; plain 'directory' type operands
        // can't occur (operands are arg or file). For -R contents, ALL dirs
        // are extracted. So retain removes Dir too — correct here.
    }

    fn print_entries(&mut self, entries: &[Entry]) {
        let w = compute_widths(entries, self.opts, &self.ctx);
        let base = self.out.len();
        let (s, rec) = emit_entries(
            entries,
            self.opts,
            &self.ctx,
            self.format,
            &w,
            self.line_length,
            self.tabsize,
            self.dired,
        );
        if self.dired {
            self.dired_names
                .extend(rec.into_iter().map(|(a, b)| (base + a, base + b)));
        }
        self.out.push_str(&s);
    }

    fn total_line(&self, entries: &[Entry]) -> String {
        let total: u64 = entries.iter().map(|e| e.blocks.max(0) as u64).sum();
        format!(
            "total {}",
            human_readable(total, self.opts.human_opts, 512, self.opts.block_size)
        )
    }

    fn print_dir(&mut self, p: &PendingDir) {
        let name = p.name.clone().unwrap_or_default();
        let display = p.realname.clone().unwrap_or_else(|| name.clone());
        // loop detection
        let key = (p.dev, p.ino);
        let track = self.opts.recursive && key != (0, 0);
        if track && self.active_dirs.contains(&key) {
            self.err.push_str(&format!(
                "{}: {}: not listing already-listed directory\n",
                self.ctx.prog, name
            ));
            self.status = 2;
            return;
        }
        if track {
            self.active_dirs.insert(key);
        }
        use rustix::fs::{openat, Dir as RxDir, Mode, OFlags, CWD};
        let fd = openat(
            CWD,
            &p.path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        );
        let mut entries: Vec<Entry> = Vec::new();
        match fd {
            Err(e) => {
                let msg = errstr(&io::Error::from(e));
                if track {
                    self.active_dirs.remove(&key);
                }
                self.fail(
                    p.command_line_arg,
                    &format!("cannot open directory {}: {}", name, msg),
                );
                return;
            }
            Ok(f) => {
                let rxdir = match RxDir::read_from(&f) {
                    Ok(d) => d,
                    Err(e) => {
                        if track {
                            self.active_dirs.remove(&key);
                        }
                        self.fail(
                            false,
                            &format!(
                                "reading directory {}: {}",
                                name,
                                errstr(&io::Error::from(e))
                            ),
                        );
                        return;
                    }
                };
                for de in rxdir {
                    let de = match de {
                        Ok(d) => d,
                        Err(e) => {
                            self.fail(
                                false,
                                &format!(
                                    "reading directory {}: {}",
                                    name,
                                    errstr(&io::Error::from(e))
                                ),
                            );
                            break;
                        }
                    };
                    let ename = de.file_name().to_string_lossy().into_owned();
                    if file_ignored(&ename, self.ignore_mode, self.opts) {
                        continue;
                    }
                    let epath = p.path.join(&ename);
                    let follow = matches!(self.opts.dereference, Deref::Always);
                    let mut e = gobble(ename.clone(), epath.clone(), follow, false);
                    if !e.stat_ok {
                        // learn the type via lstat for the ?-entry display
                        if let Some(lx) = statx_path(&epath, false) {
                            e.filetype = filetype_of_mode(lx.stx_mode as u32);
                            e.mode = lx.stx_mode as u32;
                        }
                        let emsg = statx_err(&epath, follow);
                        self.fail(false, &format!("cannot access '{}': {}", ename, emsg));
                    }
                    if e.is_symlink() {
                        if let Some(t) = &e.target {
                            let tp = if Path::new(t).is_absolute() {
                                PathBuf::from(t)
                            } else {
                                p.path.join(t)
                            };
                            if let Some(sx) = statx_path(&tp, true) {
                                e.linkok = true;
                                e.linkmode = sx.stx_mode as u32;
                            }
                        }
                    }
                    entries.push(e);
                }
            }
        }
        self.sort_entries(&mut entries);
        if self.opts.recursive {
            self.extract_dirs(&mut entries, &name, false);
        }
        // header
        if !self.first_dir_printed {
            // first dir: no leading blank unless files were printed (handled by caller via out state)
        }
        if self.opts.recursive || self.print_dir_name {
            if !self.out.is_empty() && !self.out.ends_with('\n') {
                // shouldn't happen
            }
            // GNU prints '\n' before header when !first
            if self.seen_any_dir {
                self.out.push('\n');
            }
            if self.dired {
                self.out.push_str("  ");
            }
            let hstart = self.out.len();
            self.out.push_str(&display);
            if self.dired {
                self.dired_subdirs.push((hstart, self.out.len()));
            }
            self.out.push(':');
            self.out.push(self.eol());
        } else if self.seen_any_dir {
            self.out.push('\n');
        }
        self.seen_any_dir = true;
        self.first_dir_printed = true;
        if self.format == Format::Long || self.opts.blocks {
            if self.dired {
                self.out.push_str("  ");
            }
            self.out.push_str(&self.total_line(&entries));
            self.out.push(self.eol());
        }
        self.print_entries(&entries);
        if track {
            self.active_dirs.remove(&key);
        }
    }
}

// extend Engine with seen_any_dir via wrapper struct field hack:
// (added below via impl block on a wrapper)

fn errstr(e: &io::Error) -> String {
    let s = e.to_string();
    match s.find(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

// ---------------------------------------------------------------- args

fn need_arg(args: &[String], i: &mut usize, opt: &str) -> Result<String, String> {
    *i += 1;
    if *i < args.len() {
        Ok(args[*i].clone())
    } else {
        Err(format!("option '{}' requires an argument", opt))
    }
}

fn need_arg_short(args: &[String], i: &mut usize, c: char) -> Result<String, String> {
    *i += 1;
    if *i < args.len() {
        Ok(args[*i].clone())
    } else {
        Err(format!("option requires an argument -- '{}'", c))
    }
}

/// gnulib human_options/humblock: parse a --block-size / BLOCK_SIZE spec.
/// Returns (human_opts, block_size) or None on any parse error.
fn human_options(spec: &str) -> Option<(u32, u64)> {
    let mut opts = 0u32;
    let mut s = spec;
    if let Some(r) = s.strip_prefix('\'') {
        opts |= H_GROUP_DIGITS;
        s = r;
    }
    // ARGMATCH {"human-readable", "si"} — unique-prefix matching.
    const TABLE: [(&str, u32); 2] = [
        ("human-readable", H_AUTOSCALE | H_SI | H_BASE_1024),
        ("si", H_AUTOSCALE | H_SI),
    ];
    let mut found: Option<usize> = None;
    let mut ambiguous = false;
    if !s.is_empty() {
        for (i, (name, _)) in TABLE.iter().enumerate() {
            if s == *name {
                found = Some(i);
                ambiguous = false;
                break;
            }
            if name.starts_with(s) {
                if found.is_some() {
                    ambiguous = true;
                } else {
                    found = Some(i);
                }
            }
        }
    }
    let block_size: u64;
    if let Some(i) = found {
        if ambiguous {
            return None;
        }
        opts |= TABLE[i].1;
        block_size = 1;
    } else {
        let (v, ptr) = xstrtoumax_blocksize(s)?;
        block_size = v;
        // humblock flag detection: walk spec while non-digit up to ptr.
        let bytes = s.as_bytes();
        let mut j = 0usize;
        let hit = loop {
            let c = if j < bytes.len() { bytes[j] } else { 0 };
            if c.is_ascii_digit() {
                break false;
            }
            if j == ptr {
                break true;
            }
            j += 1;
        };
        if hit {
            opts |= H_SI;
            let last = bytes[ptr - 1];
            if last == b'B' {
                opts |= H_B;
            }
            if last != b'B' || (ptr >= 2 && bytes[ptr - 2] == b'i') {
                opts |= H_BASE_1024;
            }
        }
    }
    if block_size == 0 {
        return None; // humblock: 0 → LONGINT_INVALID
    }
    Some((opts, block_size))
}

/// gnulib xstrtoumax with valid_suffixes "eEgGkKmMpPtTyYzZ0" (base 0).
/// Returns (value, ptr byte offset). None on any error.
fn xstrtoumax_blocksize(s: &str) -> Option<(u64, usize)> {
    const VALID: &[u8] = b"eEgGkKmMpPtTyYzZ0";
    let b = s.as_bytes();
    let mut i = 0usize;
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    if i < b.len() && b[i] == b'-' {
        return None;
    }
    if i < b.len() && b[i] == b'+' {
        i += 1;
    }
    let digit_start = i;
    let mut val: u64 = 0;
    let mut any = false;
    // strtoumax base 0: hex / octal / decimal.
    if i + 1 < b.len() && b[i] == b'0' && (b[i + 1] | 32) == b'x' {
        let hs = i + 2;
        let mut j = hs;
        while j < b.len() && b[j].is_ascii_hexdigit() {
            j += 1;
        }
        if j > hs {
            for &d in &b[hs..j] {
                val = val
                    .checked_mul(16)?
                    .checked_add((d as char).to_digit(16)? as u64)?;
            }
            i = j;
            any = true;
        } else {
            // "0x" with no hex digits parses as just "0".
            i = digit_start + 1;
            val = 0;
            any = true;
        }
    } else if i < b.len() && b[i] == b'0' {
        let mut j = i;
        while j < b.len() && (b'0'..=b'7').contains(&b[j]) {
            j += 1;
        }
        if j > i {
            for &d in &b[i..j] {
                val = val.checked_mul(8)?.checked_add((d - b'0') as u64)?;
            }
            i = j;
        } else {
            i += 1;
            val = 0;
        }
        any = true;
    } else {
        let mut j = i;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > i {
            for &d in &b[i..j] {
                val = val.checked_mul(10)?.checked_add((d - b'0') as u64)?;
            }
            i = j;
            any = true;
        }
    }
    if !any {
        // No digits: a valid suffix implies the number is 1.
        if i < b.len() && VALID.contains(&b[i]) {
            val = 1;
        } else {
            return None;
        }
    }
    // Overflow during digit parse → LONGINT_OVERFLOW (still an error here).
    // (checked_* returned None above on overflow — treat as invalid.)

    if i < b.len() {
        let c = b[i];
        if !VALID.contains(&c) {
            return None; // LONGINT_INVALID_SUFFIX_CHAR
        }
        // Power letters get optional second suffix (iB / B / D) since
        // valid_suffixes contains '0'.
        const POWER: &[u8] = b"EGgkKMmPtTYZ";
        let mut suffixes = 1usize;
        let mut base: u64 = 1024;
        if POWER.contains(&c) {
            if i + 2 < b.len() && b[i + 1] == b'i' && b[i + 2] == b'B' {
                suffixes += 2;
            } else if i + 1 < b.len() && (b[i + 1] == b'B' || b[i + 1] == b'D') {
                base = 1000;
                suffixes += 1;
            }
        }
        let power: u32 = match c {
            b'E' => 6,
            b'G' | b'g' => 3,
            b'k' | b'K' => 1,
            b'M' | b'm' => 2,
            b'P' => 5,
            b'T' | b't' => 4,
            b'Y' => 8,
            b'Z' => 7,
            _ => return None, // 'e','p','y','z','0' → INVALID_SUFFIX_CHAR
        };
        for _ in 0..power {
            val = val.checked_mul(base)?;
        }
        i += suffixes;
        if i < b.len() {
            return None; // trailing garbage → INVALID_SUFFIX_CHAR
        }
    }
    Some((val, i))
}

/// Parse args. Returns (options, operands). mode set by caller via set_mode.
pub fn parse_args(args: &[String]) -> Result<(LsOptions, Vec<String>), String> {
    parse_args_mode(LsMode::Ls, args)
}

pub fn parse_args_mode(mode: LsMode, args: &[String]) -> Result<(LsOptions, Vec<String>), String> {
    let mut o = LsOptions {
        mode,
        ..Default::default()
    };
    if mode == LsMode::Dir {
        // GNU dir prepends "-C -b": the default format is a fallback,
        // so explicit user format flags (-1/-x/-l/...) still win.
        o.format = Format::Vertical;
        o.quote = QuoteStyle::Escape;
    } else if mode == LsMode::Vdir {
        // GNU vdir prepends "-l -b" likewise.
        o.format = Format::Long;
        o.long = true;
        o.quote = QuoteStyle::Escape;
    }
    let mut files: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut end_opts = false;
    while i < args.len() {
        let a = &args[i];
        if end_opts || !a.starts_with('-') || a == "-" {
            files.push(a.clone());
            i += 1;
            continue;
        }
        if a == "--" {
            end_opts = true;
            i += 1;
            continue;
        }
        if let Some(long) = a.strip_prefix("--") {
            let (name, val) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (long, None),
            };
            let need = |i: &mut usize, name: &str| -> Result<String, String> {
                if let Some(v) = &val {
                    return Ok(v.clone());
                }
                need_arg(args, i, name)
            };
            match name {
                "help" => return Err("__help__".to_string()),
                "version" => return Err("__version__".to_string()),
                "all" => {
                    o.all = true;
                    o.dot_mode = 2;
                }
                "almost-all" => {
                    o.almost_all = true;
                    o.dot_mode = 1;
                }
                "author" => o.author = true,
                "escape" => {
                    o.quote = QuoteStyle::Escape;
                    o.quote_set = true;
                }
                "directory" => o.directory = true,
                "dired" => o.dired = true,
                "context" => o.context = true,
                "zero" => {
                    // GNU ZERO_OPTION: NUL line endings, no control-char
                    // hiding, one-per-line unless already long, no color,
                    // literal quoting.
                    o.eol_nul = true;
                    o.hide_control = false;
                    if !(o.format_explicit && o.format == Format::Long) {
                        o.format = Format::One;
                        o.format_explicit = true;
                    }
                    o.color = ColorMode::Never;
                    o.quote = QuoteStyle::Literal;
                    o.quote_set = true;
                }
                "recursive" => o.recursive = true,
                "numeric-uid-gid" => {
                    // GNU: --numeric-uid-gid is identical to -n.
                    o.numeric = true;
                    o.long = true;
                    o.format = Format::Long;
                    o.format_explicit = true;
                }
                "inode" => o.inode = true,
                "size" => o.blocks = true,
                "human-readable" => {
                    o.human_opts = H_AUTOSCALE | H_SI | H_BASE_1024;
                    o.file_human_opts = o.human_opts;
                    o.block_size = 1;
                    o.file_block_size = 1;
                    o.block_size_explicit = true;
                    o.human = true;
                }
                "si" => {
                    o.human_opts = H_AUTOSCALE | H_SI;
                    o.file_human_opts = o.human_opts;
                    o.block_size = 1;
                    o.file_block_size = 1;
                    o.block_size_explicit = true;
                    o.human = true;
                }
                "dereference" => o.dereference = Deref::Always,
                "hide" => {
                    let p = need(&mut i, "--hide")?;
                    o.hide.push(p);
                }
                "hide-control-chars" => o.hide_control = true,
                "show-control-chars" => o.hide_control = false,
                "indicator-style" => {
                    let v = need(&mut i, "--indicator-style")?;
                    o.classify = match v.as_str() {
                        "none" => Indicator::None,
                        "slash" => Indicator::Slash,
                        "file-type" => Indicator::FileType,
                        "classify" => Indicator::Classify,
                        _ => return Err(format!("invalid argument {} for --indicator-style", v)),
                    };
                }
                "file-type" => o.classify = Indicator::FileType,
                "classify" => {
                    // optional =WHEN
                    o.classify = Indicator::Classify;
                }
                "format" => {
                    let v = need(&mut i, "--format")?;
                    o.format = match v.as_str() {
                        "across" | "horizontal" => Format::Across,
                        "commas" => Format::Commas,
                        "long" | "verbose" => {
                            o.long = true;
                            Format::Long
                        }
                        "single-column" => Format::One,
                        "vertical" => Format::Vertical,
                        _ => return Err(format!("invalid argument {} for --format", v)),
                    };
                    o.format_explicit = true;
                }
                "full-time" => {
                    o.long = true;
                    o.time_style = "full-iso".to_string();
                    o.format = Format::Long;
                    o.format_explicit = true;
                }
                "group-directories-first" => o.group_dirs_first = true,
                "no-group" => o.no_group = true,
                "color" => {
                    let v = if let Some(v) = &val {
                        v.clone()
                    } else {
                        // --color with no = → always? GNU: --color alone = always
                        "always".to_string()
                    };
                    // but --color (no arg at all) → always; handle below via val presence
                    o.color = match v.as_str() {
                        "always" => ColorMode::Always,
                        "auto" => ColorMode::Auto,
                        "never" => ColorMode::Never,
                        _ => return Err(format!("invalid argument {} for --color", v)),
                    };
                    if val.is_none() {
                        o.color = ColorMode::Always;
                    }
                }
                "hyperlink" => {}
                "quoting-style" => {
                    let v = need(&mut i, "--quoting-style")?;
                    o.quote = match v.as_str() {
                        "literal" => QuoteStyle::Literal,
                        "shell" => QuoteStyle::Shell,
                        "shell-always" => QuoteStyle::ShellAlways,
                        "shell-escape" => QuoteStyle::ShellEscape,
                        "shell-escape-always" => QuoteStyle::ShellEscapeAlways,
                        "c" => QuoteStyle::C,
                        "c-maybe" => QuoteStyle::CMaybe,
                        "escape" => QuoteStyle::Escape,
                        "locale" | "clocale" => QuoteStyle::Locale,
                        _ => return Err(format!("invalid argument {} for --quoting-style", v)),
                    };
                    o.quote_set = true;
                }
                "sort" => {
                    let v = need(&mut i, "--sort")?;
                    o.sort = Some(match v.as_str() {
                        "none" => SortKey::None,
                        "time" => SortKey::Time,
                        "size" => SortKey::Size,
                        "extension" => SortKey::Extension,
                        "width" => SortKey::Width,
                        "version" => SortKey::Version,
                        "name" => SortKey::Name,
                        _ => return Err(format!("invalid argument {} for --sort", v)),
                    });
                }
                "time" => {
                    let v = need(&mut i, "--time")?;
                    o.time_field = match v.as_str() {
                        "atime" | "access" | "use" => TimeField::Access,
                        "ctime" | "status" => TimeField::Change,
                        "mtime" | "modify" => TimeField::Modify,
                        "birth" | "creation" => TimeField::Birth,
                        _ => return Err(format!("invalid argument {} for --time", v)),
                    };
                }
                "time-style" => {
                    o.time_style = need(&mut i, "--time-style")?;
                }
                "width" => {
                    let v = need(&mut i, "--width")?;
                    o.width = v
                        .parse()
                        .map_err(|_| format!("invalid line width: {}", v))?;
                }
                "block-size" => {
                    let v = need(&mut i, "--block-size")?;
                    let (h, bs) = human_options(&v)
                        .ok_or_else(|| format!("invalid --block-size argument {}", v))?;
                    o.human_opts = h;
                    o.file_human_opts = h;
                    o.block_size = bs;
                    o.file_block_size = bs;
                    o.block_size_explicit = true;
                }
                "ignore" => {
                    let p = need(&mut i, "--ignore")?;
                    o.ignores.push(p);
                }
                "dereference-command-line" => o.dereference = Deref::Args,
                "dereference-command-line-symlink-to-dir" => o.dereference = Deref::ArgsToDir,
                _ => return Err(format!("unrecognized option '--{}'", name)),
            }
            i += 1;
            continue;
        }
        // short options cluster
        let chars: Vec<char> = a[1..].chars().collect();
        let mut j = 0usize;
        while j < chars.len() {
            let c = chars[j];
            let mut take_val = |j: &mut usize| -> Result<String, String> {
                // rest of cluster or next arg
                if *j + 1 < chars.len() {
                    let s: String = chars[*j + 1..].iter().collect();
                    *j = chars.len();
                    Ok(s)
                } else {
                    need_arg_short(args, &mut i, c)
                }
            };
            match c {
                'a' => {
                    o.all = true;
                    o.dot_mode = 2;
                }
                'A' => {
                    o.almost_all = true;
                    o.dot_mode = 1;
                }
                'b' => {
                    o.quote = QuoteStyle::Escape;
                    o.quote_set = true;
                }
                'c' => o.time_field = TimeField::Change,
                'd' => o.directory = true,
                'f' => {
                    // GNU: -f is -aU -1 --color=none --hyperlink=none while
                    // disabling -s; if format_opt == long_format it is reset
                    // to -1 (mode default), not to one-per-line.
                    o.unsorted_f = true;
                    o.sort = Some(SortKey::None);
                    if o.format_explicit && o.format == Format::Long {
                        o.format_explicit = false;
                    }
                    o.color = ColorMode::Never;
                    o.blocks = false;
                }
                'F' => o.classify = Indicator::Classify,
                'g' => {
                    o.long = true;
                    o.no_owner = true;
                    o.format = Format::Long;
                    o.format_explicit = true;
                }
                'G' => o.no_group = true,
                'h' => {
                    o.human_opts = H_AUTOSCALE | H_SI | H_BASE_1024;
                    o.file_human_opts = o.human_opts;
                    o.block_size = 1;
                    o.file_block_size = 1;
                    o.block_size_explicit = true;
                    o.human = true;
                }
                'H' => o.dereference = Deref::Args,
                'i' => o.inode = true,
                'I' => {
                    let p = take_val(&mut j)?;
                    o.ignores.push(p);
                }
                'k' => o.kibibytes = true,
                'l' => {
                    o.long = true;
                    o.format = Format::Long;
                    o.format_explicit = true;
                }
                'L' => o.dereference = Deref::Always,
                'm' => {
                    o.format = Format::Commas;
                    o.format_explicit = true;
                }
                'n' => {
                    o.numeric = true;
                    o.long = true;
                    o.format = Format::Long;
                    o.format_explicit = true;
                }
                'N' => {
                    o.quote = QuoteStyle::Literal;
                    o.quote_set = true;
                }
                'o' => {
                    o.long = true;
                    o.no_group = true;
                    o.format = Format::Long;
                    o.format_explicit = true;
                }
                'p' => o.classify = Indicator::Slash,
                'q' => o.hide_control = true,
                'Q' => {
                    o.quote = QuoteStyle::C;
                    o.quote_set = true;
                    o.hide_control = false;
                }
                'r' => o.reverse = true,
                'R' => o.recursive = true,
                's' => o.blocks = true,
                'S' => o.sort = Some(SortKey::Size),
                't' => o.sort = Some(SortKey::Time),
                'T' => {
                    let v = take_val(&mut j)?;
                    o.tabsize = v.parse().map_err(|_| format!("invalid tab size: {}", v))?;
                }
                'u' => o.time_field = TimeField::Access,
                'U' => o.sort = Some(SortKey::None),
                'v' => o.sort = Some(SortKey::Version),
                'w' => {
                    let v = take_val(&mut j)?;
                    o.width = v
                        .parse()
                        .map_err(|_| format!("invalid line width: {}", v))?;
                }
                'x' => {
                    o.format = Format::Across;
                    o.format_explicit = true;
                }
                'X' => o.sort = Some(SortKey::Extension),
                'C' => {
                    o.format = Format::Vertical;
                    o.format_explicit = true;
                }
                '1' => {
                    // GNU: -1 has no effect after -l (format_opt == long).
                    if !(o.format_explicit && o.format == Format::Long) {
                        o.format = Format::One;
                        o.format_explicit = true;
                    }
                }
                'Z' => o.context = true,
                'B' => {
                    o.ignores.push("*~".to_string());
                    o.ignores.push(".*~".to_string());
                }
                'D' => o.dired = true,
                '?' => return Err("__help__".to_string()),
                _ => return Err(format!("invalid option -- '{}'", c)),
            }
            j += 1;
        }
        i += 1;
    }
    Ok((o, files))
}

// ---------------------------------------------------------------- run

fn is_terminal() -> bool {
    std::io::stdout().is_terminal()
}

/// Resolve format: explicit user option or the ls_mode default.
/// Mirrors GNU ls.c `format = format_opt >= 0 ? format_opt : <mode default>`.
fn resolve_format(opts: &LsOptions, is_tty: bool) -> Format {
    if opts.format_explicit {
        return opts.format;
    }
    match opts.mode {
        LsMode::Ls => {
            if is_tty {
                Format::Vertical
            } else {
                Format::One
            }
        }
        LsMode::Dir => Format::Vertical,
        LsMode::Vdir => Format::Long,
    }
}

/// Run ls. Returns (stdout, stderr, exit_status).
pub fn run(files: &[String], opts: &LsOptions) -> (String, String, i32) {
    run_prog("ls", files, opts)
}

/// Run with custom program name and mode (dir/vdir reuse).
pub fn run_prog(prog: &str, files: &[String], opts_in: &LsOptions) -> (String, String, i32) {
    run_mode(prog, opts_in.mode, files, opts_in)
}

pub fn run_mode(
    prog: &str,
    mode: LsMode,
    files: &[String],
    opts_in: &LsOptions,
) -> (String, String, i32) {
    let mut opts = opts_in.clone();
    opts.mode = mode;
    let is_tty = is_terminal();

    // quoting style resolution
    if !opts.quote_set {
        // quote field already defaulted per mode; env QUOTING_STYLE overrides
        if let Ok(qs) = std::env::var("QUOTING_STYLE") {
            let q = match qs.as_str() {
                "literal" => Some(QuoteStyle::Literal),
                "shell" => Some(QuoteStyle::Shell),
                "shell-always" => Some(QuoteStyle::ShellAlways),
                "shell-escape-always" => Some(QuoteStyle::ShellEscapeAlways),
                "shell-escape" => Some(QuoteStyle::ShellEscape),
                "c" => Some(QuoteStyle::C),
                "c-maybe" => Some(QuoteStyle::CMaybe),
                "escape" => Some(QuoteStyle::Escape),
                "locale" | "clocale" => Some(QuoteStyle::Locale),
                _ => None,
            };
            if let Some(q) = q {
                opts.quote = q;
            }
        } else if matches!(mode, LsMode::Ls) {
            opts.quote = if is_tty {
                QuoteStyle::ShellEscape
            } else {
                QuoteStyle::Literal
            };
        }
        // dir/vdir keep Escape default
    }

    // hide_control default: tty only (unless -q/--show-control-chars)
    // (opts.hide_control already set by flags; default false ≈ non-tty)

    let format = resolve_format(&opts, is_tty);
    // GNU prints long-format fields iff format == long_format; there is no
    // separate "long" flag. Normalize so field-width/emit paths agree.
    opts.long = format == Format::Long;
    let sort = effective_sort(&opts, format);

    // block size resolution
    if !opts.block_size_explicit {
        // LS_BLOCK_SIZE / BLOCK_SIZE env
        let env_bs = std::env::var("LS_BLOCK_SIZE")
            .ok()
            .or_else(|| std::env::var("BLOCK_SIZE").ok());
        if let Some(v) = env_bs {
            if let Some((h, bs)) = human_options(&v) {
                opts.human_opts = h;
                opts.file_human_opts = h;
                opts.block_size = bs;
                opts.file_block_size = bs;
                opts.block_size_explicit = true;
            }
        }
        if opts.kibibytes {
            opts.human_opts = 0;
            opts.block_size = 1024;
        }
    }
    if opts.block_size == 0 {
        opts.block_size = 1024;
    }

    // line length
    let needs_width = matches!(format, Format::Vertical | Format::Across | Format::Commas)
        || matches!(opts.color, ColorMode::Always)
        || (opts.color == ColorMode::Auto && is_tty);
    let mut line_length: i64 = if opts.width >= 0 {
        opts.width
    } else if needs_width {
        if let Ok(c) = std::env::var("COLUMNS") {
            c.parse().unwrap_or(80)
        } else {
            80
        }
    } else {
        0
    };
    if line_length < 0 {
        line_length = 80;
    }
    let line_length = line_length as usize;

    // tabsize
    let mut tabsize: i64 = if opts.tabsize >= 0 {
        opts.tabsize
    } else if let Ok(t) = std::env::var("TABSIZE") {
        t.parse().unwrap_or(8)
    } else {
        8
    };
    if tabsize < 0 {
        tabsize = 8;
    }
    // colors disable tabs
    let color_on = match opts.color {
        ColorMode::Always => true,
        ColorMode::Never => false,
        ColorMode::Auto => is_tty,
    };
    if color_on {
        tabsize = 0;
    }

    // ignore mode
    let ignore_mode = if opts.unsorted_f || opts.dot_mode == 2 {
        IgnoreMode::Minimal
    } else if opts.dot_mode == 1 {
        IgnoreMode::DotAndDotDot
    } else {
        IgnoreMode::Default
    };
    // -a shows . and .. : Minimal shows everything incl . ..
    // -A: DotAndDotDot hides . .. only
    // default: hides all dotfiles
    // BUT -a must ALSO show . and .. — Minimal does (no dot filtering).
    // Wait: -a = IGNORE_MINIMAL in GNU? Recheck: 'a' → IGNORE_MINIMAL.
    // IGNORE_MINIMAL ignores only --ignore patterns → shows . and .. ✓
    // -A → IGNORE_DOT_AND_DOTDOT: hides all dotfiles EXCEPT . .. ✓
    // default IGNORE_DEFAULT: hides all dotfiles + --hide patterns ✓
    // -f → IGNORE_MINIMAL too ✓ (same as -a for filtering)

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() as i64, d.subsec_nanos() as i64))
        .unwrap_or((0, 0));

    let ctx = Ctx {
        users: load_passwd(),
        groups: load_group(),
        colors: ColorDb::from_env(),
        color_on,
        first_color: std::cell::Cell::new(true),
        now,
        prog: prog.to_string(),
    };

    // GNU: --dired is meaningful only with --format=long and sans
    // --hyperlink; otherwise it is silently ignored.
    let dired = opts.dired && format == Format::Long;

    let mut eng = Engine {
        opts: &opts,
        ctx,
        format,
        sort,
        line_length,
        tabsize: tabsize as usize,
        ignore_mode,
        pending: Vec::new(),
        active_dirs: HashSet::new(),
        out: String::new(),
        err: String::new(),
        status: 0,
        first_dir_printed: false,
        print_dir_name: true,
        seen_any_dir: false,
        dired,
        dired_names: Vec::new(),
        dired_subdirs: Vec::new(),
    };

    // operands
    let operands: Vec<String> = if files.is_empty() {
        vec![".".to_string()]
    } else {
        files.to_vec()
    };

    let mut cwd_entries: Vec<Entry> = Vec::new();
    let mut n_files = 0usize;
    let immediate_dirs = opts.directory;

    for op in &operands {
        n_files += 1;
        let p = Path::new(op);
        // trailing slash forces dir
        let trailing = op.len() > 1 && op.ends_with('/');
        // stat decision for operand
        let (follow, is_arg) = (true, true);
        let _ = (follow, is_arg);
        // GNU: command_line_arg always stats (lstat or stat per deref)
        let do_stat = match opts.dereference {
            Deref::Always => true,
            Deref::Args => true,
            Deref::ArgsToDir => true,
            Deref::Never => false,
        };
        // For ArgsToDir we stat then maybe lstat.
        let mut e = if do_stat {
            match entry_from_statx(op.clone(), p.to_path_buf(), true) {
                Some(e) => {
                    if matches!(opts.dereference, Deref::ArgsToDir) && !e.is_dir() {
                        // fall back to lstat
                        match entry_from_statx(op.clone(), p.to_path_buf(), false) {
                            Some(e2) => e2,
                            None => e,
                        }
                    } else {
                        e
                    }
                }
                None => {
                    // stat failed; for ArgsToDir try lstat
                    if matches!(opts.dereference, Deref::ArgsToDir) {
                        match entry_from_statx(op.clone(), p.to_path_buf(), false) {
                            Some(e) => e,
                            None => {
                                eng.fail(
                                    true,
                                    &format!(
                                        "cannot access {}: {}",
                                        quote_diag(op),
                                        io::Error::from_raw_os_error(2)
                                    ),
                                );
                                continue;
                            }
                        }
                    } else {
                        eng.fail(
                            true,
                            &format!("cannot access {}: {}", quote_diag(op), stat_err(p)),
                        );
                        continue;
                    }
                }
            }
        } else {
            match entry_from_statx(op.clone(), p.to_path_buf(), false) {
                Some(e) => e,
                None => {
                    eng.fail(
                        true,
                        &format!("cannot access {}: {}", quote_diag(op), stat_err(p)),
                    );
                    continue;
                }
            }
        };
        let _ = trailing;
        // classify
        if e.filetype == FileType::Dir && !immediate_dirs {
            e.filetype = FileType::ArgDir;
        } else if e.filetype == FileType::Dir {
            // -d: stays directory
        }
        // link info for symlink operands
        if e.is_symlink() {
            eng.gobble_linkinfo(&mut e, p);
        }
        cwd_entries.push(e);
    }

    // sort operands
    eng.sort_entries(&mut cwd_entries);
    // extract arg dirs to pending (prepend in reverse -> sorted order)
    if !immediate_dirs {
        eng.extract_dirs(&mut cwd_entries, "", true);
    }

    // print non-dir operands
    if !cwd_entries.is_empty() {
        eng.print_entries(&cwd_entries);
        if !eng.pending.is_empty() {
            eng.out.push(eng.eol());
        }
    } else if n_files <= 1 && eng.pending.len() == 1 && !opts.recursive {
        eng.print_dir_name = false;
    }

    // process pending dirs (prepend order = head first)
    while !eng.pending.is_empty() {
        let p = eng.pending.remove(0);
        eng.print_dir(&p);
    }

    if eng.dired {
        dired_dump(&mut eng.out, "//DIRED//", &eng.dired_names);
        dired_dump(&mut eng.out, "//SUBDIRED//", &eng.dired_subdirs);
        eng.out.push_str(&format!(
            "//DIRED-OPTIONS// --quoting-style={}\n",
            quote_style_name(opts.quote)
        ));
    }

    (eng.out, eng.err, eng.status)
}

/// Emit a //DIRED// or //SUBDIRED// line: prefix followed by flattened
/// ` start end` pairs, only when at least one pair was recorded.
fn dired_dump(out: &mut String, prefix: &str, pairs: &[(usize, usize)]) {
    if pairs.is_empty() {
        return;
    }
    out.push_str(prefix);
    for &(a, b) in pairs {
        out.push_str(&format!(" {} {}", a, b));
    }
    out.push('\n');
}

fn quote_style_name(q: QuoteStyle) -> &'static str {
    match q {
        QuoteStyle::Literal => "literal",
        QuoteStyle::Escape => "escape",
        QuoteStyle::C => "c",
        QuoteStyle::CMaybe => "c-maybe",
        QuoteStyle::ShellEscape => "shell-escape",
        QuoteStyle::Shell => "shell",
        QuoteStyle::ShellAlways => "shell-always",
        QuoteStyle::ShellEscapeAlways => "shell-escape-always",
        QuoteStyle::Locale => "locale",
    }
}

fn stat_err(p: &Path) -> String {
    match fs::symlink_metadata(p) {
        Err(e) => errstr(&e),
        Ok(_) => "No such file or directory".to_string(),
    }
}

impl<'a> Engine<'a> {
    fn gobble_linkinfo(&mut self, e: &mut Entry, path: &Path) {
        if let Some(t) = &e.target {
            let tp = if Path::new(t).is_absolute() {
                PathBuf::from(t)
            } else {
                path.parent().unwrap_or(Path::new(".")).join(t)
            };
            if let Some(sx) = statx_path(&tp, true) {
                e.linkok = true;
                e.linkmode = sx.stx_mode as u32;
            }
        }
    }
}
