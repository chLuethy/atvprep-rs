# atvprep

atvprep bereitet Medien für Apple TV auf und bietet einen Manager mit Weboberfläche. Dieses Repository enthält die Rust-Implementierung, das Webfrontend und den Servarr-Hook. Für Betrieb, Build und Hook wird keine Python-Laufzeit benötigt.

Der Manager verwendet eine eigene SQLite-Datenbank. Eine Datenbank der früheren Implementierung kann nicht übernommen werden. Der produktive Einsatz und die Zielplattformen müssen vor der Umstellung separat abgenommen werden.

## Installieren und aktualisieren

Der Installer installiert oder aktualisiert die neueste signierte Version auf Linux (x86_64 oder aarch64) nach `/usr/local/bin`. Wähle den Installationsweg für die gewünschte Download-Quelle:

- **Gitea-Spiegel:** `install.sh` aus dem [neuesten Gitea-Release](https://git.ch-luethy.ch/chl/atvprep-rs/releases/latest) verwenden. Der Aufruf steht unter [Installation und Update vom Gitea-Spiegel](DEPLOYMENT.md#installation-und-update-vom-gitea-spiegel).
- **GitHub:** Den Einzeiler unter [Installation und Update von GitHub](DEPLOYMENT.md#installation-und-update-von-github) verwenden.

Beim ersten Lauf zeigt der Installer den Fingerabdruck des Vertrauensschlüssels an und legt diesen unter `/etc/atvprep/release.pub` ab; den Fingerabdruck mit dem ausserhalb von GitHub und Gitea notierten vergleichen oder vorab mit `ATVPREP_KEY_FINGERPRINT=SHA256:…` festlegen. Das Skript prüft Signatur und SHA-256, bevor es etwas ausführt. Auf `mm` produktiv nur im Releasefenster, siehe [DEPLOYMENT.md](DEPLOYMENT.md), dort auch Servarr-Hook, Optionen und manuelle Installation.

## Voraussetzungen für den Eigenbau

Rust gemäß `rust/rust-toolchain.toml`, Node.js 22 mit npm sowie für die Medienverarbeitung `ffmpeg`, `ffprobe`, `mp4info` und `mp4dump` (Bento4) sowie `MP4Box` (GPAC). Für die vollständige Rust-Prüfung ist außerdem `cargo-deny` erforderlich.

```sh
git config core.hooksPath .githooks   # einmal pro Klon: prüft Commit-Betreffs
./scripts/check-all.sh                # Rust, Frontend und E2E; --no-e2e lässt die Journeys aus
```

`./rust/check.sh` prüft nur den Rust-Teil; die CI führt dasselbe Skript aus.

Die Tests verwenden eingecheckte Referenzdaten und benötigen kein zusätzliches Oracle. Die Binary wird mit `cargo build --locked --release --manifest-path rust/Cargo.toml -p atvprep` gebaut. `atvprep`, `atvprep-manager` und `atvprep-hook` sind Einstiegspunkte derselben ausführbaren Datei; für die Aliasnamen genügt ein Symlink.

Installation, Konfiguration, Servarr und Releasefenster stehen in [DEPLOYMENT.md](DEPLOYMENT.md). Der Container- und Multiarch-Build ist in [rust/release/README.md](rust/release/README.md) beschrieben.
