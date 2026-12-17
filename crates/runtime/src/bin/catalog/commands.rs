//! Deliberate, local-only operations. The user selects every input file.
use kestrel_runtime::{
    bundled,
    catalog::{Availability, Catalog, Community, Listing, Source},
    library::Library,
};
use std::{
    error::Error,
    ffi::{OsStr, OsString},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn text(value: &OsStr) -> Result<&str> {
    value
        .to_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Expected a source ID, revision or digest.".into())
}

fn show_package(prefix: &str, p: &Listing) {
    println!(
        "{prefix} {} {} {:?} by {:?} requests {}",
        p.id, p.version, p.name, p.publisher, p.permission
    );
    let claim = match p.source {
        Availability::Open => "open (claimed)",
        Availability::Closed => "closed (claimed)",
        Availability::Unknown => "unknown",
    };
    println!(
        "  Builder {:?} · Source {claim} · Correspondence unverified",
        p.builder
    );
    println!("  Package SHA-256 {}", p.sha256);
}

fn show_community(data: &Community) {
    println!(
        "Community source {} · revision {} · {} listings",
        data.id,
        data.revision,
        data.packages.len()
    );
    println!("Third-party declarations are unverified. A matching hash does not establish safety.");
    for package in &data.packages {
        show_package(" ", package);
    }
}

fn show_official() {
    println!("Bundled inventory pinned by this Kestrel build");
    for guest in &bundled::GUESTS {
        let input = match guest.capability {
            kestrel_runtime::Capability::Fps => "read_fps",
            kestrel_runtime::Capability::Keys => "focused movement keys",
        };
        println!("  {} · {input}", guest.id);
    }
}

fn describe(source: &Source) {
    if let Some(index) = source.community() {
        show_community(index);
    } else {
        show_official();
    }
    println!("Source SHA-256 {}", source.digest());
}

fn diff(source: &Source, current: Catalog) -> Result<()> {
    let enabled = current.official();
    let previous = current.preview(source)?;
    match (previous, source.community()) {
        (Some(old), Some(new)) => {
            println!(
                "Community source {} · revision {} to {}",
                new.id, old.revision, new.revision
            );
            println!("Publisher, builder and source claims are unverified.");
            for item in &old.packages {
                if !new.packages.contains(item) {
                    show_package("Before", item);
                }
            }
            for item in &new.packages {
                if !old.packages.contains(item) {
                    show_package("After", item);
                }
            }
            if old.packages.len() == new.packages.len()
                && old.packages.iter().all(|item| new.packages.contains(item))
            {
                println!("No listing changes.");
            }
        }
        (_, Some(index)) => show_community(index),
        (_, None) => {
            if enabled {
                println!("Official inventory already matches this build.");
            } else {
                println!("Adding this source would enable the official inventory.");
            }
            show_official();
        }
    }
    println!("Source SHA-256 {}", source.digest());
    println!(
        "Preview only. No packages will be installed, removed or activated by a source change."
    );
    Ok(())
}

pub fn run(args: &[OsString]) -> Result<()> {
    match args {
        [action, dir, root] if action == "init" && dir == "--dir" => {
            Catalog::init(Path::new(root))?;
            println!("Created a new local catalog with the official source enabled.");
        }
        [action, dir, root] if action == "list" && dir == "--dir" => {
            let catalog = Catalog::open(Path::new(root))?;
            if catalog.official() {
                println!("Official source enabled");
                show_official();
            } else {
                println!("Official source removed");
            }
            for (index, hash) in catalog.communities() {
                show_community(index);
                println!("Source SHA-256 {hash}");
            }
        }
        [action, file] if action == "inspect" => describe(&Source::read(Path::new(file))?),
        [action, out, flag, id, rev, number, files @ ..]
            if action == "create" && flag == "--id" && rev == "--revision" =>
        {
            let path = Path::new(out);
            super::require_extension(path, "json")?;
            let revision = text(number)?
                .parse::<u64>()
                .map_err(|_| "Choose a positive integer revision.")?;
            let files = files.iter().map(Path::new).collect::<Vec<_>>();
            Community::create(text(id)?, revision, &files, path)?;
            println!("Created a local community index. Nothing was added or published.");
            describe(&Source::read(path)?);
        }
        [action, file, dir, root] if action == "diff" && dir == "--dir" => {
            diff(
                &Source::read(Path::new(file))?,
                Catalog::open(Path::new(root))?,
            )?;
        }
        [action, file, dir, root, pin, hash]
            if (action == "add" || action == "refresh") && dir == "--dir" && pin == "--sha256" =>
        {
            let catalog = Catalog::open(Path::new(root))?;
            let source = Source::read(Path::new(file))?;
            catalog.accept(&source, text(hash)?, action == "refresh")?;
            println!("Saved the reviewed source. No packages, settings or grants changed.");
        }
        [action, id, dir, root] if action == "remove" && dir == "--dir" => {
            Catalog::open(Path::new(root))?.remove(text(id)?)?;
            println!(
                "Removed the source and its cached listings. Installed packages and session grants are unchanged."
            );
        }
        [action, id, dir, root, from, dist, to, dest]
            if action == "restore" && dir == "--dir" && from == "--from" && to == "--to" =>
        {
            Catalog::open(Path::new(root))?.restore(text(id)?, Path::new(dist), Path::new(dest))?;
            println!(
                "Restored a pinned display file. Existing profile choices apply on next launch."
            );
        }
        [action, id, dir, root, lib, folder]
            if action == "updates" && dir == "--dir" && lib == "--library" =>
        {
            let catalog = Catalog::open(Path::new(root))?;
            let library = Library::open(Path::new(folder))?;
            let updates = catalog.updates(text(id)?, &library)?;
            println!(
                "{} newer stable listings for known local packages. No installation or activation.",
                updates.len()
            );
            println!(
                "Source claims are unverified. Compare the publisher, permission and package digest before installing."
            );
            for update in updates {
                let m = update.installed;
                println!(
                    "Installed {} {} {:?} by {:?} requests {}",
                    m.id,
                    m.version,
                    m.name,
                    m.publisher,
                    kestrel_runtime::package::FPS_PERMISSION
                );
                show_package("Candidate", update.listing);
            }
        }
        [action, id, file, dir, root, lib, folder, pin, hash]
            if action == "install" && dir == "--dir" && lib == "--library" && pin == "--sha256" =>
        {
            let catalog = Catalog::open(Path::new(root))?;
            let library = Library::open(Path::new(folder))?;
            let name = catalog.install(text(id)?, Path::new(file), &library, text(hash)?)?;
            println!("Installed third-party {name} without activation or permissions.");
            println!(
                "Unverified publisher. Review privacy risks and server rules before approval."
            );
        }
        _ => return Err("Invalid catalog command. See kestrel --help.".into()),
    }
    Ok(())
}
