// Finder supplies no project folder. Keep the example workspace outside the signed bundle.
use std::{env, fs, io, os::unix::{fs::symlink, process::CommandExt}, path::PathBuf, process::Command};

fn main() -> io::Result<()> {
    let exe = env::current_exe()?;
    let bin = exe.parent().unwrap();
    let resources = bin.parent().unwrap().join("Resources");
    let user = PathBuf::from(env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?);
    let workspace = if cfg!(pilot) { "Pilot" } else { "Examples" };
    let home = user.join("Library/Application Support/Kitsune").join(workspace);
    fs::create_dir_all(home.join(".medium"))?;
    let cli = home.join("medium");
    if cli.read_link().ok().as_deref() != Some(&bin.join("medium")) {
        if cli.is_symlink() { fs::remove_file(&cli)?; }
        symlink(bin.join("medium"), &cli)?;
    }
    let mut paths = vec![user.join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    let mut viewer = Command::new(bin.join("medium-view"));
    viewer.current_dir(&home)
        .env("PATH", env::join_paths(paths).unwrap())
        .env("MEDIUM_HOME", &home)
        .env("MEDIUM_DB", home.join(".medium/world.db"))
        .env("MEDIUM_SEED", resources.join("starter.json"));
    Err(viewer.exec())
}
