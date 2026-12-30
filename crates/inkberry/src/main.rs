use std::process::ExitCode;

fn main() -> ExitCode {
    // `args` would panic on a file name that is not UTF-8.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    inkberry::cli::run(&args)
}
