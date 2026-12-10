/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! touchHLE is a high-level emulator (HLE) for early iOS apps.
//!
//! In various places, the terms "guest" and "host" are used to distinguish
//! between the emulated application (the "guest") and the emulator itself (the
//! "host"), and more generally, their different environments.
//! For example:
//! - The guest is a 32-bit application, so a "guest pointer" is 32 bits.
//! - The host is a 64-bit application, so a "host pointer" is 64 bits.
//! - The guest can only directly access "guest memory".
//! - The host can access both "guest memory" and "host memory".
//! - A "guest function" is emulated Arm code, usually from the app binary.
//! - A "host function" is a Rust function that is part of this emulator.

// Allow the crate to have a non-snake-case name (touchHLE).
// This also allows items in the crate to have non-snake-case names.
#![allow(non_snake_case)]
// The documentation for this crate is intended to include private items.
// rustdoc complains about some public macros that link to private items, but
// we're forced to make those macros public by the weird macro scoping rules,
// so this warning is unhelpful.
#![allow(rustdoc::private_intra_doc_links)]

#[macro_use]
mod log;
mod abi;
mod audio;
mod bundle;
mod cpu;
mod debug;
mod dyld;
mod environment;
mod font;
mod frameworks;
mod fs;
mod gdb;
mod gles;
mod image;
mod libc;
mod licenses;
mod mach_o;
mod matrix;
mod mem;
mod objc;
mod options;
mod paths;
mod stack;
mod window;

// Environment is used very frequently used and used to be in this module, so
// it is re-exported to avoid having to update lots of imports. The other things
// probably shouldn't be, but they need a new home (TODO).
// Unlike its siblings, this module should be considered private and only used
// via re-exports.
use environment::{Environment, MutexId, MutexType, ThreadId, PTHREAD_MUTEX_DEFAULT};

use std::path::PathBuf;

pub use touchHLE_version::*;

// Rust's default panic handler prints to stderr, but on Android and iOS
// standalone (no debugger attached) that just gets discarded, and elsewhere
// it doesn't reach the log file, so we set a custom hook to make debugging
// easier.
fn install_panic_hook() {
    // Kept on desktop for stderr, where it can also print a backtrace.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s
        } else {
            "(non-string payload)"
        };
        let message = if let Some(location) = info.location() {
            format!("Panic at {location}: {payload}")
        } else {
            format!("Panic: {payload}")
        };
        #[cfg(any(target_os = "android", target_os = "ios"))]
        echo!("{}", message);
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            default_hook(info);
            use std::io::Write;
            let _ = writeln!(log::get_log_file(), "{message}");
        }
    }));
}

/// This is the true entry point on Android (SDLActivity calls it after
/// initialization). On other platforms the true entry point is in src/bin.rs.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn SDL_main(
    _argc: std::ffi::c_int,
    _argv: *const *const std::ffi::c_char,
) -> std::ffi::c_int {
    install_panic_hook();

    // Empty args: brings up app picker.
    match main([String::new()].into_iter()) {
        Ok(_) => echo!("iDared 32bit finished"),
        Err(e) => echo!("iDared 32bit errored: {e:?}"),
    }
    0
}

/// This is the true entry point on Android (SDLActivity calls it after
/// initialization). On other platforms the true entry point is in src/bin.rs.
#[cfg(target_os = "ios")]
#[no_mangle]
pub extern "C" fn SDL_main(
    _argc: std::ffi::c_int,
    _argv: *const *const std::ffi::c_char,
) -> std::ffi::c_int {
    install_panic_hook();

    // Empty args: brings up app picker.
    match main([String::new()].into_iter()) {
        Ok(_) => echo!("iDared 32bit finished"),
        Err(e) => echo!("iDared 32bit errored: {e:?}"),
    }
    0
}

const USAGE: &str = "\
Usage:
    touchHLE [PATH] [OPTIONS]

PATH should be a path to a .app bundle or .ipa file.

If no app path or special option is specified, a GUI app picker is displayed.

