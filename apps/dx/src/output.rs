use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warn,
    Error,
    Info,
}

impl std::fmt::Display for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Level::Ok => write!(f, "OK"),
            Level::Warn => write!(f, "WARN"),
            Level::Error => write!(f, "ERROR"),
            Level::Info => write!(f, "INFO"),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Line<'a> {
    pub level: Level,
    pub source: &'a str,
    pub message: &'a str, // path or text
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
    pub total: usize,
}

impl Summary {
    pub fn new() -> Self {
        Self {
            errors: 0,
            warnings: 0,
            info: 0,
            total: 0,
        }
    }

    pub fn add_line(&mut self, line: &Line) {
        match line.level {
            Level::Error => self.errors += 1,
            Level::Warn => self.warnings += 1,
            Level::Info => self.info += 1,
            Level::Ok => {}
        }
        self.total += 1;
    }
}

#[derive(Clone, Copy)]
pub struct Style {
    pub color: bool,
}

impl Style {
    pub fn from_env(no_color_flag: bool) -> Self {
        let env_no_color = std::env::var_os("NO_COLOR").is_some();
        Self {
            color: !(no_color_flag || env_no_color),
        }
    }

    fn paint<'a>(&self, s: &'a str, level: Level) -> Cow<'a, str> {
        if !self.color {
            return s.into();
        }
        match level {
            Level::Ok => format!("\x1b[32m{}\x1b[0m", s).into(), // green
            Level::Warn => format!("\x1b[33m{}\x1b[0m", s).into(), // yellow
            Level::Error => format!("\x1b[31m{}\x1b[0m", s).into(), // red
            Level::Info => format!("\x1b[34m{}\x1b[0m", s).into(), // blue
        }
    }
}

pub struct Human {
    pub style: Style,
    pub quiet: bool,
}

impl Human {
    pub fn new(style: Style, quiet: bool) -> Self {
        Self { style, quiet }
    }

    pub fn header(&self, title: &str) {
        if self.quiet {
            return;
        }
        println!("{}", title);
    }

    pub fn block_title(&self, title: &str) {
        if self.quiet {
            return;
        }
        println!("{}", title);
    }

    pub fn line(&self, l: &Line) {
        if self.quiet && !matches!(l.level, Level::Error) {
            return;
        }
        let level_str = l.level.to_string();
        let tag = self.style.paint(&level_str, l.level);
        println!("{:<5} [{:<10}]  {}", tag, l.source, l.message);
    }

    pub fn summary(&self, s: &Summary) {
        if self.quiet && s.errors == 0 {
            return;
        }
        println!();
        println!("=== Summary ===");
        let errors_str = s.errors.to_string();
        let warnings_str = s.warnings.to_string();
        let info_str = s.info.to_string();
        println!("Errors:   {}", self.style.paint(&errors_str, Level::Error));
        println!("Warnings: {}", self.style.paint(&warnings_str, Level::Warn));
        println!("Info:     {}", self.style.paint(&info_str, Level::Info));
        println!("Total:    {}", s.total);
    }

    pub fn rule(&self, rule_id: &str, msg: &str) {
        if self.quiet {
            return;
        }
        println!();
        println!("dx: [{}] {}", rule_id, msg);
    }

    /// Print diagnostic summary for build failures
    pub fn diagnostic_summary(&self, errors: usize, warnings: usize, info: usize) {
        if self.quiet && errors == 0 && warnings == 0 {
            return;
        }
        println!();
        println!("Build failed due to diagnostics");
        let errors_str = errors.to_string();
        let warnings_str = warnings.to_string();
        let info_str = info.to_string();
        print!("ERRORS: {}  ", self.style.paint(&errors_str, Level::Error));
        print!(
            "WARNINGS: {}  ",
            self.style.paint(&warnings_str, Level::Warn)
        );
        println!("INFO: {}", self.style.paint(&info_str, Level::Info));

        if warnings > 0 || info > 0 {
            println!(
                "hint: re-run with --allow-warn to permit warnings, or --no-deny to disable gating"
            );
        }
    }
}

pub fn print_json<T: serde::Serialize>(value: &T) -> io::Result<()> {
    let mut out = io::stdout();
    serde_json::to_writer_pretty(&mut out, value)?;
    out.write_all(b"\n")
}

/// Standard output flags for all dx commands
#[derive(clap::Args, Debug)]
pub struct OutputFlags {
    /// Output in JSON format
    #[arg(long)]
    pub json: bool,

    /// Suppress human-readable output unless there are errors
    #[arg(long)]
    pub quiet: bool,

    /// Disable color output
    #[arg(long, help = "Disable color output")]
    pub no_color: bool,
}

impl OutputFlags {
    pub fn style(&self) -> Style {
        Style::from_env(self.no_color)
    }

    pub fn human(&self) -> Human {
        Human::new(self.style(), self.quiet)
    }
}

/// JSON output structure for check commands
#[derive(Debug, Serialize, Deserialize)]
pub struct CheckReport<'a> {
    pub scope: &'a str,
    pub audit: &'a str,
    pub entries: Vec<Line<'a>>,
    pub summary: Summary,
    #[serde(rename = "ruleId")]
    pub rule_id: &'a str,
}

/// JSON output structure for build diagnostic reports
#[derive(Debug, Serialize, Deserialize)]
pub struct BuildDiagnosticReport {
    pub scope: String,
    pub backend: String,
    pub diagnostics: Vec<Diagnostic>,
    pub summary: DiagnosticSummary,
    #[serde(rename = "ruleId")]
    pub rule_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Level,
    pub code: Option<String>,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiagnosticSummary {
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
    pub total: usize,
}

impl DiagnosticSummary {
    pub fn new() -> Self {
        Self {
            errors: 0,
            warnings: 0,
            info: 0,
            total: 0,
        }
    }

    pub fn add_diagnostic(&mut self, diag: &Diagnostic) {
        match diag.severity {
            Level::Error => self.errors += 1,
            Level::Warn => self.warnings += 1,
            Level::Info => self.info += 1,
            Level::Ok => {}
        }
        self.total += 1;
    }
}
