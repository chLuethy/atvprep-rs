# Rust-Workspace

`./rust/check.sh` prüft Formatierung, Clippy, Tests und Abhängigkeiten. `cargo test --locked --workspace --manifest-path rust/Cargo.toml` führt die Tests mit den eingecheckten Referenzdaten aus. Die Prozess-Tests für Installer und Spiegel setzen unter anderem Git, `jq`, `ssh-keygen` und `sha256sum` voraus; sie verwenden lokale Testdaten und benötigen keine Zugangsdaten. Weitere Hinweise stehen im [README](../README.md) und in der [Betriebsanleitung](../DEPLOYMENT.md).
