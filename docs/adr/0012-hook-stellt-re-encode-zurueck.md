# Der Hook stellt Dateien mit nötigem Re-Encode zurück

Braucht ein Import einen Video-Re-Encode, endete der Hook mit Code 6 und verwies auf den Manager. Sonarr und Radarr brechen dann den Import ab, die Datei bleibt im Download-Ordner, und der Manager arbeitet nur auf Mediatheken. Der Verweis führte ins Leere.

Deshalb antwortet der Hook in genau diesem Fall mit `[MoveStatus] DeferMove` und Exit 0: Die Anwendung übernimmt die unveränderte Datei selbst. Analyse-, FFmpeg- und sonstige Fehler sowie Blocker brechen den Import weiterhin ab. Das gilt für Radarr, Sonarr und Whisparr.

Ändert Vorbereiten im Manager den Dateinamen (etwa `.mkv` zu `.mp4`), fordert der Manager die Anwendung über ihre API auf, diesen Film oder diese Serie neu einzulesen. Das gilt für jedes solche Vorbereiten, nicht nur nach einem zurückgestellten Import.

- URL und API-Key-Datei je Anwendung stehen in der `config.toml`, nicht in der Datenbank. Ohne Eintrag liest der Manager nichts neu ein.
- Zugeordnet wird über den Ordnernamen, nicht über eine Abbildung von Host- auf Containerpfade. Ist der Treffer nicht eindeutig, unterbleibt das Neu-Einlesen mit einer Warnung.
- Ist eine konfigurierte Anwendung nicht erreichbar, wird gar nichts neu eingelesen, auch nicht in den erreichbaren: Die Eindeutigkeit steht dann nicht fest.
- Scheitert der Aufruf auch nach Wiederholungen, bleibt das Item erfolgreich und bekommt eine Warnung im Protokoll. Die Anwendung findet die Datei spätestens bei ihrem eigenen Refresh.
- „Original löschen“ gilt unverändert. Bleibt das Original liegen, verwendet die Anwendung weiter dieses.

Verworfen: Der Manager arbeitet im Download-Ordner und die Anwendung wiederholt den Import. Die Datei wäre nie unvorbereitet in der Mediathek, aber der Manager müsste Download-Ordner und den Wiederholungsrhythmus der Anwendung beherrschen.

Die Folge ist bewusst in Kauf genommen: Bis zum Re-Encode liegt eine nicht abspielbereite Datei in der Mediathek, und die Anwendung führt den Film als vorhanden.
