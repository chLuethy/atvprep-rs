# Rust-Port: Betrieb und Cutover

Der Manager ist noch nicht produktiv freigegeben. Er verwendet eine neue, separate Datenbank; eine Datenbank der früheren Implementierung wird beim Start zurückgewiesen.

## Installation und Update

### Installation und Update von GitHub

```bash
curl -fsSL https://raw.githubusercontent.com/chLuethy/atvprep-rs/main/scripts/install.sh | sudo sh
```

`scripts/install.sh` installiert die Binary nach `/usr/local/bin/atvprep` samt Verknüpfungen `atvprep-manager` und `atvprep-hook`, oder aktualisiert sie, wenn sie schon vorhanden ist (gleiche Version: „bereits aktuell“, Exitcode 0; ein Downgrade verweigert es). Es unterstützt Linux x86_64 und aarch64 und braucht `curl`, `ssh-keygen` und `sha256sum`.

Vertrauen: Das Skript selbst ist nicht vertrauenswürdig. Es führt nur eine Binary aus, deren signiertes Manifest gegen den Vertrauensschlüssel `/etc/atvprep/release.pub` verifiziert (Namespace `atvprep-release`) und deren SHA-256 zum Manifest passt. Fehlt die Datei, lädt das Skript den Schlüssel einmalig aus dem Release (Trust on first use, ADR 0003), zeigt den Fingerabdruck an und legt ihn root-eigen ab. Mit `ATVPREP_KEY_FINGERPRINT=SHA256:…` bricht es bei einem anderen Schlüssel ab. Spätere Läufe laden den Schlüssel nie wieder.

Servarr-Hook (einmalig je Anwendung; der Pfad endet auf `atvprep-hook` im `/config` des Containers):

```bash
curl -fsSL https://raw.githubusercontent.com/chLuethy/atvprep-rs/main/scripts/install.sh | sudo sh -s -- servarr sonarr /pfad/zu/sonarr-config/atvprep-hook
```

Der Pfad wird in `/etc/atvprep/hooks` eingetragen; jeder weitere Lauf aktualisiert zuerst die Binary und danach alle eingetragenen Hooks. Ein fehlgeschlagener Hook beendet den Lauf mit Exitcode 1, die Binary bleibt neu. Gehört das Verzeichnis des Hooks nicht root, installiert das Skript den Hook mit `setpriv` (util-linux) als dessen Eigentümer, weil `deploy servarr` nur in Verzeichnisse des Aufrufers oder von root schreibt. Das Verzeichnis darf für Gruppe und andere nicht beschreibbar sein.

Umgebungsvariablen: `ATVPREP_VERSION` (feste Version), `ATVPREP_DEST`, `ATVPREP_TRUSTED_KEY`, `ATVPREP_KEY_FINGERPRINT`, `ATVPREP_HOOKS`, `ATVPREP_HOST` und `ATVPREP_REPO`.

### Installation und Update vom Gitea-Spiegel

