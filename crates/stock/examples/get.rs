//! Get the official game's files from Mojang without starting it: `get FOLDER`
fn main() -> Result<(), String> {
    let root = std::env::args_os().nth(1).ok_or("Name a folder")?;
    kestrel_stock::install(root.as_ref(), &|_| {}).map(drop)
}
