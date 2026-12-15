# SigmaOS-ls

`SigmaOS-ls` is a byte-faithful Rust port of the `ls(1)` directory
listing component: it lists file and directory contents with the same
formats, sorting, quoting, coloring, and diagnostics as the reference
implementation it is modeled on. `dir(1)` and `vdir(1)` are thin
variants built on the same engine.

## What it does

`ls [OPTION]... [FILE]...` writes a sorted (or directory-order) listing
to standard output.

Supported surface:

- **Formats** — one-per-line, multi-column (`-C`), across (`-x`),
  comma-separated (`-m`), long (`-l`/`-g`/`-o`/`-n`/`--author`), with
  `-1` suppression rules and `-w`/`COLUMNS`/winsize width resolution
  (`-w 0` = unbounded separator layout).
- **Sorting** — name (locale collation approximation for en_IN-style
  UTF-8 locales, byte order under C/POSIX), time, size, extension,
  version (`filevercmp`), width; `-r` reverse, `-f`/`-U` directory
  order, `-S`/`-t`/`-X`/`-v` shortcuts, `--sort=` argmatch with
  unique-prefix and synonym rules.
- **Long format** — mode string, links count, owner/group (or
  `--numeric-uid-gid`), size (`-h`/`--si`/`--block-size` via a faithful
  gnulib `human_readable` port incl. `H_B` suffixes), month/day/time or
  year, name, symlink arrows; `-T`/TABSIZE tab stops, `-Z`/`--context`
  SELinux column, `-D`/`--dired` `//DIRED//` offsets, `--full-time` and
  `--time-style` (`full-iso`/`long-iso`/`iso`/`locale`/`+FORMAT`,
  `posix-` prefix rules, TIME_STYLE env).
- **Quoting** — all ten `--quoting-style` values (literal, shell,
  shell-always, shell-escape, shell-escape-always, c, c-maybe, escape,
  locale, clocale), `-b`/`-N`/`-Q` shortcuts, QUOTING_STYLE env with
  invalid-value warning, control-char hiding (`-q`, `--zero`).
- **Classification/color** — `-F`/`-p`/`--indicator-style`,
  `--classify[=WHEN]`/`--color[=WHEN]`/`--hyperlink[=WHEN]` with
  always/yes/force, never/no/none, auto/tty/if-tty argmatch tables.
- **Dereference** — `-H`/`-L`/`--dereference*` modes with GNU's
  DEREF_UNDEFINED resolution; failed `-L` stats degrade to `l???`
  entries (error only in long format or for operands).
- **Filtering** — `-a`/`-A`/`-d`/`--hide`/`--ignore`/`-I`/`--hide-control-chars`,
  `-B`/`--ignore-backups`, `-R` recursion with loop detection,
  `--group-directories-first`.
- **Env** — LS_BLOCK_SIZE/BLOCK_SIZE (file-vs-total split),
  POSIXLY_CORRECT default block size, COLUMNS/TABSIZE warnings,
  TIME_STYLE, QUOTING_STYLE.
- **Diagnostics** — getopt_long emulation (prefix matching,
  ambiguity, `---` handling, optional args), argmatch invalid/
  ambiguous + `Valid arguments are:` lists, GNU exit codes
  (argmatch=1, usage/xstrtol=2), `Try '… --help'` rules, argv[0]
  verbatim program name.

## Fidelity contract

Observable behavior is verified byte-identical against GNU `ls`/`dir`/
`vdir` 9.4 across the option matrix, quoting corpus, collation edge
cases, block-size/human-readable outputs, env-var interactions, dired
offsets, and error paths.

## Build & test

```sh
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet
  connector and registry
