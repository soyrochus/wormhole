use clap::Parser;
use std::{
    io::{self, Write},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use wormhole_rs::{Aborted, Decision, Interaction, Options, Question, translate};

#[cfg(feature = "desktop")]
mod desktop;

struct Console {
    stop: Arc<AtomicBool>,
    verbose: bool,
}
impl Interaction for Console {
    fn info(&self, msg: &str) {
        if self.verbose {
            eprintln!("{msg}")
        }
    }
    fn warn(&self, msg: &str) {
        eprintln!("{msg}")
    }
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    fn decide(&self, question: Question, message: &str) -> Decision {
        let retry = question == Question::RepeatedErrors;
        loop {
            eprint!(
                "{message} ({}) ",
                if retry {
                    "continue/retry/abort"
                } else {
                    "continue/abort"
                }
            );
            let _ = io::stderr().flush();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut answer = String::new();
                if io::stdin().read_line(&mut answer).unwrap_or(0) > 0 {
                    let _ = tx.send(answer);
                }
            });
            let answer = loop {
                if self.cancelled() {
                    return Decision::Abort;
                }
                match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                    Ok(s) => break s,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Decision::Abort,
                    _ => {}
                }
            };
            match answer.trim().to_ascii_lowercase().as_str() {
                "a" | "abort" => return Decision::Abort,
                "r" | "retry" if retry => return Decision::Retry,
                "c" | "continue" => return Decision::Continue,
                _ => {}
            }
        }
    }
}

fn execute(opts: Options) -> anyhow::Result<()> {
    if opts.gui {
        #[cfg(feature = "desktop")]
        return desktop::launch(opts);
        #[cfg(not(feature = "desktop"))]
        anyhow::bail!("This CLI-only build has no desktop. Rebuild with default features.")
    }
    let console = Console {
        verbose: opts.verbose,
        stop: Arc::default(),
    };
    let stop = console.stop.clone();
    std::thread::spawn(move || {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            rt.block_on(async {
                if tokio::signal::ctrl_c().await.is_ok() {
                    stop.store(true, Ordering::Relaxed);
                }
            });
        }
    });
    let summary = translate(&opts, &console)?;
    println!("{summary}");
    Ok(())
}
fn main() -> ExitCode {
    match execute(Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e:#}");
            if e.is::<Aborted>() {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
