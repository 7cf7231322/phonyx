//! `cargo xtask package-macos [--channel nightly] [--allow-dirty] [--arch arm64|x86_64]`, run on a Mac: builds the
//! release app for that architecture and writes, into `phonyx-dist/macos` (`phonyx-dist/nightly/macos` for a nightly):
//!
//! - `phonyx-<version>-macos-<arch>.zip`: `Phonyx.app`, made with `ditto -c -k --keepParent` (the portable copy, and what
//!   the app's updater downloads);
//! - `phonyx-<version>-macos-<arch>.zip.manifest`: the update manifest signed with the release key, as the AppImage's
//!   is (`updater::verify_appimage_manifest`): the app replaces itself only with a zip that manifest names;
//! - `phonyx-<version>-macos-<arch>.dmg`: the installer disk image (the app and an Applications link);
//! - `SHA256SUMS`.
//!
//! The bundle is signed ad hoc (`codesign -s -`): no Developer ID, no notarisation. Gatekeeper refuses it on first
//! launch until the user opens it with a right click, Open.
//!
//! The source checks, `PHONYX_DIST_DIR`, `PHONYX_PACKAGE_SKIP_BUILD` and the release key (`PHONYX_RELEASE_KEYS`) are the
//! Linux package's (`package_linux.rs`).

use crate::{package, package_linux};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const TARGET_DIR: &str = "target/dist-macos";
const NAME: &str = "phonyx";
const BUNDLE_ID: &str = "io.github.7cf7231322.phonyx";
const APP: &str = "Phonyx.app";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arch {
    Arm64,
    X86_64,
}

impl Arch {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "arm64" | "aarch64" => Some(Self::Arm64),
            "x86_64" | "x64" => Some(Self::X86_64),
            _ => None,
        }
    }
    /// The architecture of the machine running xtask.
    fn host() -> Self {
        if cfg!(target_arch = "aarch64") {
            Self::Arm64
        } else {
            Self::X86_64
        }
    }
    /// The name in file names, the one the updater looks for.
    fn label(self) -> &'static str {
        match self {
            Self::Arm64 => "arm64",
            Self::X86_64 => "x86_64",
        }
    }
    fn triple(self) -> &'static str {
        match self {
            Self::Arm64 => "aarch64-apple-darwin",
            Self::X86_64 => "x86_64-apple-darwin",
        }
    }
}

/// The version `CFBundleShortVersionString` takes: digits and dots only, so a nightly's `0.3.2-nightly.N` is `0.3.2`.
fn short_version(version: &str) -> String {
    version.split('-').next().unwrap_or(version).to_owned()
}

fn info_plist(version: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>{NAME}</string>
  <key>CFBundleIconFile</key><string>phonyx</string>
  <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Phonyx</string>
  <key>CFBundleDisplayName</key><string>Phonyx</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{short}</string>
  <key>CFBundleVersion</key><string>{short}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.social-networking</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Phonyx uses the microphone in voice channels and calls.</string>
  <key>NSCameraUsageDescription</key><string>Phonyx uses the camera for video calls.</string>
</dict>
</plist>
"#,
        short = short_version(version)
    )
}

fn run(command: &mut Command, what: &str) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("could not run {what}"))?;
    if !status.success() {
        bail!("{what} failed");
    }
    Ok(())
}

fn build(repo: &Path, arch: Arch, nightly: Option<&str>, commit: &str, dirty: bool) -> Result<()> {
    let mut command = Command::new("cargo");
    match nightly {
        Some(version) => command
            .env("PHONYX_CHANNEL", "nightly")
            .env("PHONYX_BUILD_VERSION", version),
        None => command
            .env_remove("PHONYX_CHANNEL")
            .env_remove("PHONYX_BUILD_VERSION"),
    };
    command
        .current_dir(repo)
        .env("PHONYX_BUILD_COMMIT", commit)
        .env("PHONYX_BUILD_DIRTY", if dirty { "1" } else { "0" })
        .args(["build", "--release", "--target-dir", TARGET_DIR])
        .args(["--target", arch.triple()])
        .args(["-p", "phonyx"]);
    run(&mut command, "cargo build")
}

