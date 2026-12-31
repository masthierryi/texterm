//! Local style installation from the command line.
//!
//! A name or path identifies a ZIP, with the extension optional. The package
//! reader validates it before installation; the selected style is then saved.
//! In: command arguments. Out: an installed, active style or an error.
use crate::*;
use std::{ffi::OsString, path::PathBuf};

fn zip_path(name: OsString) -> PathBuf {
    let path = PathBuf::from(name);
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
    {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".zip");
    PathBuf::from(name)
}

pub(super) fn import(args: super::Args) -> Result<(), String> {
    let name = args
        .next()
        .filter(|name| !name.is_empty())
        .ok_or("expected a style ZIP name or path")?;
    if args.next().is_some() {
        return Err("expected one style ZIP name or path".into());
    }
    let incoming = ui::styles::package::install::Incoming::open(&zip_path(name))?;
    let mut config = config::Config::load().map_err(|error| error.to_string())?.0;
    ui::styles::refresh();
    let was_code = ui::styles::active(&config).problem().is_some();
    incoming.install()?;
    let old = std::mem::replace(&mut config.ui_style, incoming.id().into());
    if old != config.ui_style {
        ui::styles::switch(&mut config, &old);
    } else if was_code {
        ui::styles::load(&mut config, true);
    }
    ui::styles::commit(&mut config)
        .and_then(|()| config.save())
        .map_err(|error| error.to_string())?;
    println!("Style {} is installed and active.", incoming.id());
    Ok(())
}

#[test]
fn names_and_paths_accept_an_optional_zip_extension() {
    for (name, expected) in [
        ("orchard", "orchard.zip"),
        ("orchard.zip", "orchard.zip"),
        ("styles/ação 🌊", "styles/ação 🌊.zip"),
        ("styles/Orchard.ZIP", "styles/Orchard.ZIP"),
        ("style.v2", "style.v2.zip"),
    ] {
        assert_eq!(zip_path(name.into()), PathBuf::from(expected));
    }
}

#[test]
fn import_requires_exactly_one_name() {
    assert!(import(&mut std::iter::empty()).is_err());
    assert!(import(&mut ["".into()].into_iter()).is_err());
    assert!(import(&mut ["one".into(), "two".into()].into_iter()).is_err());
}
