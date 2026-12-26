# Eclipse — vLLM Control Bar

[Download](https://github.com/adrianweidig/eclipse-vllm/releases/latest) · [English](README.md) · [Sicherheit](SECURITY.md) · [Selbst bauen](CONTRIBUTING.md)

Eclipse steuert **vLLM** über eine schmale Desktop-Leiste. Du kannst einen Server lokal betreiben oder von Windows, macOS und Linux auf einen anderen Rechner zugreifen. Die Bedienoberfläche ist auf Deutsch und Englisch verfügbar.

![Chat auf einem DGX Spark und ein angeheftetes Bildmodell mit Beispieldaten](assets/models-bar-de.png)

## Eigene vLLM-Modelle

Unter **Modelle → Modell anbinden** kannst du eine API, einen verwalteten Host oder einen bestehenden Dienst hinzufügen. Wähle **Chat**, **Entscheidungsmodell**, **Einbettungen** oder **Weitere**. Die automatische Zuordnung orientiert sich an der Modell-ID. Du kannst sie jederzeit ändern.

![Ein SSH-Server und eine eigene API in derselben Modellübersicht mit Beispieldaten](assets/catalog-de.png)

Pro Verbindung gibt es eine Modellkarte. Folge der ersten gemeldeten ID oder wähle eine feste Modell-ID. Bei einer festen ID zeigt Eclipse erst **Bereit**, wenn vLLM genau dieses Modell meldet. Angeheftete Karten bleiben beim Profilwechsel sichtbar. Ein Klick wechselt zur Verbindung. Den Dienst startest und stoppst du separat.

**Rechtsklick auf die Leiste** öffnet Transparenz, sichtbare Elemente, Kompaktmodus, Vordergrund, Bildschirmwahl und Zentrieren. Unter **Leiste anpassen** kannst du die Transparenz von 0 bis 75 % fein einstellen. Wenn die Leiste den Fokus hat, öffnet **Umschalt+F10** dasselbe Menü.

Mit **X** läuft Eclipse im Infobereich weiter und erneuert die Freigabe für lokale Clients. Ein Klick auf das Eclipse-Symbol holt das Fenster zurück. Fehlt das Symbol, bleibt das Fenster minimiert erreichbar. **Eclipse beenden** im Menü schließt die App und zieht die Freigabe zurück. Die Modelldienste laufen weiter.

<details><summary>Modellübersicht und eigene Anzeige ansehen</summary>

![Modell-ID, Aufgabe und eigener Anzeigename](assets/card-settings-de.png)

</details>

## RTX Spark N1X im ASUS ProArt P16

Das optionale Profil **RTX Spark N1X** ist auf einem [ASUS ProArt P16 H7607](https://www.asus.com/laptops/for-creators/proart/proart-p16-h7607/techspec/) mit 128 GB entstanden. Wähle es im Windows-Installer oder später über **+**. Dieselbe App kann zusätzlich einen DGX Spark, einen Linux-Server oder ein normales WSL-Profil steuern.

![Kompakte Eclipse-Leiste auf RTX Spark N1X mit Beispieldaten](assets/spark-bar-de.png)

![Eclipse mit Mistral und parallel laufendem Decision. Die Werte sind Beispieldaten.](assets/spark-de.png)

- **Qwen 4 NVFP4 und Mistral 5 Nano MXFP4** haben je einen Eintrag. Stelle den Kontext von 8K bis 1M ein, wähle den Denkaufwand und die Parallelität und schalte SSD-Offload für die Embeddings ein oder aus. Die VRAM-Schätzung reagiert auf deine Auswahl.
- **NVIDIA Decision NVFP4** läuft allein oder parallel zum Chat. Der Kurztest unterstützt Auswahl, Ja/Nein und Bewertung auf einer Skala.
- **Gaming** pausiert die verwalteten N1X-Modelle. Gib die gewünschte Verbindung für Clients nach der Pause erneut frei. Ein manueller Stopp bleibt wirksam.
- Unter **Modellleiste** kannst du Modelle und Speicheranzeigen einzeln ausblenden, die Transparenz ändern und einen Bildschirm wählen. Zum Verschieben ziehst du am Eclipse-Logo.

![Mistral mit 256K Kontext, Vision, SSD-Offload und parallelem Decision](assets/spark-model-de.png)

**Vorhandene Steuerung nutzen** verbindet einen kompatiblen Windows-Supervisor und übernimmt auf Wunsch einmalig die Leistenansicht. **In WSL 2 einrichten** verwendet eine eigene Installation mit lokalem Docker und NVIDIA-GPU. Der Download beginnt erst mit **Vorbereiten**. Qwen benötigt drei festgelegte Python-Module für Text und Bilder, deren SHA-256-Werte Eclipse vor der Ausführung prüft.

Eclipse speichert die Profilauswahl unter `%APPDATA%\io.github.adrianweidig.eclipse-vllm`. Hardwarewerte und verfügbare Bildschirme werden bei Bedarf abgefragt. API-Schlüssel, Testfragen und Antworten landen nicht in der Profildatei. Beim eigenständigen Betrieb liegen die Modelldaten und der Schlüssel im privaten WSL-Benutzerverzeichnis.

Die [N1X-Varianten](https://www.nvidia.com/en-us/products/rtx-spark/specifications/) unterscheiden sich in der Speicherausstattung. Die Modellprofile sind auf 128 GB ausgelegt. Der geteilte GPU-Speicher ist Teil des Arbeitsspeichers. Parallele Anfragen teilen sich den KV-Cache. Ein Fenster mit 1M Tokens steht daher nicht automatisch jeder parallelen Anfrage vollständig zur Verfügung. [Anforderungen, Downloads und Testumfang](docs/spark-runtime.md)

## Ein Entscheidungsmodell für lokale Clients

Unter **Entscheidungen** wählst du den Dienst aus, den lokale Clients verwenden können.

**NVIDIA Nemotron Decision** verarbeitet Textauswahl und Bewegungsdaten. **Clef Flash** verarbeitet zusätzlich Bilder. Ein Klick auf eine Modellkarte zeigt die Eingaben, das Protokoll und die kompatiblen Clients. Mit **Nutzen** wählst du einen laufenden Dienst aus. **Starten** lädt einen verwalteten Dienst nach erfolgreicher Vorprüfung. Genau ein Modell kann **Aktiv · Bereit** sein.

![Gemeinsame Auswahl der Entscheidungsmodelle mit Beispieldaten](assets/decisions-de.png)

**SkyUse und andere lokale Clients** können die freigegebene Verbindung übernehmen. Manuelle Einstellungen im Client haben Vorrang. Mit **Clients trennen** hebst du die Freigabe auf und lässt den Dienst laufen. **Stopp** beendet einen verwalteten Dienst. Für den optionalen Clef-Start über das N1X-Profil müssen das passende vLLM-Image und die Gewichte bereits im lokalen Cache liegen.

Bei einem Ausfall zeigt die Leiste **Warte auf Dienst**. Eclipse pausiert die Freigabe und prüft das gewählte Modell weiter, auch im Infobereich. Sobald derselbe Dienst wieder bereit ist, gibt Eclipse ihn automatisch frei. **Trennen**, **Stopp** und **Gaming** beenden die Wiederverbindung. Eclipse startet dafür keine Modelle.

**Eigenes Modell einrichten** geht über **Modelle → Modell anbinden**. Wähle eine lokale vLLM-Verbindung, die feste Modell-ID, die Aufgabe **Entscheidungsmodell** und das unterstützte Protokoll. Aktiviere die passenden Eingaben und speichere die Anzeige. Danach ist das Modell in derselben Auswahl verfügbar.

[Beispiel für ein eigenes Modell](assets/decision-settings-de.png) · [Technische Anleitung für Clients](docs/decision-models.md)

## Welche Verbindung passt?

| Ausgangslage | Auswahl |
| --- | --- |
| Windows auf einem RTX Spark N1X mit 128 GB | **RTX Spark N1X** mit vorhandener Steuerung oder eigenem WSL-Betrieb |
| Windows mit kompatibler NVIDIA-GPU | **Windows + WSL 2** mit Linux, Docker und GPU-Unterstützung |
| Linux mit NVIDIA-GPU | **Linux + Docker** |
| DGX Spark oder externer Linux-Server | **Server über SSH** mit vorhandenem SSH-Zugang |
| Vorhandene vLLM-API | **Vorhandene vLLM-API** und optional einen Steuerzugang über SSH, WSL oder lokales Linux |
| Mac | **SSH** oder **API** zu einem externen Rechner. Die verwaltete Inferenz läuft auf Linux |

## Start, Stopp und Neustart einrichten

1. Installiere die passende Version aus den [Releases](https://github.com/adrianweidig/eclipse-vllm/releases/latest). Prüfe die SHA-256-Prüfsumme. Die ersten Pakete haben keine geprüfte Herausgebersignatur und keine Apple-Notarisierung.
2. Wähle **Mit KI verbinden** oder richte das Ziel von Hand ein. Hinterlege für SSH einen zuvor verifizierten Host oder Alias aus deiner OpenSSH-Konfiguration. Eclipse speichert keine SSH-Passwörter.
3. Bei einer **bestehenden API** wählst du unter **Dienststeuerung** den Hostzugriff und den Diensttyp. **vLLM-Dienste suchen** findet passende Docker-Container und systemd-Dienste. Prüfe, ob der gewählte Dienst wirklich zu dieser URL gehört. Der Steuerzugang kann den Dienst auch bei ausgeschalteter API starten.
4. Für einen **neuen Server** wählst du unter **Modell & Speicher** eine Modell-ID. Setze Kontext, parallele Sequenzen, GPU-Speicherbudget, KV-Cache und optional CPU-Offload. Dieser Offload verwendet RAM. Die Genauigkeit der Modellgewichte richtet sich nach dem gewählten Modell. Das erste Laden kann große Downloads auslösen.
5. Mit **Speichern & prüfen** kontrollierst du die Verbindung. In **Dienste** lassen sich mehrere Profile prüfen und einzeln bedienen. Ein Profilwechsel verändert laufende Dienste nicht.
6. Über **Kompakte Leiste** wechselst du zur schmalen Ansicht. Ziehe die Leiste am Logo oder wähle den Bildschirm in den Einstellungen.

Bei einer vorhandenen API ist **Nur API** die Option für Konten ohne Steuerzugriff. Wähle **WSL 2**, **Linux** oder **SSH**, wenn du den Dienst steuern möchtest. Eclipse übernimmt die Startparameter bestehender Dienste unverändert. Ein automatisch entfernter Docker-Container lässt sich nach dem Stopp nicht mehr starten und erscheint daher nicht in der Liste.

![Dienststeuerung in Eclipse mit Testdaten](assets/link-service.png)

![Eclipse-Dienstübersicht mit Testdaten](assets/services.png)

## Mit KI verbinden

Beim ersten Start oder unter **+ → Mit KI verbinden** genügt eine kurze Beschreibung wie „Binde meinen DGX Spark über den SSH-Alias spark-lab ein und finde seinen vLLM-Dienst“. Das Feld darf auch leer bleiben. Codex oder Claude Code klärt im Terminal, welche Verbindung passt. Prüfe die erkannten Rechner, URLs und Dienste. Mit **Hinzufügen** übernimmst du bis zu acht Vorschläge. Bestehende Profile und die aktuelle Auswahl bleiben erhalten. Die Übernahme startet keine Modelle.

![Einrichtung mit Beispieldaten](assets/assisted-de.png)

### Einzelnen Rechner vorbereiten

Du kannst dein vorhandenes Codex- oder Claude-Code-Konto über die jeweilige offizielle CLI verwenden. Installiere sie separat. Unter **Setup-Assistent** kannst du die Anmeldung prüfen, ein Login im Terminal starten und den Einrichtungsauftrag ansehen. Erst nach deiner Bestätigung wird der Auftrag an die interaktive CLI übergeben. Du kannst ihn auch für andere Werkzeuge kopieren.

Die CLI kann Daten an ihren Anbieter senden und je nach Konto Kontingent oder Kosten verursachen. Prüfe alle Änderungen am Zielsystem. Eclipse selbst ist kostenlos. Modelle und Dienste haben eigene Bedingungen.

## Automatische Updates

Wer noch 0.1 oder 0.2 nutzt, installiert [die aktuelle Version](https://github.com/adrianweidig/eclipse-vllm/releases/latest) einmal über die bestehende Installation. Ab 0.3 prüft Eclipse beim Start und alle sechs Stunden auf stabile Versionen. Das signierte Paket wird im Hintergrund geladen. Windows, macOS und Linux mit AppImage installieren es beim nächsten Start von Eclipse. Bei einem Debian-Paket bestätigst du die Installation separat.

Unter **Updates** kannst du jederzeit selbst nachsehen oder auf **Benachrichtigen** und **Manuell** umstellen. Die gespeicherten Profile, die Leistenposition, Modelle und laufenden Dienste bleiben erhalten. Nur für die Sitzung eingegebene API-Schlüssel verfallen beim Beenden der App.

**Optional unter Windows.** Bei einer verwalteten SkyUse-Installation kannst du unter **Updates → SkyUse** nach einer neuen Version suchen, sie installieren oder die SkyUse-Automatik umstellen. Sie gilt unabhängig davon, wie du Eclipse aktualisierst. Wenn die Automatik aktiv ist, prüft das laufende Eclipse etwa alle 15 Minuten, auch im Infobereich. SkyUse verifiziert die Pakete und installiert sie zwischen Sitzungen. Eclipse bleibt dabei geöffnet.

<details><summary>Update-Einstellungen ansehen</summary>

![Die drei Update-Einstellungen](assets/updates-de.png)

![Eigener Updatebereich für ein installiertes SkyUse mit Beispieldaten](assets/skyuse-updates-de.png)

</details>

[Update-Verfahren](docs/updates.md) · [Technische Einrichtung](docs/setup.md) · [MIT-Lizenz](LICENSE) · [Änderungen](CHANGELOG.md)
