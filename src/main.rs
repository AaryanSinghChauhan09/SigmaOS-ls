#![forbid(unsafe_code)]
use sigmaos_ls::{parse_args, run};
use std::env;
use std::process::ExitCode;

const USAGE: &str = "Usage: ls [OPTION]... [FILE]...\n\nList information about the FILEs (the current directory by default).\nSort entries alphabetically if none of -cftuvSAX or --sort is specified.\n\n  -a, --all                  do not ignore entries starting with .\n  -A, --almost-all           do not list implied . and ..\n  -b                       like --escape, but do not quote nongraphic chars\n  -c                       sort by time, newest first\n  -d, --directory            list directories themselves, not their contents\n  -f                       do not sort, enable -aU, disable -lst\n  -F, --classify             append indicator (one of */=@|) to entries\n  -h, --human-readable       with -l and -s, print sizes like 1K 234M 2G\n  -i                       like -l, but do not list owner\n  -l                       use a long listing format\n  -n, --numeric-uid-gid     like -l, but list numeric user and group IDs\n  -o                       like -l, but do not list group information\n  -p, --indicator-style=slash  append / indicator to directories\n  -q, --hide-control-chars  print ? instead of nongraphic characters\n  -s, --size                 print allocated blocks\n  -S, --sort=size           sort by file size, largest first\n  -t, --sort=time           sort by time, newest first\n  -u                       with -lt: sort by and show access time;\n                            with -l: show access time and sort by name\n  -U, --sort=none           do not sort; list entries in directory order\n  -v                       natural sort of (version) numbers within text\n  -w, --width=COLS          set output width to COLS\n  -x                       list entries by columns\n  -1                       list one file per line\n  -R, --recursive           list subdirectories recursively\n      --color=WHEN         colorize the output; WHEN can be 'always'\n                            (default if omitted), 'auto', or 'never'\n      --help        display this help and exit\n      --version     output version information and exit";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--version") {
        println!("ls (SigmaOS) 0.1.0");
        return ExitCode::SUCCESS;
    }
    let (opts, files) = match parse_args(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ls: {e}");
            eprintln!("Try 'ls --help' for more information.");
            return ExitCode::from(2);
        }
    };
    let (out, err, code) = run(&files, &opts);
    eprint!("{err}");
    print!("{out}");
    ExitCode::from(code as u8)
}
