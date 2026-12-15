#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-agetty — spawn login sessions on ttys with respawn.
//!
//! usage: sigmaos-agetty [options] <tty> [baud]
//!   -n, --autologin USER   autologin as USER (login -f)
//!   --login-program PATH  login binary (default /bin/login)
//!   --issue FILE          issue banner (default /etc/issue)
//!   --noclear             don't clear screen
//!   --norespawn           don't respawn after login exits
//!   --login-arg ARG       extra arg forwarded to login (repeatable)

use std::path::PathBuf;
use std::process::ExitCode;

use agetty::{Getty, GettyConfig};

const USAGE: &str = "usage: sigmaos-agetty [options] <tty> [baud]\n\
         \n\
         options:\n\
         \x20 -n, --autologin USER    autologin as USER\n\
         \x20 --login-program PATH    login binary (default /bin/login)\n\
         \x20 --issue FILE            issue banner (default /etc/issue)\n\
         \x20 --noclear               don't clear screen\n\
         \x20 --norespawn             don't respawn after login exits\n\
         \x20 --login-arg ARG         extra arg forwarded to login";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let mut cfg = GettyConfig::default();
    let mut positional: Vec<String> = Vec::new();
    let mut it = std::env::args().skip(1).peekable();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => help(),
            "-n" | "--autologin" => {
                cfg.autologin = it.next();
                if cfg.autologin.is_none() {
                    eprintln!("sigmaos-agetty: --autologin requires a user");
                    return ExitCode::FAILURE;
                }
            }
            "--login-program" => match it.next() {
                Some(p) => cfg.login_program = PathBuf::from(p),
                None => return fail_arg("--login-program requires a path"),
            },
            "--issue" => match it.next() {
                Some(p) => cfg.issue = Some(PathBuf::from(p)),
                None => return fail_arg("--issue requires a path"),
            },
            "--noclear" => cfg.noclear = true,
            "--norespawn" => cfg.respawn = false,
            "--login-arg" => match it.next() {
                Some(v) => cfg.login_args.push(v),
                None => return fail_arg("--login-arg requires a value"),
            },
            _ if a.starts_with('-') => {
                eprintln!("sigmaos-agetty: unknown option {a}");
                return ExitCode::FAILURE;
            }
            _ => positional.push(a),
        }
    }
    let Some(tty) = positional.first() else {
        usage()
    };
    cfg.tty = tty.clone();
    if let Some(baud) = positional.get(1) {
        match baud.parse::<u32>() {
            Ok(b) => cfg.baud = Some(b),
            Err(_) => {
                eprintln!("sigmaos-agetty: invalid baud {baud}");
                return ExitCode::FAILURE;
            }
        }
    }

    match Getty::new(cfg) {
        Ok(mut g) => match g.run() {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("sigmaos-agetty: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("sigmaos-agetty: {e}");
            ExitCode::FAILURE
        }
    }
}

fn fail_arg(msg: &str) -> ExitCode {
    eprintln!("sigmaos-agetty: {msg}");
    ExitCode::FAILURE
}
