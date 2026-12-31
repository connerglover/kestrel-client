//! Starts the engine without Horizon's mods. Sparrow has plugins of its own, and two systems that
//! change the same things would get in each other's way, so nothing here reads, compiles or runs
//! a Horizon mod. The engine's hook points stay: they do nothing without listeners, and keeping
//! them keeps this fork close to the original. The counterpart is `horizon-mod-host`.
use mod_api::__private as api;

/// Ends the program when a part of the engine can't be prepared.
fn or_exit<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|error| {
        eprintln!("Sparrow: {error}");
        std::process::exit(1);
    })
}

pub fn start(startup: horizon_client::entry::Startup) {
    horizon_pack_formats::install();
    horizon_chunk_native::install();
    or_exit(api::initialize());
    // The engine asks for these even when there is nothing to install.
    or_exit(horizon_engine_slots::install_platform(
        horizon_engine_slots::Platform {
            install_packages: api::install_packages,
            install_registration_data: api::install_registration_data,
            install_parts: api::install_parts,
            profiler_is_enabled: api::profiler::is_enabled,
            profiler_start: api::profiler::start,
            profiler_stop: api::profiler::stop,
            profiler_summary: api::profiler::summary,
            profiler_firefox_profile: api::profiler::firefox_profile,
            profiler_rotate: api::profiler::rotate,
            profiler_trace_set: api::profiler::trace_set,
            profiler_trace_take: api::profiler::trace_take,
            profiler_set_turn: api::profiler::set_turn,
        },
    ));
    let none = or_exit(
        std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| {
                horizon_mod_package::runtime::Runtime::load(&exe, &[]).map_err(|e| e.to_string())
            }),
    );
    horizon_antidupe::install();
    horizon_chat_filter::install();
    horizon_client::entry::start(
        none,
        |_, _| {
            use horizon_client::save::level_mods;
            level_mods::set_unrecorded(Some(Default::default()));
            level_mods::set_loaded(Some(Vec::new()));
            api::install(Vec::new().into());
            let packages = horizon_mod_package::selection::StartupPackages::read(&[]);
            (packages, ())
        },
        horizon_client::entry::CodeRuntime {
            refusal: |_| None,
            startup_refused: |_| false,
        },
        startup,
    );
}
