use crate::build_info::BuildInfo;
use crate::sarif;
use std::env;

/// Returns Some(exit_code) if version argument handled and program should exit, else None
pub fn handle_version_args(args: &[String]) -> Option<i32> {
    // Words after "--" are for the program that dx runs, not for dx.
    let mut iter = args.iter().take_while(|arg| *arg != "--");

    while let Some(arg) = iter.next() {
        if arg == "--version" {
            // Lookahead for --json
            let json = if let Some(next_arg) = iter.next() {
                next_arg == "--json"
            } else {
                false
            };

            let build_info = BuildInfo::current();
            let exit_code = if json {
                match build_info.print_json() {
                    Ok(_) => 0,
                    Err(_) => 1,
                }
            } else {
                build_info.print_human();
                0
            };
            return Some(exit_code);
        }
        if arg.starts_with("--version=") {
            let val = arg.trim_start_matches("--version=");
            if val == "json" {
                let build_info = BuildInfo::current();
                let exit_code = match build_info.print_json() {
                    Ok(_) => 0,
                    Err(_) => 1,
                };
                return Some(exit_code);
            }
        }
    }
    None
}
