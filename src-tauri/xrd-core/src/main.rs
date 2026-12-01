fn main() {
    if let Err(error) = apio_xrd::serve() {
        println!("E{error:#}");
        std::process::exit(1)
    }
}
