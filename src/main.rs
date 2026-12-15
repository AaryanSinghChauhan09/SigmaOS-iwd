#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-iwd — control the iwd wireless daemon via iwctl.
//!
//! Commands:
//!   station list
//!   station <name> scan
//!   station <name> networks
//!   station <name> connect <ssid>
//!   station <name> disconnect
//!   station <name> show

use std::process::ExitCode;

use iwd::IwdCtl;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-iwd: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-iwd <command>\n\
         \n\
         commands:\n\
         \x20 station list\n\
         \x20 station <name> scan\n\
         \x20 station <name> networks\n\
         \x20 station <name> connect <ssid>\n\
         \x20 station <name> disconnect\n\
         \x20 station <name> show";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    let ctl = IwdCtl::new();

    let Some(cmd) = args.first() else { usage() };
    match cmd.as_str() {
        "station" => {
            let Some(sub) = args.get(1) else { usage() };
            if sub == "list" {
                match ctl.stations() {
                    Ok(stations) => {
                        for s in &stations {
                            println!("{}", s.name);
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                }
            } else {
                let name = sub.as_str();
                match args.get(2).map(String::as_str) {
                    Some("scan") => match ctl.scan(name) {
                        Ok(()) => ExitCode::SUCCESS,
                        Err(e) => fail(e),
                    },
                    Some("networks") => match ctl.networks(name) {
                        Ok(nets) => {
                            for n in &nets {
                                if n.detail.is_empty() {
                                    println!("{}", n.ssid);
                                } else {
                                    println!("{}\t{}", n.detail, n.ssid);
                                }
                            }
                            ExitCode::SUCCESS
                        }
                        Err(e) => fail(e),
                    },
                    Some("connect") => {
                        let Some(ssid) = args.get(3) else { usage() };
                        match ctl.connect(name, ssid) {
                            Ok(()) => ExitCode::SUCCESS,
                            Err(e) => fail(e),
                        }
                    }
                    Some("disconnect") => match ctl.disconnect(name) {
                        Ok(()) => ExitCode::SUCCESS,
                        Err(e) => fail(e),
                    },
                    Some("show") => match ctl.show(name) {
                        Ok(text) => {
                            print!("{text}");
                            ExitCode::SUCCESS
                        }
                        Err(e) => fail(e),
                    },
                    _ => usage(),
                }
            }
        }
        _ => usage(),
    }
}
