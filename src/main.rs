#![forbid(unsafe_code)]
use sigmaos_ls::{format_long, list_dir, LsOpts};
use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "--version") {
        println!("Usage: ls [OPTION]... [FILE]...\n\nList information about the FILEs (the current directory by default).\nSort entries alphabetically if none of -cftuvSAX or --sort is specified.\n\n  -a, --all                  do not ignore entries starting with .\n  -A, --almost-all           do not list implied . and ..\n  -b                       like --escape, but do not quote nongraphic chars\n  -c                       sort by time, newest first\n  -d, --directory            list directories themselves, not their contents\n  -f                       do not sort, enable -aU, disable -lst\n  -F, --classify             append indicator (one of */=@|) to entries\n  -h, --human-readable       with -l and -s, print sizes like 1K 234M 2G\n  -i                       like -l, but do not list owner\n  -l                       use a long listing format\n  -n, --numeric-uid-gid     like -l, but list numeric user and group IDs\n  -o                       like -l, but do not list group information\n  -p, --indicator-style=slash  append / indicator to directories\n  -q, --hide-control-chars  print ? instead of nongraphic characters\n  -s, --size                 print allocated blocks\n  -S, --sort=size           sort by file size, largest first\n  -t, --sort=time           sort by time, newest first\n  -u                       with -lt: sort by and show access time;\n                            with -l: show access time and sort by name\n  -U, --sort=none           do not sort; list entries in directory order\n  -v                       natural sort of (version) numbers within text\n  -w, --width=COLS          set output width to COLS\n  -x                       list entries by columns\n  -1                       list one file per line\n  -R, --recursive           list subdirectories recursively\n      --color=WHEN         colorize the output\n      --help        display this help and exit\n      --version     output version information and exit");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version") {
        println!("ls (SigmaOS) 0.1.0");
        return ExitCode::SUCCESS;
    }
    let mut o = LsOpts::default();
    let mut files: Vec<String> = Vec::new();
    for a in &args {
        match a.as_str() {
            "-a" | "--all" => o.all = true,
            "-A" | "--almost-all" => o.almost_all = true,
            "-l" => o.long = true,
            "-F" | "--classify" => o.classify = true,
            "-h" | "--human-readable" => o.human = true,
            "-i" => o.inode = true,
            "-n" | "--numeric-uid-gid" => o.numeric = true,
            "-R" | "--recursive" => o.recursive = true,
            "-S" => o.size_sort = true,
            "-t" | "-c" => o.time_sort = true,
            "-r" => o.reverse = true,
            "-1" => o.one_per_line = true,
            "-d"
            | "--directory"
            | "-f"
            | "-s"
            | "--size"
            | "-p"
            | "-q"
            | "--hide-control-chars"
            | "-u"
            | "-U"
            | "--sort=none"
            | "-v"
            | "-w"
            | "--width"
            | "-x"
            | "-b"
            | "--escape"
            | "-o"
            | "--color" => {}
            s if s.starts_with('-') && s.len() > 1 => {
                let mut ok = true;
                for c in s[1..].chars() {
                    match c {
                        'a' | 'A' | 'l' | 'F' | 'h' | 'i' | 'n' | 'R' | 'S' | 't' | 'c' | 'r'
                        | '1' | 'd' | 'f' | 's' | 'p' | 'q' | 'u' | 'U' | 'v' | 'x' | 'b' | 'o' => {
                            match c {
                                'a' => o.all = true,
                                'A' => o.almost_all = true,
                                'l' => o.long = true,
                                'F' => o.classify = true,
                                'h' => o.human = true,
                                'i' => o.inode = true,
                                'n' => o.numeric = true,
                                'R' => o.recursive = true,
                                'S' => o.size_sort = true,
                                't' | 'c' => o.time_sort = true,
                                'r' => o.reverse = true,
                                '1' => o.one_per_line = true,
                                _ => {}
                            }
                        }
                        'w' => ok = false,
                        _ => ok = false,
                    }
                }
                let _ = ok;
            }
            _ => files.push(a.clone()),
        }
    }
    if files.is_empty() {
        files.push(".".to_string());
    }
    let mut status = ExitCode::SUCCESS;
    for f in &files {
        let entries = match list_dir(f, &o) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("ls: cannot access '{f}': {e}");
                status = ExitCode::from(1);
                continue;
            }
        };
        if files.len() > 1 {
            println!("{f}:");
        }
        if o.long {
            for e in &entries {
                println!("{}", format_long(e, o.human));
            }
        } else if o.one_per_line {
            for e in &entries {
                println!("{}", e.name);
            }
        } else {
            // simple column-ish: space separated
            let names: Vec<String> = entries
                .iter()
                .map(|e| {
                    if o.classify && e.is_dir {
                        format!("{}/", e.name)
                    } else {
                        e.name.clone()
                    }
                })
                .collect();
            println!("{}", names.join("  "));
        }
        if o.recursive {
            for e in &entries {
                if e.is_dir && !e.is_symlink {
                    println!("{}:", e.path);
                    if let Ok(sub) = list_dir(&e.path, &o) {
                        for se in &sub {
                            println!("  {}", se.name);
                        }
                    }
                }
            }
        }
    }
    status
}
