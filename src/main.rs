#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli;
mod config;
mod convert;
mod fonts;
mod gui;
mod highlight;
mod pagenum;

pub const COPYRIGHT: &str = "Copyright Via-Software";

/// Raccroche le programme à la console qui l'a lancé (le programme est une application fenêtrée).
pub fn attach_parent_console() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS) != 0
    }
    #[cfg(not(windows))]
    {
        true
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match cli::parse(args) {
        Ok(m) => m,
        Err(e) => {
            attach_parent_console();
            eprintln!("md2print : {e}\nEssayez « md2print --help ».");
            std::process::exit(2);
        }
    };
    match mode {
        cli::Mode::Help => {
            attach_parent_console();
            println!("{}", cli::HELP);
        }
        cli::Mode::Version => {
            attach_parent_console();
            println!("md2print {}\n{COPYRIGHT}", env!("CARGO_PKG_VERSION"));
        }
        cli::Mode::Cli(a) => {
            attach_parent_console();
            std::process::exit(cli::run(a));
        }
        cli::Mode::Gui { files, screenshot } => {
            if let Err(e) = gui::run(files, screenshot) {
                attach_parent_console();
                eprintln!("md2print : {e}");
                std::process::exit(1);
            }
        }
    }
}
