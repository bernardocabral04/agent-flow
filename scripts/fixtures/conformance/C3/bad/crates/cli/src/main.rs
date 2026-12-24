mod verbs;

fn dispatch(name: &str) {
    match name {
        "eta" => verbs::eta::run(),
        _ => {}
    }
}
