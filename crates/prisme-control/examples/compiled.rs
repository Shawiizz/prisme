//! The model a profile is read into, as Rust shows it: `cargo run -p prisme-control --example
//! compiled -- <file>`. To compare two versions of a profile.

fn main() {
    let path = std::env::args().nth(1).expect("a profile file");
    let text = std::fs::read_to_string(&path).expect("a readable file");
    let model =
        prisme_control::Profile::read(&text).and_then(|p| p.model().map_err(|problems| problems.join("; ")));
    match model {
        Ok(model) => println!("{model:#?}"),
        Err(problem) => {
            eprintln!("{path}: {problem}");
            std::process::exit(1);
        }
    }
}
