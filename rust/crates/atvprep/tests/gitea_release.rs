use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs::{self, File},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn render(tag: &str) -> Vec<u8> {
    success(
        Command::new("sh")
            .arg(root().join("scripts/render-gitea-installer.sh"))
            .arg(tag)
            .stdin(File::open(root().join("scripts/install.sh")).unwrap())
            .output()
            .unwrap(),
    )
}

#[test]
fn gitea_installer_does_not_mention_whisparr() {
    let script = String::from_utf8(render("v1.2.3")).unwrap();
    assert!(script.starts_with("#!/bin/sh\n"));
    assert!(!script.to_ascii_lowercase().contains("whisparr"));
}

fn executable(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn fixture_path(bin: &Path) -> std::ffi::OsString {
    std::env::join_paths(
        std::iter::once(bin.to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap()
}

fn signing_key(directory: &Path) -> PathBuf {
    let key = directory.join("trusted");
    success(
        Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&key)
            .output()
            .unwrap(),
    );
    key
}

fn write_signed_release(dir: &Path, version: &str, key: &Path, assets: &[(&str, &[u8])]) {
    fs::create_dir_all(dir).unwrap();
    let entries: Vec<_> = assets
        .iter()
        .map(|(platform, bytes)| {
            fs::write(dir.join(format!("atvprep-{platform}")), bytes).unwrap();
            json!({"platform":platform,"url":"https://unused.invalid/atvprep",
                   "sha256":format!("{:x}",Sha256::digest(bytes)),"size":bytes.len()})
        })
        .collect();
    let manifest = dir.join("release.json");
    fs::write(
        &manifest,
        serde_json::to_vec_pretty(&json!({"version":version,"assets":entries})).unwrap(),
    )
    .unwrap();
    success(
        Command::new("ssh-keygen")
            .args(["-Y", "sign", "-f"])
            .arg(key)
            .args(["-n", "atvprep-release"])
            .arg(&manifest)
            .output()
            .unwrap(),
    );
    fs::copy(key.with_extension("pub"), dir.join("release.pub")).unwrap();
}

struct Mirror {
    dir: tempfile::TempDir,
    key: PathBuf,
}

impl Mirror {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let key = signing_key(dir.path());
        for name in ["source/scripts", "bin", "gitea"] {
            fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        let mirror = Self { dir, key };
        mirror.git("source", &["init", "-q"]);
        mirror.git(".", &["init", "-q", "--bare", "mirror.git"]);
        fs::copy(
            root().join("scripts/mirror-release.sh"),
            mirror.path("source/scripts/mirror-release.sh"),
        )
        .unwrap();
        executable(
            &mirror.path("bin/curl"),
            include_str!("release_fixtures/gitea_curl.sh"),
        );
        mirror
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn git(&self, dir: &str, args: &[&str]) -> String {
        let output = success(
            Command::new("git")
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .current_dir(self.path(dir))
                .args(args)
                .output()
                .unwrap(),
        );
        String::from_utf8(output).unwrap().trim().to_owned()
    }

    fn tag(&self, version: &str, installer: bool) {
        write_signed_release(
            &self.path(&format!("assets-{version}")),
            version,
            &self.key,
            &[
                ("linux-x86_64", b"x86 fixture"),
                ("linux-aarch64", b"arm fixture"),
            ],
        );
        let release = self.path("source/release");
        fs::create_dir_all(&release).unwrap();
        for name in ["release.json", "release.json.sig", "release.pub"] {
            fs::copy(
                self.path(&format!("assets-{version}/{name}")),
                release.join(name),
            )
            .unwrap();
        }
        if installer {
            for name in ["install.sh", "render-gitea-installer.sh"] {
                fs::copy(
                    root().join("scripts").join(name),
                    self.path("source/scripts").join(name),
                )
                .unwrap();
            }
        } else {
            match fs::remove_file(self.path("source/scripts/render-gitea-installer.sh")) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(error) => panic!("{error}"),
            }
            fs::write(
                self.path("source/scripts/install.sh"),
                "#!/bin/sh\n# Historical installer\n",
            )
            .unwrap();
        }
        self.git("source", &["add", "release", "scripts"]);
        self.git("source", &["commit", "-qm", "Release-Fixture"]);
        self.git("source", &["tag", &format!("v{version}")]);
    }

    fn is_draft(&self, version: &str) -> bool {
        let metadata = self.path(&format!("gitea/v{version}/release.json"));
        serde_json::from_slice::<serde_json::Value>(&fs::read(metadata).unwrap()).unwrap()["draft"]
            .as_bool()
            .unwrap()
    }

    fn run(&self, version: &str) -> Command {
        let mut command = Command::new("bash");
        command
            .arg(self.path("source/scripts/mirror-release.sh"))
            .arg(self.path(&format!("assets-{version}")))
            .env("PATH", fixture_path(&self.path("bin")))
            .env("FAKE_GITEA", self.path("gitea"))
            .env_remove("DROP_RELEASE_FILE")
            .env_remove("CORRUPT_DOWNLOAD")
            .env("GITEA_TOKEN", "fixture")
            .env("GITEA_URL", "https://mirror.invalid")
            .env("GITEA_REPO", "chl/atvprep-rs")
            .env("RELEASE_VERSION", version)
            .env(
                "RELEASE_TRUSTED_KEY",
                fs::read_to_string(self.key.with_extension("pub"))
                    .unwrap()
                    .trim(),
            )
            .env("GIT_CONFIG_COUNT", "1")
            .env(
                "GIT_CONFIG_KEY_0",
                format!("url.{}.insteadOf", self.path("mirror.git").display()),
            )
            .env(
                "GIT_CONFIG_VALUE_0",
                "https://oauth2:fixture@mirror.invalid/chl/atvprep-rs.git",
            )
            .env("GIT_ALLOW_PROTOCOL", "file");
        command
    }
}

#[test]
fn mirror_publishes_the_installer_from_the_tag_and_repeats_without_writes() {
    let mirror = Mirror::new();
    mirror.tag("1.2.3", true);
    for name in ["install.sh", "render-gitea-installer.sh"] {
        fs::write(
            mirror.path("source/scripts").join(name),
            "not the tagged file\n",
        )
        .unwrap();
    }
    success(mirror.run("1.2.3").output().unwrap());
    let public = mirror.path("gitea/v1.2.3/assets");
    assert_eq!(
        fs::read(public.join("install.sh")).unwrap(),
        render("v1.2.3")
    );
    assert_eq!(fs::read_dir(&public).unwrap().count(), 6);
    assert_eq!(
        mirror.git("mirror.git", &["rev-parse", "main", "v1.2.3"]),
        mirror.git("source", &["rev-parse", "v1.2.3", "v1.2.3"]),
    );
    let writes = fs::read(mirror.path("gitea/writes")).unwrap();
    success(mirror.run("1.2.3").output().unwrap());
    let corrupt = mirror
        .run("1.2.3")
        .env("CORRUPT_DOWNLOAD", "install.sh")
        .output()
        .unwrap();
    assert!(!corrupt.status.success());
    assert_eq!(fs::read(mirror.path("gitea/writes")).unwrap(), writes);
}

#[test]
fn historical_remirror_leaves_the_release_and_newer_main_unchanged() {
    let mirror = Mirror::new();
    mirror.tag("1.2.2", false);
    success(mirror.run("1.2.2").output().unwrap());
    mirror.tag("1.2.3", true);
    success(mirror.run("1.2.3").output().unwrap());
    let writes = fs::read(mirror.path("gitea/writes")).unwrap();
    let head = mirror.git("mirror.git", &["rev-parse", "main"]);
    success(mirror.run("1.2.2").output().unwrap());
    assert_eq!(fs::read(mirror.path("gitea/writes")).unwrap(), writes);
    assert_eq!(mirror.git("mirror.git", &["rev-parse", "main"]), head);
    assert_eq!(
        fs::read_dir(mirror.path("gitea/v1.2.2/assets"))
            .unwrap()
            .count(),
        5
    );
}

#[test]
fn historical_remirror_replaces_an_unpublished_draft_without_adding_an_installer() {
    let mirror = Mirror::new();
    mirror.tag("1.2.2", false);
    let incomplete = mirror
        .run("1.2.2")
        .env("DROP_RELEASE_FILE", "release.pub")
        .output()
        .unwrap();
    assert!(!incomplete.status.success());
    assert!(mirror.is_draft("1.2.2"));
    let public = mirror.path("gitea/v1.2.2/assets");
    assert!(!public.join("release.pub").exists());

    success(mirror.run("1.2.2").output().unwrap());
    let writes = fs::read_to_string(mirror.path("gitea/writes")).unwrap();
    assert!(writes.lines().any(|line| line.starts_with("DELETE ")));
    assert!(!mirror.is_draft("1.2.2"));
    assert_eq!(fs::read_dir(&public).unwrap().count(), 5);
    assert!(public.join("release.pub").is_file());
    assert!(!public.join("install.sh").exists());
}

#[test]
fn mirror_refuses_an_incomplete_draft_and_detects_corrupted_public_bytes() {
    let mirror = Mirror::new();
    mirror.tag("1.2.3", true);
    let run = |key, value| mirror.run("1.2.3").env(key, value).output().unwrap();
    assert!(!run("DROP_RELEASE_FILE", "install.sh").status.success());
    assert!(mirror.is_draft("1.2.3"));
    let corrupt = run("CORRUPT_DOWNLOAD", "install.sh");
    assert!(!corrupt.status.success());
    assert!(
        !mirror.is_draft("1.2.3"),
        "comparison must read the public download after publication"
    );
    success(mirror.run("1.2.3").output().unwrap());
}

struct Installer {
    dir: tempfile::TempDir,
    gitea: PathBuf,
    release: PathBuf,
    dest: PathBuf,
    hooks: PathBuf,
}

impl Installer {
    fn new() -> Self {
        let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let path = dir.path();
        let key = signing_key(path);
        let release = path.join("release");
        // The deployment CLI checks --version with a clean environment.
        let script = concat!(
            "#!/bin/sh\n",
            "if [ \"${1:-}\" = --version ]; then\n",
            "    printf '%s\\n' 'atvprep ",
            env!("CARGO_PKG_VERSION"),
            "'\n",
            "    exit 0\n",
            "fi\n",
            "exec \"${FIXTURE_ATVPREP:?}\" \"$@\"\n",
        );
        let arch = std::env::consts::ARCH;
        let linux_platform = format!("linux-{arch}");
        let native_platform = format!("{}-{arch}", std::env::consts::OS);
        let mut assets = vec![(linux_platform.as_str(), script.as_bytes())];
        if cfg!(target_os = "macos") {
            assets.push((native_platform.as_str(), script.as_bytes()));
        }
        write_signed_release(&release, env!("CARGO_PKG_VERSION"), &key, &assets);
        let bin = path.join("bin");
        fs::create_dir(&bin).unwrap();
        executable(
            &bin.join("curl"),
            r#"#!/bin/sh
set -eu
[ "$#" -eq 8 ] && [ "$6" = -o ]
case "$8" in
    "$EXPECTED_LATEST") printf '{"tag_name":"%s"}\n' "$FIXTURE_TAG" > "$7" ;;
    "$EXPECTED_DOWNLOAD/"*) cp "$FIXTURE_RELEASE/${8##*/}" "$7" ;;
    *) echo "unexpected download: $8" >&2; exit 2 ;;
esac
"#,
        );
        if cfg!(target_os = "macos") {
            // The installer expects Linux, but the deployment CLI checks the native platform.
            executable(
                &bin.join("uname"),
                &format!(
                    "#!/bin/sh\ncase $1 in -s) echo Linux;; -m) echo {arch};; *) exit 2;; esac\n"
                ),
            );
            executable(
                &bin.join("stat"),
                "#!/bin/sh\n[ \"$1\" = -c ] || exit 2\nexec /usr/bin/stat -f \"$2\" \"$3\"\n",
            );
        }
        let gitea = path.join("install.sh");
        fs::write(&gitea, render(&format!("v{}", env!("CARGO_PKG_VERSION")))).unwrap();
        Self {
            gitea,
            release,
            dest: path.join("local/atvprep"),
            hooks: path.join("etc/hooks"),
            dir,
        }
    }

    fn command(&self, script: &Path, latest: &str, downloads: &str) -> Command {
        let mut command = Command::new("sh");
        command
            .arg(script)
            .env("PATH", fixture_path(&self.dir.path().join("bin")))
            .env("TMPDIR", self.dir.path())
            .env("ATVPREP_ALLOW_NONROOT", "1")
            .env("ATVPREP_DEST", &self.dest)
            .env("ATVPREP_HOOKS", &self.hooks)
            .env(
                "ATVPREP_TRUSTED_KEY",
                self.dir.path().join("etc/release.pub"),
            )
            .env("EXPECTED_LATEST", latest)
            .env(
                "EXPECTED_DOWNLOAD",
                format!(
                    "{downloads}/releases/download/v{}",
                    env!("CARGO_PKG_VERSION")
                ),
            )
            .env("FIXTURE_TAG", format!("v{}", env!("CARGO_PKG_VERSION")))
            .env("FIXTURE_RELEASE", &self.release)
            .env("FIXTURE_ATVPREP", env!("CARGO_BIN_EXE_atvprep"));
        for variable in [
            "ATVPREP_HOST",
            "ATVPREP_REPO",
            "ATVPREP_VERSION",
            "ATVPREP_KEY_FINGERPRINT",
        ] {
            command.env_remove(variable);
        }
        command
    }

    fn gitea(&self) -> Command {
        self.command(
            &self.gitea,
            "https://git.ch-luethy.ch/api/v1/repos/chl/atvprep-rs/releases/latest",
            "https://git.ch-luethy.ch/chl/atvprep-rs",
        )
    }

    fn hook_path(&self, application: &str) -> PathBuf {
        let dir = self.dir.path().join(application);
        fs::create_dir(&dir).unwrap();
        dir.join("atvprep-hook")
    }
}

