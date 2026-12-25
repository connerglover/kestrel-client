//! Install and start the game from a terminal: `start FOLDER [ADDON.jar] [NAME]`
//! It plays in a separate folder, `test` unless named, with the sound off.
fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let root = std::path::PathBuf::from(args.next().ok_or("Name a folder")?);
    let game = kestrel_stock::install(&root, &|p| {
        if p.done == p.total {
            println!("{} MB ready", p.total >> 20);
        }
    })?;
    let addon = args.next().map(Into::into);
    let folder = root.join(args.next().unwrap_or("test".into()));
    let options = folder.join("options.txt");
    if !options.exists() {
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        std::fs::write(
            &options,
            "soundCategory_master:0.0\nsoundCategory_music:0.0\n",
        )
        .map_err(|e| e.to_string())?;
    }
    let mut command = game.command(&kestrel_stock::Launch {
        folder: &folder,
        addon,
        session: kestrel_stock::Session::unsigned("Guest"),
        server: None,
        java: Vec::new(),
        size: [0, 0],
    })?;
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    println!("started {}", child.id());
    println!("{}", child.wait().map_err(|e| e.to_string())?);
    Ok(())
}
