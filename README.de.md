# Eclipse — vLLM Control Bar

[Download](https://github.com/adrianweidig/eclipse-vllm/releases/latest) · [English](README.md) · [Sicherheit](SECURITY.md) · [Selbst bauen](CONTRIBUTING.md)

Eclipse steuert **vLLM** über eine schmale Desktop-Leiste. Du kannst einen Server lokal betreiben oder von Windows, macOS und Linux auf einen anderen Rechner zugreifen. Die Bedienoberfläche ist auf Deutsch und Englisch verfügbar.

![Kompakte Eclipse-Leiste auf RTX Spark N1X mit Beispieldaten](assets/spark-bar-de.png)

## RTX Spark N1X im ASUS ProArt P16

Das optionale Profil **RTX Spark N1X** ist auf einem [ASUS ProArt P16 H7607](https://www.asus.com/laptops/for-creators/proart/proart-p16-h7607/techspec/) mit 128 GB entstanden. Wähle es im Windows-Installer oder später über **+**. Dieselbe App kann zusätzlich einen DGX Spark, einen Linux-Server oder ein normales WSL-Profil steuern.

![Eclipse mit Mistral und parallel laufendem Decision. Die Werte sind Beispieldaten.](assets/spark-de.png)

- **Qwen 4 NVFP4 und Mistral 5 Nano MXFP4** haben je einen Eintrag. Stelle den Kontext von 8K bis 1M ein, wähle den Denkaufwand und die Parallelität und schalte SSD-Offload für die Embeddings ein oder aus. Die VRAM-Schätzung reagiert auf deine Auswahl.
- **NVIDIA Decision NVFP4** läuft allein oder parallel zum Chat. Der Kurztest unterstützt Auswahl, Ja/Nein und Bewertung auf einer Skala.
- **Gaming** pausiert den Betrieb. Über **Fortsetzen** kehrst du zur letzten Auswahl zurück. Ein manueller Stopp bleibt wirksam.
- Unter **Modellleiste** kannst du Modelle und Speicheranzeigen einzeln ausblenden, die Transparenz ändern und einen Bildschirm wählen. Zum Verschieben ziehst du am Eclipse-Logo.

![Mistral mit 256K Kontext, Vision, SSD-Offload und parallelem Decision](assets/spark-model-de.png)

**Vorhandene Steuerung nutzen** verbindet einen kompatiblen Windows-Supervisor und übernimmt auf Wunsch einmalig die Leistenansicht. **In WSL 2 einrichten** verwendet eine eigene Installation mit lokalem Docker und NVIDIA-GPU. Der Download beginnt erst mit **Vorbereiten**. Qwen benötigt drei festgelegte Python-Module für Text und Bilder, deren SHA-256-Werte Eclipse vor der Ausführung prüft.

Eclipse speichert die Profilauswahl unter `%APPDATA%\io.github.adrianweidig.eclipse-vllm`. Hardwarewerte und verfügbare Bildschirme werden bei Bedarf abgefragt. API-Schlüssel, Testfragen und Antworten landen nicht in der Profildatei. Beim eigenständigen Betrieb liegen die Modelldaten und der Schlüssel im privaten WSL-Benutzerverzeichnis.

Die [N1X-Varianten](https://www.nvidia.com/en-us/products/rtx-spark/specifications/) unterscheiden sich in der Speicherausstattung. Die Modellprofile sind auf 128 GB ausgelegt. Der geteilte GPU-Speicher ist Teil des Arbeitsspeichers. Parallele Anfragen teilen sich den KV-Cache. Ein Fenster mit 1M Tokens steht daher nicht automatisch jeder parallelen Anfrage vollständig zur Verfügung. [Anforderungen, Downloads und Testumfang](docs/spark-runtime.md)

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
2. Wähle im Installer oder in Eclipse das Ziel aus. Hinterlege für SSH einen zuvor verifizierten Host oder Alias aus deiner OpenSSH-Konfiguration. Eclipse speichert keine SSH-Passwörter.
3. Bei einer **bestehenden API** wählst du unter **Dienststeuerung** den Hostzugriff und den Diensttyp. **vLLM-Dienste suchen** findet passende Docker-Container und systemd-Dienste. Prüfe, ob der gewählte Dienst wirklich zu dieser URL gehört. Der Steuerzugang kann den Dienst auch bei ausgeschalteter API starten.
4. Für einen **neuen Server** wählst du unter **Modell & Speicher** eine Modell-ID. Setze Kontext, parallele Sequenzen, GPU-Speicherbudget, KV-Cache und optional CPU-Offload. Dieser Offload verwendet RAM. Die Genauigkeit der Modellgewichte richtet sich nach dem gewählten Modell. Das erste Laden kann große Downloads auslösen.
5. Mit **Speichern & prüfen** kontrollierst du die Verbindung. In **Dienste** lassen sich mehrere Profile prüfen und einzeln bedienen. Ein Profilwechsel verändert laufende Dienste nicht.
6. Über **Kompakte Leiste** wechselst du zur schmalen Ansicht. Ziehe die Leiste am Logo oder wähle den Bildschirm in den Einstellungen.

Bei einer vorhandenen API ist **Nur API** die Option für Konten ohne Steuerzugriff. Wähle **WSL 2**, **Linux** oder **SSH**, wenn du den Dienst steuern möchtest. Eclipse übernimmt die Startparameter bestehender Dienste unverändert. Ein automatisch entfernter Docker-Container lässt sich nach dem Stopp nicht mehr starten und erscheint daher nicht in der Liste.

![Dienststeuerung in Eclipse mit Testdaten](assets/link-service.png)

![Eclipse-Dienstübersicht mit Testdaten](assets/services.png)

## Einrichtungsassistent

Du kannst dein vorhandenes Codex- oder Claude-Code-Konto über die jeweilige offizielle CLI verwenden. Installiere sie separat. Unter **Setup-Assistent** kannst du die Anmeldung prüfen, ein Login im Terminal starten und den Einrichtungsauftrag ansehen. Erst nach deiner Bestätigung wird der Auftrag an die interaktive CLI übergeben. Du kannst ihn auch für andere Werkzeuge kopieren.

Die CLI kann Daten an ihren Anbieter senden und je nach Konto Kontingent oder Kosten verursachen. Prüfe alle Änderungen am Zielsystem. Eclipse selbst ist kostenlos. Modelle und Dienste haben eigene Bedingungen.

[Technische Einrichtung](docs/setup.md) · [MIT-Lizenz](LICENSE) · [Änderungen](CHANGELOG.md)
