//! Read Mojang's current news into a file: `news FILE`.
fn main() -> Result<(), String> {
    let file = std::env::args_os().nth(1).ok_or("Name a file.")?;
    for s in kestrel_stock::news(file.as_ref())? {
        println!("{} {} {} {}", s.date, s.kind, s.title, s.link);
    }
    Ok(())
}