Der Spiegel liefert einen eigenen Download `install.sh` (ADR 0009). Wähle auf der [Gitea-Release-Seite](https://git.ch-luethy.ch/chl/atvprep-rs/releases) ein Release mit diesem Download und ersetze `vX.Y.Z` durch dessen Tag:

```bash
tag='vX.Y.Z'
installer="https://git.ch-luethy.ch/chl/atvprep-rs/releases/download/$tag/install.sh"
curl -fsSL "$installer" | sudo sh
```

Das Skript ermittelt standardmäßig über die Gitea-API das neueste Release und prüft dieselben signierten Release-Dateien wie der GitHub-Installer. Der Tag im Download-Pfad wählt nur das Installerskript; die Version der Binary lässt sich mit `ATVPREP_VERSION` festlegen. Ein ausdrücklich gesetztes `ATVPREP_HOST` überschreibt den Spiegel als Download-Quelle.

Neue Hooks richtet diese Variante nur für Sonarr und Radarr ein. Bereits eingetragene Hooks werden weiterhin aktualisiert.

```bash
curl -fsSL "$installer" | sudo sh -s -- servarr sonarr /pfad/zu/sonarr-config/atvprep-hook
```

Frühere Releases erhalten den Installer-Download nicht nachträglich. Releases bis 0.5.8 gibt es nur auf Gitea. Auf `mm` läuft ein Update der Binary produktiv nur im Releasefenster (unten); der Befehl ändert weder Gate noch Datenbank.

## Manuell und offline installieren

Die Binary benötigt für Medienarbeiten `ffmpeg`, `ffprobe`, `mp4info`, `mp4dump` und `MP4Box`.
macOS und Linux verwenden dieselben Multicall-Einstiegspunkte: `atvprep`, `atvprep-hook` und
`atvprep-manager`. Ein Symlink auf dieselbe Binary reicht für den jeweiligen Namen.
Release-Plattformen sind `linux-x86_64`, `linux-aarch64`, `macos-x86_64` und `macos-aarch64`;
das ist die Manifest-Allowlist, keine Aussage über abgeschlossene Tests aller Plattformen.
Veröffentlicht werden derzeit nur die Linux-Assets, der Einzeiler unterstützt macOS nicht.

Der unabhängig bereitgestellte öffentliche OpenSSH-Ed25519-Schlüssel muss dem lokalen Benutzer
oder root gehören. Schlüsseldatei und Installationsverzeichnis dürfen nicht durch Gruppe oder
andere Benutzer schreibbar sein. Der Signaturnamespace ist `atvprep-release`.

```bash
atvprep version
atvprep manager version
atvprep deploy install --manifest release.json --signature release.json.sig --trusted-key release.pub --asset-file release-binary --destination ./bin/atvprep
```

Manifest und Signatur können auch HTTPS-URLs sein. Ohne `--asset-file` lädt der Installer die
Manifest-URL des zur Maschine passenden Assets. Höchstens drei Redirects werden gefolgt, nur auf HTTPS ohne Zugangsdaten (GitHub leitet Release-Downloads um, ADR 0009). Signatur,
Plattform, Größe und SHA-256 werden vor Installation oder Start geprüft. Der Austausch ist atomar;
eine falsche Versionsausgabe stellt die vorherige Binary automatisch wieder her.
`update` verweigert gleiche/ältere Versionen; `rollback` erlaubt bewusst eine signierte ältere Version.

## Konfiguration und Start

Konfiguration und Credentials gehören in ein privates Verzeichnis, Dateimodus `0600`.
Den Master-Token in einer separaten geschützten Datei bereitstellen; niemals in Argumente oder
Browser-Storage schreiben. `approval_secret` ist ein separates, dauerhaftes Secret für manuelle
Prepare-Freigaben. Ein Wechsel entwertet noch wartende Freigaben.

```toml
[server]
bind_host = "127.0.0.1"
bind_port = 8765
allowed_origins = ["http://127.0.0.1:8765"]
[storage]
database_path = "/srv/atvprep-rust/manager.sqlite"
[library]
roots = ["/srv/media"]
[auth]
master_token_file = "/srv/atvprep-rust/master-token"
approval_secret = "REPLACE_WITH_A_PRIVATE_RANDOM_SECRET"
session_cookie_secure = false
[atvprep]
ffprobe = "/usr/bin/ffprobe"
```

Unsichere Cookies sind nur für Loopback-Erprobungen vorgesehen. Hinter HTTPS `session_cookie_secure`
aktivieren und die tatsächlichen Origins eintragen. Die Pfade im Beispiel sind eine Vorlage; die
tatsächlichen Pfade eines Hosts können abweichen (auf `mm` liegt die Datenbank am Altstandort
`/home/chl/.local/state/atvprep-rust/`). Pfade an die Maschine anpassen.

```bash
atvprep manager api --config config.toml
```

Die Weboberfläche ist in die Binary eingebettet (`frontend/dist` wird beim Bauen eingelesen; der Release-Build baut sie zuerst). `--web-dist VERZEICHNIS` oder ein `web_dist` neben der Binary hat Vorrang und ersetzt sie, etwa für eine abweichende Oberfläche. Eine Binary, die ohne gebautes Frontend kompiliert wurde, braucht eines dieser beiden.

Dieser Prozess startet API, Scanner, Executor und Wartung gemeinsam. Ein separater Worker wird nicht benötigt. SIGINT/SIGTERM beendet Dienst und Worker kontrolliert. `/api/health/live`
meldet den laufenden HTTP-Dienst; `/api/health/ready` prüft SPA, Worker, Datenbank und offenes Gate.
Während Wartung liefert Readiness absichtlich 503. `/api/v1/version` nennt die ausgelieferte Version.

### Neu einlesen (optional)

Ändert Vorbereiten den Dateinamen (`.mkv` wird zu `.mp4` und das Original wird gelöscht), kann der Manager Radarr, Sonarr oder Whisparr v3 auffordern, genau diesen Film oder diese Serie neu einzulesen (ADR 0012). Dafür in die `config.toml` je verwendeter Anwendung einen Abschnitt eintragen:

```toml
[radarr]
url = "http://127.0.0.1:7878"
api_key_file = "/srv/atvprep-rust/radarr-api-key"

[sonarr]
url = "http://127.0.0.1:8989"
api_key_file = "/srv/atvprep-rust/sonarr-api-key"

[whisparr]
url = "http://127.0.0.1:6969"
api_key_file = "/srv/atvprep-rust/whisparr-api-key"
```

- `url` ist die Adresse der Anwendung, bei Bedarf mit ihrer URL-Basis (`http://host:7878/radarr`). `http` ist für das lokale Netz zulässig; Zugangsdaten in der URL sind es nicht.
- `api_key_file` enthält nur den API-Key (in jeder Anwendung unter *Settings → General → Security*). Die Datei gehört dem Dienstkonto, Modus `0600`. Der Key steht weder in der Datenbank noch in Protokollen.
- Beide Angaben gehören zusammen. Fehlt eine, ist die Datei unlesbar oder leer oder die URL ungültig, startet der Manager nicht und nennt den Grund. Änderungen wirken nach einem Neustart.
- Die Abschnitte sind unabhängig voneinander; ohne Abschnitt wird die jeweilige Anwendung nicht angesprochen.

Zugeordnet wird über den Ordnernamen: Der Ordner direkt unter der Mediathek muss so heissen wie der Ordner genau eines Films oder einer Serie in allen eingetragenen Anwendungen zusammen; bei Serien ist das der Serienordner, nicht der Staffelordner. Kennen zwei Anwendungen (oder eine zweimal) denselben Ordnernamen, ist der Treffer mehrdeutig und niemand wird aufgefordert. Ist eine eingetragene Anwendung nicht erreichbar, wird ebenfalls nichts neu eingelesen, weil die Eindeutigkeit dann nicht feststeht. Pfade zwischen Host und Container werden nicht abgebildet. Ob neu eingelesen wurde oder warum nicht (Original behalten, Name unverändert, kein oder mehrdeutiger Treffer, Anwendung nicht erreichbar oder ablehnend), steht am Ende des Item-Protokolls. Ein Fehlschlag ändert nichts am Erfolg des Items; die Anwendung findet die Datei spätestens bei ihrem eigenen Refresh.

Whisparr v3 legt in der Voreinstellung verschachtelte Ordner an (`scenes/<Network>/<Studio>/<Szene>`, `movies/<Network>/<Studio>/<Film>`). Zugeordnet wird nur, wenn der Ordner des Eintrags direkt unter der Mediathek liegt, die Mediathek im Manager also den Studio-Ordner bezeichnet oder das Ordnerformat in Whisparr flach ist. Sonst steht „no entry for the folder“ im Item-Protokoll.

## Servarr-Hook

Die Rust-Integration verwendet einen direkt installierten signierten Hook statt eines Python-venv-Runtime-Markers. Auf dem Zielsystem beziehungsweise im Zielcontainer ausführen:

```bash
atvprep deploy servarr --application sonarr --manifest release.json --signature release.json.sig --trusted-key release.pub --asset-file release-binary --destination /config/atvprep-hook
```

`--application` akzeptiert `sonarr`, `radarr` oder `whisparr`. Der Zielname muss `atvprep-hook` sein; im Servarr-Custom-Script-Feld diesen stabilen Pfad eintragen. Der Prozess muss zur Asset-Plattform passen und Schreibrecht auf das geschützte Zielverzeichnis besitzen. Identische verifizierte Bytes werden nicht erneut ausgetauscht; gleiche Version mit anderen Bytes und Downgrades werden abgelehnt. Updates laufen atomar und unter einer OS-Sperre. Nach einem Wechsel benötigt der nächste Hook-Aufruf keinen Container-Neustart.

Bestehende Installationen bleiben während der Erprobung erhalten. Bei einem separaten Rust-Container kann alternativ der mitgelieferte Hook `/usr/local/bin/atvprep-hook` mit einem Image-Update gewechselt werden. Ein Hook-Aufruf ohne Medienargumente endet erwartungsgemäß mit Exitcode 2; `--version` liefert die Release-Version.

### Zurückgestellter Import

Der Hook kodiert beim Import höchstens Audio, nie Video. Braucht eine Datei einen Video-Re-Encode, ändert er nichts, schreibt `[MoveStatus] DeferMove` ohne `[MediaFile]`-Zeile auf stdout und endet mit Exitcode 0 (ADR 0012). Sonarr, Radarr oder Whisparr übernehmen die unveränderte Datei dann selbst, mit der gewohnten Benennung und Übertragungsart. Im Log der Anwendung steht, dass die Datei unverändert importiert wird. Danach bereitet man sie im Manager vor: Nach dem nächsten Scan erscheint sie unter „Kodierbedarf Video“, und „Audio und Video kodieren“ macht sie abspielbereit. Bis dahin führt die Anwendung sie als vorhanden, obwohl sie noch nicht abspielbereit ist.

Alle anderen Fehlschläge brechen den Import ab: Exitcode 3 (Analyse), 4 (sonstiger Fehler, auch wenn die Antwort an die Anwendung nicht geschrieben werden kann), 5 (FFmpeg), 6 (Blocker in der Ausgabe); 2 bei falschem Aufruf.

### Servarr-Images (`docker/`)

**Reihenfolge beim Update:** Zuerst das Servarr-Image mit MP4Box bauen und einsetzen, dann (oder im selben Schritt) den Hook per `deploy servarr` aktualisieren. Ein neuer Hook in einem Image ohne MP4Box warnt nur und liefert die Datei mit ffmpegs kurzen Chunks aus; der manuelle Vorbereiten-Auftrag im Manager scheitert dort mit dem Fehler `mp4box` (ADR 0010).

`docker/Dockerfile` baut aus einem Rezept das Image für Sonarr, Radarr und Whisparr v3: ein eigenes FFmpeg mit `libx265`, `libdav1d`, `libopus`, `libvorbis` und `libchromaprint` (Muxer `chromaprint`), Bento4 (`mp4info`, `mp4dump`), GPAC (`MP4Box`, schreibt die Zieldatei mit Chunks von rund 0,5 s um, siehe ADR 0010), `mediainfo` und `mkvtoolnix`. Das Rezept fügt weder Python noch uv hinzu (die Whisparr-Basis bringt ein eigenes `python3` mit); die atvprep-Binary gehört nicht ins Image, sondern kommt wie oben per `deploy servarr` ins `/config`-Volume. FFmpeg, Bento4 und GPAC werden aus dem Quellcode gegen gepinnte SHA-256-Werte gebaut. Chromaprint braucht `chromaprint-dev` im Builder und `chromaprint-libs` (zieht `fftw-double-libs` nach) im Zielimage.

`docker/bases.env` pinnt je Anwendung Basis-Image (Tag **und** Digest) und deren Alpine-Version; der Builder nutzt dieselbe Alpine-Version wie die Basis. `docker/build-image.sh --tag TAG [--platform PLATTFORM]` baut alle drei Images als `atvprep-sonarr:TAG`, `atvprep-radarr:TAG` und `atvprep-whisparr:TAG` (`--tag` ist Pflicht, z. B. `--tag 0.2`) und prüft Chromaprint (Fingerprint eines Testtons), `libx265`, Bento4, MP4Box, mediainfo, mkvmerge und dass uv fehlt. Ein Basis-Update ist eine bewusste Änderung der Datei, gefolgt von Neubau und Smoke-Test. Whisparr migriert beim ersten Start auf einer neueren Version unter Umständen seine Datenbank: vorher dessen `/config` sichern.

## Backup und Releasefenster

Vor Ausführung sämtliche API-/Worker-Dienste und Servarr-Imports anhalten. Das lokale CLI muss
unter dem Eigentümer der Rust-Datenbank laufen. Ein frisches privates Backup-Verzeichnis anlegen.
Der folgende Befehl validiert standardmäßig nur; er schreibt weder Backup noch Journal oder Gate.

```bash
atvprep deploy release-window --database manager.sqlite --backup-dir backup --manifest release.json --signature release.json.sig --trusted-key release.pub --asset-file release-binary --destination ./bin/atvprep
```

Zur tatsächlichen Ausführung dieselben Argumente mit `--execute --services-stopped --imports-stopped`
verwenden. `--drain-timeout` begrenzt das Warten auf offene Arbeit (Standard 60 Sekunden).
Die neue Binary wird verifiziert und gestaged, dann das Gate geschlossen, offene Arbeit drainiert,
ein SQLite-Online-Backup mit Integritäts- und Tabellenzählungsprüfung erstellt und die Offline-Migration
unter Generation-CAS begonnen. Die signierte neue Binary führt `manager migrate` aus. Nach Aktivierung
wird die Migration beendet; das Gate bleibt **geschlossen**. Das JSON-Ergebnis enthält Generation,
Ausführungsstatus und Backup-Status. Exitcode 2 bedeutet Drain-Timeout, andere Fehler 1.

`backup/manager-backup.sqlite` ist die abgeschlossene Sicherung; `backup/window.jsonl` ist ein nach
jedem Schritt synchronisiertes Journal. Bei Fehlern bleiben Gate und Journal erhalten. Kein blinder
Retry: Journal und Gate prüfen, Fehler beheben und für einen neuen Versuch ein frisches
Backup-Verzeichnis verwenden. Es gibt keinen automatischen Schema-Downgrade und keine automatische
Wiederaufnahme eines fehlgeschlagenen Fensters.

```bash
atvprep deploy gate status --database manager.sqlite
atvprep deploy gate permits --database manager.sqlite
atvprep deploy gate history --database manager.sqlite
atvprep deploy gate reap-permits --database manager.sqlite
```

Reaping entfernt nur nachweislich beendete lokale Prozessidentitäten. Unbekannte Identitäten bleiben
stehen; ein bewusstes `abandon-permit` verlangt Permit-ID und Begründung bei geschlossenem Gate.
Nach geprüftem Release und Betreiberabnahme das Gate mit der **aktuellen** Generation öffnen:

```bash
atvprep deploy gate open --database manager.sqlite --generation 4
```

Die Zahl ist ein Beispiel, kein fester Wert. Bei fehlgeschlagener Offline-Migration zunächst Ursache
und Schema prüfen; `finish-migration` ist keine pauschale Fehlerquittierung.

### Optional: Datenbankdatei verkleinern (`VACUUM`)

Die Aufbewahrung löscht abgelaufene Ereignisse (Einstellung `event_retention_days`, Standard sieben Tage, gilt beim Anlegen eines Ereignisses), die Datei schrumpft dadurch nicht. Ein einmaliges
`VACUUM` gibt den Platz frei. Es gehört ins Releasefenster, bei gestopptem Dienst (alle API-/Worker-
Dienste und Servarr-Imports angehalten) und erst nach dem erfolgreichen Backup:

```bash
sqlite3 manager.sqlite 'VACUUM;'
```

Platzbedarf: `VACUUM` baut die Datenbank neu auf und braucht dafür etwa die Grösse der Datenbank
zusätzlich frei (im Verzeichnis der Datenbank und im temporären Verzeichnis). Das Eigentümer- und
Dateimodus-Verhalten der Datei bleibt erhalten, wenn der Befehl unter dem Eigentümer der Datenbank
läuft. Der Schritt ist optional und einmalig, nicht Teil jedes Releases.

## Rollback und Nachweise

```bash
atvprep deploy rollback --manifest previous.json --signature previous.json.sig --trusted-key release.pub --asset-file previous-binary --destination ./bin/atvprep
```

Dienste und Imports vorher stoppen, Gate geschlossen halten. Ein Binary-Rollback setzt das Schema
nicht zurück. Eine Datenbank-Rücksicherung nur offline nach Prüfung der Schema-Kompatibilität
vornehmen; SQLite-WAL/SHM-Dateien dürfen nicht zu einer anderen Sicherung gehören.

**Zeitpläne und Rückfall:** Das Schema ist seit dem Release mit den Zeitplänen (Schema-Version 1 auf 6,
Migrationen 0002 bis 0006) **nicht abwärtskompatibel**. Eine ältere Binary verweigert die Datenbank,
weil deren `user_version` neuer ist als sie kennt; die Altspalten `days_mask` und `time_of_day` ändern
daran nichts, und 0003 baut `schedules` mit einer erweiterten CHECK-Bedingung neu auf. Ein Rückfall
auf eine Binary vor diesem Release verlangt deshalb die Wiederherstellung der Datenbank-Sicherung vor
dem Release (siehe Glossar „Rückfall“); Daten seit dem Releasefenster gehen dabei verloren.

```bash
CARGO_TARGET_DIR=/private/tmp/atvprep-target ./rust/check.sh
```

Die Rust-Tests prüfen unter anderem CLI, Hook und Deployment. Container-Smoke-Tests sind in der Release-Anleitung beschrieben.

Produktiver Cutover benötigen eine gesondert
dokumentierte Betreiberentscheidung. Die technische Suite erteilt diese Freigabe nicht.
