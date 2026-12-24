pub fn add(a: u32, b: u32) -> u32 {
    println!("adding {a} and {b}");
    dbg!(a + b)
}

pub fn stop() {
    print!("stopping");
    eprintln!("stopped");
    process::exit(2);
}

#[cfg(test)]
mod tests {
    #[test]
    fn adds() {
        eprintln!("allowed here");
    }
}

pub fn after() {
    eprint!("after the test module");
}
