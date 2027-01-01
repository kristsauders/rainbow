//! `rainbow-cloud`: the anonymous public-service binary (C01).
//!
//! Built with the `cloud` feature, which compiles out local-only
//! handlers/routes:
//!
//! ```sh
//! cargo build --release -p rainbow-cli --features cloud --bin rainbow-cloud
//! ```
//!
//! `run()` then enforces the runtime lock: config.toml must set
//! `profile = "cloud"` and carry no cloud-posture violation (images on).
//! This wrapper refuses to run if the binary was somehow built without the
//! feature, so a local-behaviour binary can never ship under the cloud
//! name.
fn main() {
    if !cfg!(feature = "cloud") {
        eprintln!(
            "rainbow-cloud: this binary must be built with --features cloud \
             (cargo build --release -p rainbow-cli --features cloud --bin rainbow-cloud)"
        );
        std::process::exit(1);
    }
    // C09/C11: keep panic logs payload-free. The serve loop answers a
    // panicking request with the clean 500 page; the log line is the
    // JSON `handler_panicked` event - no path, no panic message, no
    // request data (C11's full log posture).
    std::panic::set_hook(Box::new(|_| {
        rainbow_cli::log_handler_panicked();
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    rainbow_cli::run(&args);
}
