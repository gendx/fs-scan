mod log;
mod scan;
#[cfg(feature = "tui")]
mod tui;
mod util;

use crate::log::{error, info};
#[cfg(feature = "clap")]
use clap::{Parser, Subcommand};
use scan::{DiffOptions, ResultStr, Scan};
#[cfg(not(feature = "clap"))]
use std::env;
use std::fmt::Debug;
#[cfg(feature = "serde")]
use std::fs::File;
#[cfg(feature = "serde")]
use std::io::{self, BufWriter, Read};
#[cfg(feature = "tui")]
use tui::App;

/// Program to recursively compare directories.
#[cfg(feature = "clap")]
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

// TODO: simpler flag handling once supported in Clap:
// - https://github.com/clap-rs/clap/issues/815
// - https://jwodder.github.io/kbits/posts/clap-bool-negate/
#[cfg(feature = "clap")]
#[derive(Subcommand)]
enum Command {
    /// Scan and compare the following directories.
    Compare {
        /// Directories to scan.
        directory: Vec<String>,
        /// Compare modification times.
        #[arg(short, long, default_value_t = true, overrides_with = "_no_modified")]
        modified: bool,
        /// Compare access times.
        #[arg(short, long, default_value_t = false, overrides_with = "_no_accessed")]
        accessed: bool,
        /// Compare creation times.
        #[arg(short, long, default_value_t = true, overrides_with = "_no_created")]
        created: bool,
        /// Compare lengths.
        #[arg(short, long, default_value_t = true, overrides_with = "_no_lengths")]
        lengths: bool,
        /// Don't compare modification times.
        #[arg(long = "no-modified", overrides_with = "modified")]
        _no_modified: bool,
        /// Don't compare modification times.
        #[arg(long = "no-accessed", overrides_with = "accessed")]
        _no_accessed: bool,
        /// Don't compare modification times.
        #[arg(long = "no-created", overrides_with = "created")]
        _no_created: bool,
        /// Don't compare lengths.
        #[arg(long = "no-lengths", overrides_with = "lengths")]
        _no_lengths: bool,
    },
    /// Scan a directory and output a report.
    #[cfg(feature = "serde")]
    Scan {
        /// Directory to scan.
        directory: String,
        /// Output file for the report.
        output: String,
    },
    /// Compare the following reports.
    #[cfg(feature = "serde")]
    CompareScans {
        /// Report files to compare.
        reports: Vec<String>,
        /// Compare modification times.
        #[arg(short, long, default_value_t = true, overrides_with = "_no_modified")]
        modified: bool,
        /// Compare access times.
        #[arg(short, long, default_value_t = false, overrides_with = "_no_accessed")]
        accessed: bool,
        /// Compare creation times.
        #[arg(short, long, default_value_t = true, overrides_with = "_no_created")]
        created: bool,
        /// Compare lengths.
        #[arg(short, long, default_value_t = true, overrides_with = "_no_lengths")]
        lengths: bool,
        /// Don't compare modification times.
        #[arg(long = "no-modified", overrides_with = "modified")]
        _no_modified: bool,
        /// Don't compare modification times.
        #[arg(long = "no-accessed", overrides_with = "accessed")]
        _no_accessed: bool,
        /// Don't compare modification times.
        #[arg(long = "no-created", overrides_with = "created")]
        _no_created: bool,
        /// Don't compare lengths.
        #[arg(long = "no-lengths", overrides_with = "lengths")]
        _no_lengths: bool,
    },
    /// Display a report in a TUI.
    #[cfg(feature = "tui")]
    Tui {
        /// Report file to display.
        report: String,
    },
}

fn main() {
    #[cfg(feature = "log")]
    env_logger::init();
    cli();
}

#[cfg(feature = "clap")]
fn cli() {
    let cli = Cli::parse();
    match cli.command {
        Command::Compare {
            directory,
            modified,
            accessed,
            created,
            lengths,
            _no_modified,
            _no_accessed,
            _no_created,
            _no_lengths,
        } => {
            let options = DiffOptions {
                modified: modified && !_no_modified,
                accessed: accessed && !_no_accessed,
                created: created && !_no_created,
                lengths: lengths && !_no_lengths,
            };
            info!("Diff options: {options:?}");
            let mut reference = None;
            for d in &directory {
                let scan = scan::scan(d.as_ref());
                diff(d, &mut reference, scan, &options);
            }
        }
        #[cfg(feature = "serde")]
        Command::Scan { directory, output } => {
            let scan = scan::scan(directory.as_ref());
            serialize_report(scan, &output);
        }
        #[cfg(feature = "serde")]
        Command::CompareScans {
            reports,
            modified,
            accessed,
            created,
            lengths,
            _no_modified,
            _no_accessed,
            _no_created,
            _no_lengths,
        } => {
            let options = DiffOptions {
                modified: modified && !_no_modified,
                accessed: accessed && !_no_accessed,
                created: created && !_no_created,
                lengths: lengths && !_no_lengths,
            };
            info!("Diff options: {options:?}");
            let mut reference = None;
            for r in &reports {
                diff_report(r, &mut reference, &options);
            }
        }
        #[cfg(feature = "tui")]
        Command::Tui { report } => {
            let scan = match load_report(&report) {
                Ok(scan) => scan,
                Err(e) => {
                    error!("failed to load report {report:?}: {e:?}");
                    return;
                }
            };
            match App::run(&scan.expand().0) {
                Ok(()) => (),
                Err(e) => error!("tui failed: {e:?}"),
            }
        }
    }
}

