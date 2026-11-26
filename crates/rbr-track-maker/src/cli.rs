//! Command dispatch of the `rbr-track-maker` executable.

pub fn main_entry(args: impl IntoIterator<Item = String>) {
    if let Err(error) = run(args) {
        eprintln!("rbr-track-maker: {error}");
        std::process::exit(1);
    }
}

pub fn run(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let _ = args.into_iter();
    Err("no commands yet".into())
}
