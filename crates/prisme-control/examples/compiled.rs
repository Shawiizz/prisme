//! The profile a file is read into, either format, as JSON: `cargo run -p prisme-control
//! --example compiled -- <file>`. To compare a layout with the profile it replaces.

fn main() {
    let path = std::env::args().nth(1).expect("a profile file");
    let text = std::fs::read_to_string(&path).expect("a readable file");
    match prisme_control::read_profile(&text) {
        Ok(profile) => println!("{}", serde_json::to_string_pretty(&profile).expect("JSON")),
        Err(problem) => {
            eprintln!("{path}: {problem}");
            std::process::exit(1);
        }
    }
}
