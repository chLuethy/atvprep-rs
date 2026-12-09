# Das Log-Ereignis ist nur ein Hinweis, der Text liegt im Log-Tail

Auf `mm` machten die `job.log`-Ereignisse nach zwei Wochen Betrieb 518 MB von 870 MB der Datenbank aus (222k Zeilen zu je bis zu 8 KB). Jeder Schreibvorgang während eines Vorbereitens legte neben dem Log-Tail des Items eine zweite Textkopie als Ereignis ab, mindestens alle 250 ms. Das trieb Grösse, Schreiblast (gemessen 8,5 TB in 12 Tagen) und die Scans über `events`.

Das `job.log`-Ereignis trägt jetzt nur noch einen Hinweis (das Item, rund 100 Byte). Den Text liest der Publisher beim Verteilen aus dem Log-Tail des Items; er fasst die Hinweise je Item ohnehin zusammen. Der Log-Tail wird höchstens einmal pro Sekunde geschrieben, Fortschrittssprünge und das Ende eines Items sofort.

- **Reihenfolge und Replay bleiben:** Der Publisher des WebSocket-Hubs liest die Ereignisse aus der Datenbank, nicht aus dem Speicher. Ein Hinweis-Ereignis lässt Cursor, Replay und Wiederverbinden unverändert; ein Client sieht beim Replay den aktuellen Tail statt alter Zwischenstände.
- **Hinweis ohne Text:** Hat das Item keinen Log-Tail mehr (die Aufbewahrung hat ihn entfernt), sendet der WebSocket weder beim Replay noch live einen leeren `log_tail`-Frame; der Hinweis wird übersprungen.
- **Verlust:** Frühere Zwischenstände eines Logs lassen sich nicht mehr abspielen. Der Endstand bleibt im Log-Tail, bis die Aufbewahrung ihn entfernt.
- **Live-Tail höchstens eine Sekunde alt:** Der Tail ist nur so frisch wie die Schreibrate des Log-Tails. Vorher waren es 250 ms; für ein Kodier-Log genügt eine Sekunde.
- **Bestehende Zeilen:** Sie laufen über die normale Aufbewahrung ab und werden nicht ausserhalb davon gelöscht, weil die Ereignisse append-only sind. Danach schrumpft ein einmaliges `VACUUM` im Releasefenster die Datei.

Verworfen: das Ereignis ganz weglassen und den Hub aus dem Speicher speisen. Das bräuchte einen neuen Kanal zwischen Worker und API und ändert die Zusage, dass der Hub nur durable Ereignisse verteilt. Ebenfalls verworfen: den Text im Ereignis behalten und nur seltener schreiben, weil das Volumen dann nur linear sinkt.
