use clap::Parser;

#[derive(Parser)]
#[command(name = "dx-test", about = "Test CLI")]
struct Cli {
    #[arg(long)]
    test: bool,
}

fn main() {
    let cli = Cli::parse();
    println!("Test CLI works! test = {}", cli.test);
}
