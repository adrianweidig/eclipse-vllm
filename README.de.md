# Eclipse — vLLM Control Bar

[Download](https://github.com/adrianweidig/eclipse-vllm/releases/latest) · [English](README.md) · [Sicherheit](SECURITY.md) · [Selbst bauen](CONTRIBUTING.md)

Eclipse steuert **vLLM** über eine schmale Desktop-Leiste. Du kannst einen Server lokal betreiben oder von Windows, macOS und Linux auf einen anderen Rechner zugreifen. Die Bedienoberfläche ist auf Deutsch und Englisch verfügbar.

![Kompakte Eclipse-Leiste mit Beispieldaten](assets/bar.png)

## Welche Verbindung passt?

| Ausgangslage | Auswahl |
| --- | --- |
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
