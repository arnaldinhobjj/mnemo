//! Prints what the tutor would be sent from a project's `sources/`:
//! `cargo run -q -p mnemo-core --example read_sources -- <project folder>`.
fn main() {
    let root = std::env::args().nth(1).expect("a project folder");
    let sources = {
        let root = std::path::Path::new(&root);
        mnemo_core::sources::load(root, &mnemo_core::sources::files(root))
    };
    print!("{}", mnemo_core::sources::context(&sources));
}
