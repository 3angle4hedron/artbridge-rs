//! CLI twin of the Rattle `craft-bridge-policy` binary: identical commands, output and exit codes.

mod policy;

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: craft-bridge-policy <auth-shape VALUE|candidates SHAPE|needs-token SHAPE FORCED|classify-error MESSAGE|is-auth-error MESSAGE|is-unknown-method MESSAGE|challenge-message LABEL ROLE CLIENT SERVER|clean-token RAW|run-api API|run-api-fallback API CLASS|looks-like-base64 TEXT|version-from-filename NAME FILE|selftest>\n";

fn print_usage(out: &mut io::Stdout) -> io::Result<()> {
    out.write_all(USAGE.as_bytes())?;
    out.flush()
}

fn write_line(out: &mut io::Stdout, text: &str) -> io::Result<()> {
    out.write_all(text.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

fn args_ascii(args: &[String], start: usize) -> bool {
    args[start..].iter().all(|a| a.is_ascii())
}

fn join_from(args: &[String], start: usize) -> String {
    args[start..].join(" ")
}

fn print_err(out: &mut io::Stdout, msg: &str) -> io::Result<()> {
    let line = format!("ERR {msg}");
    write_line(out, &line)
}

fn main() -> io::Result<ExitCode> {
    let args: Vec<String> = env::args().collect();
    let mut out = io::stdout();
    if args.len() < 2 {
        print_usage(&mut out)?;
        return Ok(ExitCode::from(2));
    }
    if !args_ascii(&args, 1) {
        write_line(&mut out, "ERR non_ascii")?;
        return Ok(ExitCode::from(2));
    }
    let cmd = args[1].as_str();
    if cmd == "auth-shape" {
        if args.len() != 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        match policy::auth_shape(&args[2]) {
            Ok(v) => {
                write_line(&mut out, &v)?;
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                print_err(&mut out, &e)?;
                Ok(ExitCode::from(2))
            }
        }
    } else if cmd == "candidates" {
        if args.len() != 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        match policy::candidates(&args[2]) {
            Ok(v) => {
                write_line(&mut out, &v)?;
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                print_err(&mut out, &e)?;
                Ok(ExitCode::from(2))
            }
        }
    } else if cmd == "needs-token" {
        if args.len() != 4 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        match policy::needs_token(&args[2], &args[3]) {
            Ok(true) => {
                write_line(&mut out, "1")?;
                Ok(ExitCode::SUCCESS)
            }
            Ok(false) => {
                write_line(&mut out, "0")?;
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                print_err(&mut out, &e)?;
                Ok(ExitCode::from(2))
            }
        }
    } else if cmd == "classify-error" {
        if args.len() < 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        let msg = join_from(&args, 2);
        let v = policy::classify_error(&msg);
        write_line(&mut out, &v)?;
        Ok(ExitCode::SUCCESS)
    } else if cmd == "is-auth-error" {
        if args.len() < 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        let msg = join_from(&args, 2);
        let v = if policy::is_auth_error(&msg) { "1" } else { "0" };
        write_line(&mut out, v)?;
        Ok(ExitCode::SUCCESS)
    } else if cmd == "is-unknown-method" {
        if args.len() < 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        let msg = join_from(&args, 2);
        let v = if policy::is_unknown_method(&msg) { "1" } else { "0" };
        write_line(&mut out, v)?;
        Ok(ExitCode::SUCCESS)
    } else if cmd == "challenge-message" {
        if args.len() != 6 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        let v = policy::challenge_message(&args[2], &args[3], &args[4], &args[5]);
        write_line(&mut out, &v)?;
        Ok(ExitCode::SUCCESS)
    } else if cmd == "clean-token" {
        if args.len() < 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        let raw = join_from(&args, 2);
        let v = policy::clean_token(&raw);
        write_line(&mut out, &v)?;
        Ok(ExitCode::SUCCESS)
    } else if cmd == "run-api" {
        if args.len() != 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        match policy::run_api(&args[2]) {
            Ok(v) => {
                write_line(&mut out, &v)?;
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                print_err(&mut out, &e)?;
                Ok(ExitCode::from(2))
            }
        }
    } else if cmd == "run-api-fallback" {
        if args.len() != 4 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        match policy::run_api_fallback(&args[2], &args[3]) {
            Ok(v) => {
                write_line(&mut out, &v)?;
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                print_err(&mut out, &e)?;
                Ok(ExitCode::from(2))
            }
        }
    } else if cmd == "looks-like-base64" {
        if args.len() < 3 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        let text = join_from(&args, 2);
        let v = if policy::looks_like_base64(&text) { "1" } else { "0" };
        write_line(&mut out, v)?;
        Ok(ExitCode::SUCCESS)
    } else if cmd == "version-from-filename" {
        if args.len() != 4 {
            print_usage(&mut out)?;
            return Ok(ExitCode::from(2));
        }
        match policy::version_from_filename(&args[2], &args[3]) {
            Some(v) => {
                write_line(&mut out, &v)?;
                Ok(ExitCode::SUCCESS)
            }
            None => {
                write_line(&mut out, "-")?;
                Ok(ExitCode::SUCCESS)
            }
        }
    } else if cmd == "selftest" {
        let checks = policy::selftest();
        let mut passed = 0;
        let mut failed = 0;
        for (name, ok) in checks.iter() {
            if *ok {
                let line = format!("PASS {name}");
                write_line(&mut out, &line)?;
                passed += 1;
            } else {
                let line = format!("FAIL {name}");
                write_line(&mut out, &line)?;
                failed += 1;
            }
        }
        let summary =
            format!("vectors: {passed} passed, {failed} failed, {} total", passed + failed);
        write_line(&mut out, &summary)?;
        if failed == 0 {
            Ok(ExitCode::SUCCESS)
        } else {
            Ok(ExitCode::from(1))
        }
    } else {
        print_usage(&mut out)?;
        Ok(ExitCode::from(2))
    }
}