/// `Resources/phonyx.icns` from the 256 px logo: `sips` makes the iconset's sizes, `iconutil` packs them.
fn make_icns(icon: &Path, work: &Path, out: &Path) -> Result<()> {
    let set = work.join("phonyx.iconset");
    let _ = std::fs::remove_dir_all(&set);
    std::fs::create_dir_all(&set)?;
    for (file, size) in [
        ("icon_16x16.png", 16),
        ("icon_16x16@2x.png", 32),
        ("icon_32x32.png", 32),
        ("icon_32x32@2x.png", 64),
        ("icon_128x128.png", 128),
        ("icon_128x128@2x.png", 256),
        ("icon_256x256.png", 256),
        ("icon_256x256@2x.png", 512),
        ("icon_512x512.png", 512),
        ("icon_512x512@2x.png", 1024),
    ] {
        run(
            Command::new("sips")
                .args(["-z", &size.to_string(), &size.to_string()])
                .arg(icon)
                .arg("--out")
                .arg(set.join(file))
                .stdout(std::process::Stdio::null()),
            "sips",
        )?;
    }
    run(
        Command::new("iconutil")
            .args(["-c", "icns"])
            .arg(&set)
            .arg("-o")
            .arg(out),
        "iconutil",
    )?;
    let _ = std::fs::remove_dir_all(&set);
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn link_applications(dir: &Path) -> Result<()> {
    std::os::unix::fs::symlink("/Applications", dir.join("Applications"))?;
    Ok(())
}

#[cfg(not(unix))]
fn link_applications(_: &Path) -> Result<()> {
    Ok(())
}

/// Lays out `<dir>/Phonyx.app` and signs it ad hoc.
fn stage(
    dir: &Path,
    binary: &Path,
    assets: &Path,
    icon: &Path,
    license: &Path,
    version: &str,
) -> Result<PathBuf> {
    let app = dir.join(APP);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    let macos = app.join("Contents/MacOS");
    let resources = app.join("Contents/Resources");
    std::fs::create_dir_all(&macos)?;
    std::fs::create_dir_all(&resources)?;
    std::fs::copy(binary, macos.join(NAME))?;
    make_executable(&macos.join(NAME))?;
    package::mirror(assets, &resources.join("app").join("assets"))?;
    std::fs::copy(license, resources.join("LICENSE"))?;
    std::fs::write(app.join("Contents/Info.plist"), info_plist(version))?;
    make_icns(icon, dir, &resources.join("phonyx.icns"))?;
    run(
        Command::new("codesign")
            .args(["--force", "--deep", "-s", "-"])
            .arg(&app),
        "codesign",
    )?;
    Ok(app)
}

pub fn run_args(repo: &Path, args: &[&str]) -> Result<()> {
    let mut allow_dirty = false;
    let mut nightly = false;
    let mut arch = Arch::host();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "--allow-dirty" => allow_dirty = true,
            "--channel" => match args.next() {
                Some(&"nightly") => nightly = true,
                other => bail!("unknown channel {other:?}: only nightly"),
            },
            "--arch" => {
                arch = args
                    .next()
                    .and_then(|text| Arch::parse(text))
                    .context("--arch takes arm64 or x86_64")?;
            }
            other => bail!(
                "unknown argument {other}: cargo xtask package-macos [--channel nightly] [--allow-dirty] \
                 [--arch arm64|x86_64]"
            ),
        }
    }
    if !cfg!(target_os = "macos") {
        bail!("package-macos builds the macOS release and runs on a Mac");
    }
    let source = package::read_source(repo)?;
    let skip_build = std::env::var_os("PHONYX_PACKAGE_SKIP_BUILD").is_some();
    if skip_build && !allow_dirty {
        bail!("PHONYX_PACKAGE_SKIP_BUILD needs --allow-dirty");
    }
    let mut dirty = package::verdict(&source, allow_dirty)? || skip_build;
    // The updater checks the zip's manifest against the key the app is built with.
    let key = package::signing_key(&package::keys_dir()?)?;
    if package::ensure_key_source(repo, &key)? {
        if !allow_dirty {
            bail!(
                "{} was written: commit it, then package again",
                package::KEY_SOURCE
            );
        }
        dirty = true;
    }
    if skip_build && nightly {
        bail!(
            "PHONYX_PACKAGE_SKIP_BUILD cannot make a nightly: its version is stamped at build time"
        );
    }
    let base = package::app_version(repo)?;
    let version = if nightly {
        package::nightly_version(&base)?
    } else {
        base
    };
    if !skip_build {
        build(
            repo,
            arch,
            nightly.then_some(version.as_str()),
            &source.commit,
            dirty,
        )?;
    }
    let binary = repo
        .join(TARGET_DIR)
        .join(arch.triple())
        .join("release")
        .join(NAME);
    let assets = repo.join("app/assets");
    let icon = repo.join("app/assets/branding/phonyx/app/phonyx_256.png");
    let license = repo.join("LICENSE");
    let dist = if nightly {
        package::dist_dir(repo).join("nightly").join("macos")
    } else {
        package::dist_dir(repo).join("macos")
    };
    std::fs::create_dir_all(&dist)?;
    println!("version: {version}");
    println!("{}", package::commit_line(&source.commit, dirty));

    let stem = format!("phonyx-{version}-macos-{}", arch.label());
    let staged = dist.join(&stem);
    let app = stage(&staged, &binary, &assets, &icon, &license, &version)?;

    let zip = dist.join(format!("{stem}.zip"));
    let _ = std::fs::remove_file(&zip);
    run(
        Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&app)
            .arg(&zip),
        "ditto",
    )?;
    let zip_name = format!("{stem}.zip");
    let channel = if nightly { "nightly" } else { "stable" };
    let manifest = dist.join(format!("{zip_name}.manifest"));
    std::fs::write(
        &manifest,
        package_linux::signed_manifest(
            &version,
            channel,
            &zip_name,
            &std::fs::read(&zip).context("reading the zip")?,
            &key,
        ),
    )?;

    // The disk image: the app and a link to Applications.
    let dmg_dir = dist.join(format!("{stem}-dmg"));
    let _ = std::fs::remove_dir_all(&dmg_dir);
    std::fs::create_dir_all(&dmg_dir)?;
    run(
        Command::new("ditto").arg(&app).arg(dmg_dir.join(APP)),
        "ditto",
    )?;
    link_applications(&dmg_dir)?;
    let dmg = dist.join(format!("{stem}.dmg"));
    let _ = std::fs::remove_file(&dmg);
    run(
        Command::new("hdiutil")
            .args(["create", "-volname", "Phonyx", "-ov", "-format", "UDZO", "-srcfolder"])
            .arg(&dmg_dir)
            .arg(&dmg),
        "hdiutil",
    )?;
    let _ = std::fs::remove_dir_all(&dmg_dir);
    let _ = std::fs::remove_dir_all(&staged);

    println!(
        "zip: {} ({:.1} MiB)",
        zip.display(),
        std::fs::metadata(&zip)?.len() as f64 / 1048576.0
    );
    package_linux::write_checksums(&dist, &[zip, manifest, dmg])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_version_is_digits_and_dots() {
        assert_eq!(short_version("0.6.0"), "0.6.0");
        assert_eq!(short_version("0.6.0-nightly.202612150930"), "0.6.0");
    }

    #[test]
    fn the_plist_names_the_executable_and_the_bundle_id() {
        let plist = info_plist("0.6.0");
        assert!(plist.contains("<key>CFBundleExecutable</key><string>phonyx</string>"));
        assert!(plist.contains("io.github.7cf7231322.phonyx"));
        assert!(plist.contains("<key>CFBundleShortVersionString</key><string>0.6.0</string>"));
    }

    #[test]
    fn architectures_parse_and_name_the_updater_s_files() {
        assert_eq!(Arch::parse("aarch64"), Some(Arch::Arm64));
        assert_eq!(Arch::parse("arm64").unwrap().label(), "arm64");
        assert_eq!(Arch::parse("x86_64").unwrap().triple(), "x86_64-apple-darwin");
        assert_eq!(Arch::parse("ppc"), None);
    }
}
