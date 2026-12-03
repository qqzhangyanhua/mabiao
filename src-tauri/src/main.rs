#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let env = mabiao_lib::cli::Env::live();
    let mut io = mabiao_lib::cli::Io::stdio();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match mabiao_lib::cli::dispatch(args.clone(), &mut io, &env) {
        mabiao_lib::cli::Outcome::LaunchGui => {
            mabiao_lib::shell::arm_startup(&args);
            mabiao_lib::run();
        }
        mabiao_lib::cli::Outcome::Exit(0) => {}
        mabiao_lib::cli::Outcome::Exit(code) => std::process::exit(code),
    }
}
