//! Prints what the tutor would be sent from a project's `sources/`:
//! `cargo run -q -p mnemo-core --example read_sources -- <project folder>`.
fn main() {
    let root = std::env::args().nth(1).expect("a project folder");
    let sources = mnemo_core::sources::load(std::path::Path::new(&root));
    print!("{}", mnemo_core::sources::context(&sources));
}