#[cfg(not(feature = "clap"))]
fn cli() {
    let mut args = env::args().skip(1);
    let command = match args.next() {
        Some(x) => x,
        None => {
            error!("no command provided");
            return;
        }
    };

    match command.as_str() {
        "compare" => {
            let mut frozen = false;
            let mut options = DiffOptions {
                modified: true,
                accessed: false,
                created: true,
                lengths: true,
            };
            let mut reference = None;
            for d in args {
                match d.as_str() {
                    "--" if !frozen => frozen = true,
                    "--modified" if !frozen => options.modified = true,
                    "--accessed" if !frozen => options.accessed = true,
                    "--created" if !frozen => options.created = true,
                    "--lengths" if !frozen => options.lengths = true,
                    "--no-modified" if !frozen => options.modified = false,
                    "--no-accessed" if !frozen => options.accessed = false,
                    "--no-created" if !frozen => options.created = false,
                    "--no-lengths" if !frozen => options.lengths = false,
                    _ => {
                        if reference.is_some() {
                            info!("Diff options: {options:?}");
                        }
                        let scan = scan::scan(d.as_ref());
                        diff(d, &mut reference, scan, &options);
                    }
                }
            }
        }
        #[cfg(feature = "serde")]
        "scan" => {
            let Some(directory) = args.next() else {
                error!("missing directory argument");
                return;
            };
            let Some(output) = args.next() else {
                error!("missing output argument");
                return;
            };
            let None = args.next() else {
                error!("too many arguments");
                return;
            };

            let scan = scan::scan(directory.as_ref());
            serialize_report(scan, &output);
        }
        #[cfg(feature = "serde")]
        "compare-scans" => {
            let mut frozen = false;
            let mut options = DiffOptions {
                modified: true,
                accessed: false,
                created: true,
                lengths: true,
            };
            let mut reference = None;
            for r in args {
                match r.as_str() {
                    "--" if !frozen => frozen = true,
                    "--modified" if !frozen => options.modified = true,
                    "--accessed" if !frozen => options.accessed = true,
                    "--created" if !frozen => options.created = true,
                    "--lengths" if !frozen => options.lengths = true,
                    "--no-modified" if !frozen => options.modified = false,
                    "--no-accessed" if !frozen => options.accessed = false,
                    "--no-created" if !frozen => options.created = false,
                    "--no-lengths" if !frozen => options.lengths = false,
                    _ => {
                        if reference.is_some() {
                            info!("Diff options: {options:?}");
                        }
                        diff_report(&r, &mut reference, &options);
                    }
                }
            }
        }
        #[cfg(feature = "tui")]
        "tui" => {
            let Some(report) = args.next() else {
                error!("missing report argument");
                return;
            };
            let None = args.next() else {
                error!("too many arguments");
                return;
            };

            let scan = match load_report(&report) {
                Ok(scan) => scan,
                Err(e) => {
                    error!("failed to load report {report:?}: {e:?}");
                    return;
                }
            };
            match App::run(&scan.expand().0) {
                Ok(()) => (),
                Err(e) => error!("tui failed: {e:?}"),
            }
        }
        _ => error!("unknown command: {command:?}"),
    }
}

#[cfg(feature = "serde")]
fn serialize_report(scan: ResultStr<(u64, u64, Scan)>, path: &str) {
    let scan = match scan {
        Ok(scan) => scan,
        Err(e) => {
            error!("scan failed: {e:?}");
            return;
        }
    };

    let f = match File::create_new(path) {
        Ok(f) => f,
        Err(e) => {
            error!("failed to open report file {path:?}, writing to stdout instead: {e:?}");
            println!("scan = {scan:?}");
            return;
        }
    };
    let f = BufWriter::new(f);

    match postcard::to_io(&scan.2, f) {
        Ok(_) => (),
        Err(e) => {
            error!("failed to serialize report file {path:?}, writing to stdout instead: {e:?}");
            println!("scan = {scan:?}");
        }
    }
}

#[cfg(feature = "serde")]
fn load_report(path: &str) -> io::Result<Scan> {
    let mut f = File::open(path)?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes)?;
    postcard::from_bytes(&bytes).map_err(io::Error::other)
}

fn diff(
    directory: impl Debug,
    reference: &mut Option<Scan>,
    scan: ResultStr<(u64, u64, Scan)>,
    options: &DiffOptions,
) {
    match (&reference, scan) {
        (None, Ok((_, _, scan))) => *reference = Some(scan),
        (Some(r), Ok((_, _, scan))) => {
            let diff = r.diff(&scan, options);
            println!("Diff: {diff:#?}");
        }
        (_, Err(e)) => error!("failed to scan directory {directory:?}: {e:?}"),
    }
}

#[cfg(feature = "serde")]
fn diff_report(report: &str, reference: &mut Option<Scan>, options: &DiffOptions) {
    let scan = load_report(report);
    match (&reference, scan) {
        (None, Ok(scan)) => *reference = Some(scan),
        (Some(r), Ok(scan)) => {
            let diff = r.diff(&scan, options);
            println!("Diff: {diff:#?}");
        }
        (_, Err(e)) => error!("failed to load report {report:?}: {e:?}"),
    }
}
