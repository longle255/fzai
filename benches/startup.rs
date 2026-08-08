use std::process::Command;
use std::time::Instant;

use fzai::app::App;
use fzai::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn main() {
    let executable =
        std::env::var("CARGO_BIN_EXE_fzai").unwrap_or_else(|_| "target/release/fzai".into());
    let iterations = 20;
    let started = Instant::now();
    for _ in 0..iterations {
        let status = Command::new(&executable)
            .arg("protocol")
            .status()
            .expect("run fzai protocol");
        assert!(status.success());
    }
    let average = started.elapsed() / iterations;
    println!("average cold start: {average:?}");

    let started = Instant::now();
    for _ in 0..1_000 {
        let backend = TestBackend::new(80, 12);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        terminal
            .draw(|frame| ui::render(frame, &App::default()))
            .expect("render first frame");
    }
    println!("average first frame: {:?}", started.elapsed() / 1_000);
}