Special options:
    --help
        Display this help text.

    --copyright
        Display copyright, authorship and license information.

    --info
        Print basic information about the app bundle without running the app.
";

pub fn main<T: Iterator<Item = String>>(mut args: T) -> Result<(), String> {
    // Android and iOS install it in SDL_main().
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    install_panic_hook();

    echo!(
        "iDared 32bit {}{}{} — https://idared32bit-emu.com/",
        branding(),
        if branding().is_empty() { "" } else { " " },
        VERSION,
    );
    if GITHUB_RUN_ID.is_some() && !branding().is_empty() {
        echo!(
            "Built from branch {:?} of {:?} by GitHub Actions workflow run {}/{}/actions/runs/{}.",
            GITHUB_REF_NAME.unwrap(),
            GITHUB_REPOSITORY.unwrap(),
            GITHUB_SERVER_URL.unwrap(),
            GITHUB_REPOSITORY.unwrap(),
            GITHUB_RUN_ID.unwrap()
        );
    }
    echo!();

    {
        let base_path = paths::user_data_base_path();
        log!("Base path for iDared 32bit files: {}", base_path.display());
        paths::migrate_old_names();
        paths::prepopulate_user_data_dir();
    }

    let _ = args.next().unwrap(); // skip argv[0]

    let mut bundle_path: Option<PathBuf> = None;
    let mut just_info = false;
    let mut option_args = Vec::new();
    let mut options = options::Options::default();
    let mut app_args = None::<Vec<String>>;

    for arg in args {
        if let Some(ref mut app_args) = app_args {
            app_args.push(arg);
        } else if arg == "--args" {
            app_args = Some(Vec::new());
        } else if arg == "--help" {
            echo!("{}", USAGE);
            echo!("{}", options::OPTIONS_HELP);
            return Ok(());
        } else if arg == "--copyright" {
            echo!("{}", licenses::get_text());
            return Ok(());
        } else if arg == "--info" {
            just_info = true;
        // Parse an option and store a backup in option_args so that we can
        // reapply them after file options are loaded. This ensures that
        // command line options take precedence over file options.
        } else if options.parse_argument(&arg)? {
            option_args.push(arg);
        } else if bundle_path.is_none() {
            bundle_path = Some(PathBuf::from(arg));
        } else {
            echo!("{}", USAGE);
            echo!("{}", options::OPTIONS_HELP);
            return Err(format!("Unexpected argument: {arg:?}"));
        }
    }

    if options.dumping_options.symbols {
        let mut file = std::fs::File::create(&options.dumping_file).map_err(|e| e.to_string())?;
        dyld::Dyld::dump_host_symbols(&mut file).unwrap();
        return Ok(());
    }

    let mut relaunch_args = None;
    loop {
        let option_args = relaunch_args.take().unwrap_or_else(|| option_args.clone());
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_app(
                bundle_path.clone(),
                just_info,
                &option_args,
                &options,
                &app_args,
            )
        }));
        let return_to_app_picker = match res {
            Ok(res) => res?,
            Err(e) => {
                // The crashed app's Environment was dropped while unwinding.
                if !take_return_to_app_picker_after_error() {
                    std::panic::resume_unwind(e);
                }
                true
            }
        };
        if !return_to_app_picker {
            break Ok(());
        }

        // The app exited or the user pressed Home/Esc. In headless mode there
        // is no app picker to return to, so quit.
        if options.headless {
            break Ok(());
        }
        let launched = LAUNCHED.lock().unwrap().take();
        let relaunch = &window::RELAUNCH_WITH_GLES2;
        let relaunch = relaunch.swap(false, std::sync::atomic::Ordering::Relaxed);
        if let Some((path, args, app_id)) = launched.filter(|_| relaunch) {
            echo!("Running {} again with OpenGL ES 2.0.", app_id);
            add_gles2_game(&app_id);
            bundle_path = Some(path);
            relaunch_args = Some(args);
            continue;
        }
        // Show the picker on the next iteration rather than relaunching the
        // directly-launched app.
        bundle_path = None;
    }
}

