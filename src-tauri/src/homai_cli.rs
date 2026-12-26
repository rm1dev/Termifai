//! CLI search paths for desktop launches, without changing the app environment.
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub fn command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    command_with_path(
        program,
        std::env::var_os("PATH").as_deref(),
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .as_deref()
            .map(Path::new),
    )
}

fn append_versioned_bins(root: &Path, bin_subpath: &str, append: &mut impl FnMut(PathBuf)) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut dirs: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .collect();
    dirs.sort_by_key(|entry| std::cmp::Reverse(entry.file_name()));
    for entry in dirs {
        append(entry.path().join(bin_subpath));
    }
}

fn command_with_path(
    program: impl AsRef<OsStr>,
    inherited: Option<&OsStr>,
    home: Option<&Path>,
) -> tokio::process::Command {
    let mut paths: Vec<PathBuf> = inherited
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .collect();
    let mut append = |path: PathBuf| {
        if !paths.contains(&path) {
            paths.push(path);
        }
    };
    if let Some(home) = home {
        for suffix in [
            "Library/pnpm/bin",
            "Library/pnpm",
            ".local/share/pnpm",
            ".volta/bin",
            ".local/share/mise/shims",
            ".asdf/shims",
            ".local/bin",
            ".gemini/bin",
            ".opencode/bin",
            ".bun/bin",
            ".npm-global/bin",
            ".yarn/bin",
            ".cargo/bin",
        ] {
            append(home.join(suffix));
        }
        append_versioned_bins(&home.join(".nvm/versions/node"), "bin", &mut append);
        append_versioned_bins(
            &home.join(".local/share/fnm/node-versions"),
            "installation/bin",
            &mut append,
        );
        append_versioned_bins(
            &home.join("Library/Application Support/fnm/node-versions"),
            "installation/bin",
            &mut append,
        );
        #[cfg(windows)]
        for suffix in [
            "AppData/Roaming/npm",
            "AppData/Local/Microsoft/WinGet/Links",
            "AppData/Local/agy/bin",
        ] {
            append(home.join(suffix));
        }
    }
    #[cfg(unix)]
    for path in [
        "/opt/homebrew/bin",
        "/opt/homebrew/sbin",
        "/usr/local/bin",
        "/usr/local/sbin",
        "/usr/bin",
        "/bin",
        "/usr/sbin",
        "/sbin",
    ] {
        append(PathBuf::from(path));
    }
    let mut command = tokio::process::Command::new(program);
    // Also supplies PATH to /usr/bin/env node shebangs used by npm CLIs.
    if let Ok(path) = std::env::join_paths(paths) {
        command.env("PATH", path);
    }
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn gui_path_finds_user_cli_and_its_env_shebang_runtime() {
        let root = std::env::temp_dir().join(format!("homai-cli-path-{}", uuid::Uuid::new_v4()));
        let bin = root.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        for (name, body) in [
            ("homai-fixture-runtime", "#!/bin/sh\nexec /bin/sh \"$@\"\n"),
            (
                "homai-fixture-cli",
                "#!/usr/bin/env homai-fixture-runtime\nprintf 'Homai CLI ready'\n",
            ),
        ] {
            let path = bin.join(name);
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let output = command_with_path(
            "homai-fixture-cli",
            Some(OsStr::new("/usr/bin:/bin")),
            Some(&root),
        )
        .output()
        .await
        .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"Homai CLI ready");
    }

    #[test]
    fn inherited_paths_keep_precedence_and_app_path_is_unchanged() {
        let before = std::env::var_os("PATH");
        let inherited = OsString::from("/custom/bin:/usr/bin");
        let command =
            command_with_path("codex", Some(&inherited), Some(Path::new("/example/home")));
        let path = command
            .as_std()
            .get_envs()
            .find(|(key, _)| *key == "PATH")
            .unwrap()
            .1
            .unwrap();
        let paths: Vec<_> = std::env::split_paths(path).collect();
        assert_eq!(
            &paths[..2],
            &[PathBuf::from("/custom/bin"), PathBuf::from("/usr/bin")]
        );
        assert!(paths.contains(&PathBuf::from("/example/home/.local/bin")));
        assert!(paths.contains(&PathBuf::from("/example/home/.gemini/bin")));
        assert!(paths.contains(&PathBuf::from("/example/home/.opencode/bin")));
        assert_eq!(
            paths
                .iter()
                .filter(|path| path.as_path() == Path::new("/usr/bin"))
                .count(),
            1
        );
        assert_eq!(std::env::var_os("PATH"), before);
    }

    #[tokio::test]
    async fn gui_path_finds_pnpm_and_versioned_nvm_executables() {
        let root = std::env::temp_dir().join(format!("homai-cli-nvm-{}", uuid::Uuid::new_v4()));
        let pnpm_bin = root.join("Library/pnpm/bin");
        let nvm_old = root.join(".nvm/versions/node/v20.11.0/bin");
        let nvm_new = root.join(".nvm/versions/node/v22.1.0/bin");
        std::fs::create_dir_all(&pnpm_bin).unwrap();
        std::fs::create_dir_all(&nvm_old).unwrap();
        std::fs::create_dir_all(&nvm_new).unwrap();
        for (dir, name, body) in [
            (&nvm_old, "homai-node-runtime", "#!/bin/sh\nprintf 'v20'\n"),
            (&nvm_new, "homai-node-runtime", "#!/bin/sh\nprintf 'v22'\n"),
            (
                &pnpm_bin,
                "homai-pnpm-cli",
                "#!/usr/bin/env homai-node-runtime\n",
            ),
        ] {
            let path = dir.join(name);
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let output = command_with_path(
            "homai-pnpm-cli",
            Some(OsStr::new("/usr/bin:/bin")),
            Some(&root),
        )
        .output()
        .await
        .unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"v22");
    }
}
