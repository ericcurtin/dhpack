//! Terminal output helpers.

use console::style;
use indicatif::{ProgressBar, ProgressStyle};

pub fn step(msg: &str) {
    eprintln!("{} {}", style("==>").bold().green(), style(msg).bold());
}

pub fn info(msg: &str) {
    eprintln!("{} {}", style("-->").cyan(), msg);
}

pub fn warn(msg: &str) {
    eprintln!("{} {}", style("Warning").bold().yellow(), msg);
}

pub fn error(msg: &str) {
    eprintln!("{} {}", style("Error").bold().red(), msg);
}

pub fn success(msg: &str) {
    eprintln!("{} {}", style("✓").bold().green(), msg);
}

pub fn progress_bar(len: u64, msg: &str) -> ProgressBar {
    let pb = ProgressBar::new(len);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta}) {msg}")
            .unwrap()
            .progress_chars("#>-"),
    );
    pb.set_message(msg.to_owned());
    pb
}

pub fn spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner()
            .template("{spinner:.green} {msg}")
            .unwrap(),
    );
    pb.set_message(msg.to_owned());
    pb.enable_steady_tick(std::time::Duration::from_millis(100));
    pb
}