#[test]
fn gitea_installer_uses_the_mirror_and_prints_the_versioned_installer_download() {
    let fixture = Installer::new();
    let output = String::from_utf8(success(fixture.gitea().output().unwrap())).unwrap();
    assert!(fixture.dest.is_file());
    assert!(output.contains(&format!(
        "curl -fsSL https://git.ch-luethy.ch/chl/atvprep-rs/releases/download/v{}/install.sh | sudo sh -s -- servarr sonarr",
        env!("CARGO_PKG_VERSION")
    )));
}

#[test]
fn installer_honors_an_explicit_host_and_repository() {
    let fixture = Installer::new();
    success(
        fixture
            .command(
                &fixture.gitea,
                "https://other.invalid/api/v1/repos/local/project/releases/latest",
                "https://other.invalid/local/project",
            )
            .env("ATVPREP_HOST", "https://other.invalid/")
            .env("ATVPREP_REPO", "local/project")
            .output()
            .unwrap(),
    );
    assert!(fixture.dest.is_file());
}

#[test]
fn gitea_installer_registers_sonarr_and_radarr_but_only_updates_existing_whisparr_hooks() {
    let fixture = Installer::new();
    let mut expected = String::new();
    for application in ["sonarr", "radarr"] {
        let hook = fixture.hook_path(application);
        success(
            fixture
                .gitea()
                .args(["servarr", application])
                .arg(&hook)
                .output()
                .unwrap(),
        );
        assert_eq!(fs::read(&hook).unwrap(), fs::read(&fixture.dest).unwrap());
        writeln!(expected, "{application} {}", hook.display()).unwrap();
        assert_eq!(fs::read_to_string(&fixture.hooks).unwrap(), expected);
    }
    let hook = fixture.hook_path("whisparr");
    let refusal = fixture
        .gitea()
        .args(["servarr", "whisparr"])
        .arg(&hook)
        .output()
        .unwrap();
    assert!(!refusal.status.success());
    assert!(String::from_utf8_lossy(&refusal.stderr).contains("unbekannte Anwendung"));
    assert!(!hook.exists());
    assert_eq!(fs::read_to_string(&fixture.hooks).unwrap(), expected);

    let github = root().join("scripts/install.sh");
    success(
        fixture
            .command(
                &github,
                "https://api.github.com/repos/chLuethy/atvprep-rs/releases/latest",
                "https://github.com/chLuethy/atvprep-rs",
            )
            .args(["servarr", "whisparr"])
            .arg(&hook)
            .output()
            .unwrap(),
    );
    writeln!(expected, "whisparr {}", hook.display()).unwrap();
    assert_eq!(fs::read_to_string(&fixture.hooks).unwrap(), expected);
    assert_eq!(fs::read(&hook).unwrap(), fs::read(&fixture.dest).unwrap());

    executable(&hook, "#!/bin/sh\necho 'atvprep-hook 0.0.1'\n");
    success(fixture.gitea().output().unwrap());
    assert_eq!(fs::read(&hook).unwrap(), fs::read(&fixture.dest).unwrap());
    assert_eq!(fs::read_to_string(&fixture.hooks).unwrap(), expected);
}

#[test]
fn gitea_installer_refuses_tampered_manifest_or_binary() {
    let fixture = Installer::new();
    let manifest = fixture.release.join("release.json");
    let original = fs::read(&manifest).unwrap();
    let mut tampered = original.clone();
    tampered.push(b'\n');
    fs::write(&manifest, tampered).unwrap();
    let output = fixture.gitea().output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Signatur des Manifests ist ungültig")
    );
    assert!(!fixture.dest.exists());
    assert!(!fixture.dir.path().join("etc/release.pub").exists());

    fs::write(&manifest, original).unwrap();
    for file in fs::read_dir(&fixture.release).unwrap().flatten() {
        if file.file_name().to_string_lossy().starts_with("atvprep-") {
            fs::write(file.path(), b"tampered binary").unwrap();
        }
    }
    let output = fixture.gitea().output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("SHA-256 des Downloads"));
    assert!(!fixture.dest.exists());
}