/// The game being run: its path, options and bundle ID.
static LAUNCHED: std::sync::Mutex<Option<(PathBuf, Vec<String>, String)>> =
    std::sync::Mutex::new(None);

fn is_gles2_game(app_id: &str) -> bool {
    std::fs::read_to_string(paths::gles2_games_file())
        .is_ok_and(|list| list.lines().any(|line| line == app_id))
}

fn add_gles2_game(app_id: &str) {
    use std::io::Write;
    let path = paths::gles2_games_file();
    let res = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| writeln!(file, "{app_id}"));
    if let Err(err) = res {
        echo!("Warning: Could not write {}: {}", path.display(), err);
    }
}

/// Run an app or the app picker.
/// Returns `true` if it should return to the picker afterwards.
fn run_app(
    bundle_path: Option<PathBuf>,
    just_info: bool,
    option_args: &[String],
    options: &options::Options,
    app_args: &Option<Vec<String>>,
) -> Result<bool, String> {
    let mut option_args = option_args.to_vec();
    let mut options = options.clone();

    let bundle_path = if let Some(bundle_path) = bundle_path {
        bundle_path
    } else {
        let mut options = options::Options::default();
        // Apply command-line options only (no app-specific options apply)
        for option_arg in &option_args {
            let parse_result = options.parse_argument(option_arg);
            assert!(parse_result == Ok(true));
        }
        if options.headless {
            return Err(
                "No app specified. Use the --help flag to see command-line usage.".to_string(),
            );
        }
        echo!(
            "No app specified, opening app picker. Use the --help flag to see command-line usage."
        );
        let (bundle_path, mut extra_options) = environment::app_picker::app_picker(options)?;
        option_args.append(&mut extra_options);
        bundle_path
    };

    // When PowerShell does tab-completion on a directory, for some reason it
    // expands it to `'..\My Bundle.app\'` and that trailing \ seems to
    // get interpreted as escaping a double quotation mark?
    #[cfg(windows)]
    if let Some(fixed) = bundle_path.to_str().and_then(|s| s.strip_suffix('"')) {
        log!("Warning: The bundle path has a trailing quotation mark! This often happens accidentally on Windows when tab-completing, because '\\\"' gets interpreted by Rust in the wrong way. Did you meant to write {:?}?", fixed);
    }

    let bundle_data = fs::BundleData::open_any(&bundle_path)
        .map_err(|e| format!("Could not open app bundle: {e}"))?;
    let (bundle, fs) = match bundle::Bundle::new_bundle_and_fs_from_host_path(
        bundle_data,
        /* read_only_mode: */ false,
    ) {
        Ok(bundle) => bundle,
        Err(err) => {
            return Err(format!("Application bundle error: {err}. Check that the path is to an .app directory or an .ipa file."));
        }
    };

    let app_id = bundle.bundle_identifier();
    let minimum_os_version = bundle.minimum_os_version();
    let required_device_capabilities = bundle.required_device_capabilities();
    let device_family = bundle.device_family_array();

    echo!("App bundle info:");
    echo!("- Display name: {}", bundle.display_name());
    echo!("- Version: {}", bundle.bundle_version());
    echo!("- Identifier: {}", app_id);
    if let Some(canonical_name) = bundle.canonical_bundle_name() {
        echo!("- Internal name (canonical): {}.app", canonical_name);
    } else {
        echo!("- Internal name (from FS): {}.app", bundle.bundle_name());
    }
    echo!(
        "- Minimum OS version: {}",
        minimum_os_version.unwrap_or("(not specified)")
    );
    echo!(
        "- Required device capabilities: {}",
        if !required_device_capabilities.is_empty() {
            required_device_capabilities.join(", ")
        } else {
            "(not specified)".to_string()
        }
    );
    echo!(
        "- Device family: {}",
        if !device_family.is_empty() {
            device_family
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            "(not specified)".to_string()
        }
    );
    echo!();

    if let Some(version) = minimum_os_version {
        let (major, minor_etc) = version.split_once('.').unwrap();
        let minor = minor_etc
            .split_once('.')
            .map_or(minor_etc, |(minor, _etc)| minor);
        let major: u32 = major.parse().unwrap();
        let minor: u32 = minor.parse().unwrap();
        if major > 4 || (major == 4 && minor > 0) {
            echo!("Warning: app requires OS version {}. Only apps for iOS 4.0 and earlier are currently supported.", version);
        }
    }

    if just_info {
        return Ok(false);
    }

    // Apply options from files
    fn apply_options<F: std::io::Read, P: std::fmt::Display>(
        file: F,
        path: P,
        options: &mut options::Options,
        app_id: &str,
    ) -> Result<(), String> {
        match options::get_options_from_file(file, app_id) {
            Ok(Some(options_string)) => {
                echo!(
                    "Using options from {} for this app: {}",
                    path,
                    options_string
                );
                for option_arg in options_string.split_ascii_whitespace() {
                    match options.parse_argument(option_arg) {
                        Ok(true) => (),
                        Ok(false) => return Err(format!("Unknown option {option_arg:?}")),
                        Err(err) => return Err(format!("Invalid option {option_arg:?}: {err}")),
                    }
                }
            }
            Ok(None) => {
                echo!("No options found for this app in {}", path);
            }
            Err(e) => {
                echo!("Warning: {}", e);
            }
        }
        Ok(())
    }
    let default_options_path = paths::DEFAULT_OPTIONS_FILE;
    match paths::ResourceFile::open(default_options_path) {
        Ok(mut file) => apply_options(file.get(), default_options_path, &mut options, app_id)?,
        Err(err) => echo!("Warning: Could not open {}: {}", default_options_path, err),
    }
    let user_options_path = paths::user_data_base_path().join(paths::user_options_file());
    match std::fs::File::open(&user_options_path) {
        Ok(file) => apply_options(file, user_options_path.display(), &mut options, app_id)?,
        Err(err) => echo!(
            "Warning: Could not open {}: {}",
            user_options_path.display(),
            err
        ),
    }
    echo!();

    // Apply command-line options
    for option_arg in &option_args {
        let parse_result = options.parse_argument(option_arg);
        assert!(parse_result == Ok(true));
    }

    if !options.allow_gles2 && is_gles2_game(app_id) {
        echo!("{} needed OpenGL ES 2.0 before, allowing it.", app_id);
        options.allow_gles2 = true;
    }
    *LAUNCHED.lock().unwrap() =
        Some((bundle_path.clone(), option_args.clone(), app_id.to_string()));

    if (required_device_capabilities.contains(&"opengles-2")
        || required_device_capabilities.contains(&"opengles-3"))
        && !options.allow_gles2
    {
        echo!("Warning: app requires OpenGL ES 2.0+ support. Only OpenGL ES 1.1 is currently supported.");
    }

    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Environment::new(
            bundle,
            fs,
            options.clone(),
            app_args.clone().unwrap_or_default(),
        )
    }));
    let env = match res {
        Ok(ret) => match ret {
            Ok(env) => env,
            Err(e) => {
                #[cfg(target_os = "ios")]
                if options.popup_errors {
                    echo!("Couldn't start the game: {}", e);
                    *window::START_ERROR.lock().unwrap() = Some(e);
                    return Ok(true);
                }
                if options.popup_errors {
                    window::show_error_messagebox(None, e.as_str());
                }
                if take_return_to_app_picker_after_error() {
                    return Ok(true);
                }
                return Err(e);
            }
        },
        Err(e) => {
            if options.popup_errors {
                let error_string = if let Some(s) = e.downcast_ref::<&str>() {
                    s
                } else if let Some(s) = e.downcast_ref::<String>() {
                    s
                } else {
                    "(non-string payload)"
                };
                window::show_error_messagebox(None, error_string);
            }
            std::panic::resume_unwind(e)
        }
    };
    Ok(env.run())
}

fn take_return_to_app_picker_after_error() -> bool {
    window::RETURN_TO_APP_PICKER_AFTER_ERROR.swap(false, std::sync::atomic::Ordering::Relaxed)
}
