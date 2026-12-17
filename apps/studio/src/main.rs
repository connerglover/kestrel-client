use kestrel_runtime::{library::Library, package};
use kestrel_studio::{Studio, capture, paint::Canvas, profile::FrameLog, window};
use std::{error::Error, path::PathBuf};

enum Output {
    Capture(PathBuf),
    FrameLog(PathBuf),
    CpuLog(PathBuf),
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = std::env::current_exe()?
        .parent()
        .ok_or("Missing install directory")?
        .to_path_buf();
    let mut data = root.join("data");
    let mut guests = None;
    let mut safe_mode = false;
    let mut output = None;
    let mut package_path = None;
    let mut approved_hash = None;
    let mut installed = None;
    let mut bitmap = None;
    let mut base = None;
    let mut packs = Vec::new();
    let mut size = [1320, 790];
    let mut hud_only = false;
    let mut theme = None;
    let mut elements = None;
    while let Some(arg) = args.next() {
        // A missing option argument must never consume a following --safe-mode.
        let mut value = |message: &'static str| {
            args.next()
                .filter(|s| !s.is_empty() && !s.as_encoded_bytes().starts_with(b"--"))
                .ok_or(message)
        };
        match arg.to_str() {
            Some("--fps-plugin") if package_path.is_none() => {
                package_path = Some(PathBuf::from(value("Expected an FPS .kplugin file")?))
            }
            Some("--sha256") if approved_hash.is_none() => {
                approved_hash = Some(value("Expected package SHA-256")?
                    .into_string().map_err(|_| "Expected a hexadecimal digest")?)
            }
            Some("--allow-installed-fps") if installed.is_none() => {
                installed = Some(value("Expected installed package SHA-256")?
                    .into_string().map_err(|_| "Expected a hexadecimal digest")?)
            }
            Some("--base-assets") => base = Some(PathBuf::from(value("Expected a folder containing assets")?)),
            Some("--resource-pack") => packs.push(PathBuf::from(value("Expected a local resource pack folder or ZIP")?)),
            Some("--hud-font") => bitmap = Some(PathBuf::from(value("Expected a local bitmap font PNG")?)),
            Some("--data") => data = PathBuf::from(value("Expected local data directory")?),
            Some("--plugins") => guests = Some(PathBuf::from(value("Expected trusted plugin directory")?)),
            Some("--safe-mode") => safe_mode = true,
            Some("--capture" | "--frame-log" | "--cpu-log") if output.is_some() => {
                return Err("Specify only one of --capture, --frame-log or --cpu-log, once".into());
            }
            Some("--capture") => {
                output = Some(Output::Capture(value("Expected PNG path after --capture")?.into()));
            }
            Some("--frame-log") => {
                output = Some(Output::FrameLog(value("Expected a new local file after --frame-log")?.into()));
            }
            Some("--cpu-log") => {
                output = Some(Output::CpuLog(value("Expected a new local file after --cpu-log")?.into()));
            }
            Some("--hud-only") if !hud_only => hud_only = true,
            Some("--preview-theme") if theme.is_none() => {
                theme = Some(PathBuf::from(value("Expected local theme file or directory")?));
            }
            Some("--elements") if elements.is_none() => {
                elements = Some(value("Expected theme elements")?
                    .into_string().map_err(|_| "Expected theme elements")?);
            }
            Some("--compact") => size = [900, 640],
            _=>return Err("Usage: kestrel-studio [--data DIR] [--safe-mode | [--plugins DIR] [--fps-plugin FILE.kplugin --sha256 HEX | --allow-installed-fps HEX] [--hud-font FILE.png | --base-assets DIR --resource-pack DIR_OR_ZIP ...]] [--capture NEW.png [--hud-only] [--preview-theme FILE_OR_FOLDER --elements LIST] | --frame-log NEW_FILE | --cpu-log NEW_FILE] [--compact]".into()),
        }
    }
    let clean = hud_only || theme.is_some();
    let session = kestrel_runtime::safety::Session::at(&root);
    let locked = session.blocked();
    if locked {
        safe_mode = true;
        eprintln!(
            "Lockdown active or state unreadable. Plugins disabled. Use kestrel lockdown status."
        );
    }
    if theme.is_some() != elements.is_some() {
        return Err("Use --preview-theme and --elements together".into());
    }
    if clean && !matches!(output, Some(Output::Capture(_))) {
        return Err("HUD-only and theme previews require --capture".into());
    }
    let guest_override = guests.is_some()
        || installed.is_some()
        || package_path.is_some()
        || approved_hash.is_some();
    if clean && safe_mode {
        return Err("Safe mode rejects HUD-only and theme captures".into());
    }
    if theme.is_some() && guest_override {
        return Err("Theme previews reject guest overrides and safe mode".into());
    }
    if safe_mode
        && (guests.is_some()
            || installed.is_some()
            || package_path.is_some()
            || approved_hash.is_some()
            || bitmap.is_some()
            || base.is_some()
            || !packs.is_empty())
    {
        return Err(
            "Safe mode rejects plugin paths, package approvals and external visual assets".into(),
        );
    }
    let (shot, log) = match output {
        Some(Output::Capture(path)) => (Some(path), None),
        Some(Output::FrameLog(path)) => (None, Some(FrameLog::new(path)?)),
        Some(Output::CpuLog(path)) => (None, Some(FrameLog::with_cpu(path)?)),
        None => (None, None),
    };
    if clean && let Some(path) = &shot {
        kestrel_store::check_new_file(path)?;
    }
    let guest_dir = guests.unwrap_or_else(|| root.join("plugins"));
    if !locked {
        session.require_active()?;
    }
    if let Some(pin) = installed {
        if package_path.is_some() || approved_hash.is_some() {
            return Err("Choose one installed or standalone FPS package.".into());
        }
        package_path = Some(Library::open(&guest_dir)?.package_path(&pin)?);
        approved_hash = Some(pin);
    }
    let bytes;
    let requested = match (package_path, approved_hash) {
        (None, None) => None,
        (Some(path), Some(hash)) => {
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("kplugin"))
            {
                return Err("Expected a .kplugin file".into());
            }
            if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("Expected 64 hexadecimal digits for SHA-256".into());
            }
            let mut approved = [0u8; 32];
            for (index, byte) in approved.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hash[index * 2..index * 2 + 2], 16)?;
            }
            bytes = kestrel_store::read_selected_file(&path, package::MAX_PACKAGE_BYTES)?;
            let inspected = package::inspect(&bytes)?;
            if inspected.package_sha256() != approved {
                return Err("FPS package differs from the approved SHA-256".into());
            }
            Some((inspected, approved))
        }
        _ => return Err("Use --fps-plugin and --sha256 together".into()),
    };
    let font = if let Some(path) = bitmap {
        if base.is_some() || !packs.is_empty() {
            return Err("Choose a font or a resource stack".into());
        }
        let bytes = kestrel_store::read_local_png(&path)?;
        Some(kestrel_studio::bitmap::BitmapFont::decode(&bytes)?)
    } else if base.is_some() || !packs.is_empty() {
        let selected =
            kestrel_studio::resources::PreparedResources::load(base.as_deref(), &packs, &[])
                .map_err(|e| e.to_string())?
                .into_font();
        if selected.is_none() {
            eprintln!("No font/ascii in this stack. Using the interface font.");
        }
        selected
    } else {
        None
    };
    if !locked {
        session.require_active()?;
    }
    let mut studio = if locked {
        Studio::recovery()?
    } else if let (Some(theme), Some(elements)) = (theme, elements) {
        Studio::preview_theme(&data, &theme, &elements)?
    } else if clean {
        Studio::open_capture(&data, guest_override.then_some(guest_dir.as_path()))?
    } else if safe_mode {
        Studio::open_safe_mode(&data)?
    } else {
        Studio::open(&data, &guest_dir)?
    };
    studio.bind_installation(session.clone());
    let mut font = font;
    if !clean {
        studio.set_hud_font(font.take());
    }
    if let Some((package, digest)) = requested {
        eprintln!(
            "Unverified publisher. Granting FPS display access for this profile session only."
        );
        studio.activate_fps_package(&package, digest)?;
        if shot.is_some() {
            studio.prepare_fps_capture()?;
        }
    }
    if let Some(output) = shot {
        if !locked {
            session.require_active()?;
        }
        let mut canvas = Canvas::new();
        canvas.reset(size[0], size[1]);
        if clean {
            studio.draw_clean_capture(&mut canvas, font);
        } else {
            studio.draw(&mut canvas);
        }
        if !locked {
            session.require_active()?;
        }
        capture::capture(&canvas, &output)?;
        eprintln!("Offscreen output: {}", output.display());
        return Ok(());
    }
    window::run_with_frame_log(studio, size == [900, 640], log)
}
