fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines: Vec<_> = text.split('\n').collect();
    lines.sort();
    println!("{}", lines.join("\n"));
}
