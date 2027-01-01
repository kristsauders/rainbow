//! `rainbow`: the local reader binary. All features, unchanged behaviour;
//! this is the default build users download. The shared implementation
//! lives in the crate root (`src/lib.rs`); the cloud product is the
//! `rainbow-cloud` bin built with `--features cloud` (see C01 in
//! docs/build/cloud-work.md).
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    rainbow_cli::run(&args);
}
