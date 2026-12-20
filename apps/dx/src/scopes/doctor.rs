use crate::errors::Result;
use clap::Args;
use std::io::IsTerminal;

#[derive(Args, Debug)]
pub struct DoctorCmd {
    /// Run flake diagnostics
    #[arg(long)]
    pub flakes: bool,

    /// Show verbose output
    #[arg(long)]
    pub verbose: bool,
}

#[derive(Args, Debug)]
pub struct ShellRouting {
    /// Show additional details (gates, environment)
    #[arg(long)]
    pub verbose: bool,
}

#[derive(Args, Debug)]
pub struct PodRouting {
    /// Show additional details (gates, environment)
    #[arg(long)]
    pub verbose: bool,
}

impl ShellRouting {
    pub fn exec(self) -> Result<()> {
        let in_devshell = crate::envctl::detect_devshell();
        let interactive = std::io::stdout().is_terminal();
        let allow_nested = std::env::var("DX_ALLOW_NESTED")
            .map(|v| v == "1")
            .unwrap_or(false);
        let autoswitch_disabled = std::env::var("DX_DISABLE_AUTOSWITCH")
            .map(|v| v == "1")
            .unwrap_or(false);

        // Determine routing action
        let action = if !in_devshell {
            "enter(shell=.#pure, mode=pure)"
        } else if interactive {
            if allow_nested {
                "run-in-place(nested=allowed)"
            } else if autoswitch_disabled {
                "run-in-place(autoswitch=disabled)"
            } else {
                "switch(shell=.#pure, mode=pure)"
            }
        } else {
            "run-in-place"
        };

        if self.verbose {
            println!("dx: Shell routing: {}", action);
            println!("    devshell={}", in_devshell);
            println!("    interactive={}", interactive);
            println!("    allow_nested={}", allow_nested);
            println!("    autoswitch_disabled={}", autoswitch_disabled);
        } else {
            println!("{}", action);
        }

        Ok(())
    }
}

impl PodRouting {
    pub fn exec(self) -> Result<()> {
        let in_pod = std::env::var("DX_POD_ACTIVE").is_ok();
        let interactive = std::io::stdout().is_terminal();
        let allow_nested = std::env::var("DX_ALLOW_NESTED")
            .map(|v| v == "1")
            .unwrap_or(false);
        let autoswitch_disabled = std::env::var("DX_DISABLE_AUTOSWITCH")
            .map(|v| v == "1")
            .unwrap_or(false);

        // Determine routing action
        let action = if !in_pod {
            "enter(pod=.#pure, backend=auto)"
        } else if interactive {
            if allow_nested {
                "run-in-place(nested=allowed)"
            } else if autoswitch_disabled {
                "run-in-place(autoswitch=disabled)"
            } else {
                "switch(pod=.#pure, backend=auto)"
            }
        } else {
            "run-in-place"
        };

        if self.verbose {
            println!("dx: Pod routing: {}", action);
            println!("    pod={}", in_pod);
            println!("    interactive={}", interactive);
            println!("    allow_nested={}", allow_nested);
            println!("    autoswitch_disabled={}", autoswitch_disabled);
        } else {
            println!("{}", action);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_shell_routing_outside_no_gates() {
        env::remove_var("DX_DEV_SHELL_ACTIVE");
        env::remove_var("DX_ALLOW_NESTED");
        env::remove_var("DX_DISABLE_AUTOSWITCH");

        let routing = ShellRouting { verbose: false };
        let result = routing.exec();
        assert!(result.is_ok());
        // Note: Can't test exact output since we can't control isatty()
    }

    #[test]
    fn test_shell_routing_inside_with_gates() {
        env::set_var("DX_DEV_SHELL_ACTIVE", "1");
        env::set_var("DX_ALLOW_NESTED", "1");
        env::remove_var("DX_DISABLE_AUTOSWITCH");

        let routing = ShellRouting { verbose: false };
        let result = routing.exec();
        assert!(result.is_ok());
    }

    #[test]
    fn test_pod_routing_outside_no_gates() {
        env::remove_var("DX_POD_ACTIVE");
        env::remove_var("DX_ALLOW_NESTED");
        env::remove_var("DX_DISABLE_AUTOSWITCH");

        let routing = PodRouting { verbose: false };
        let result = routing.exec();
        assert!(result.is_ok());
    }

    #[test]
    fn test_pod_routing_inside_with_gates() {
        env::set_var("DX_POD_ACTIVE", "1");
        env::set_var("DX_ALLOW_NESTED", "1");
        env::remove_var("DX_DISABLE_AUTOSWITCH");

        let routing = PodRouting { verbose: false };
        let result = routing.exec();
        assert!(result.is_ok());
    }
}
