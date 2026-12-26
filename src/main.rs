fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("usage: quick-preview VIDEO");
        std::process::exit(2);
    };
    quick_preview::show(quick_preview::PreviewOptions::new(path))?;
    Ok(())
}
