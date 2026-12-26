# Voice Harness — Produktstrategie, Konkurrenzanalyse (Krisp & Co.) & Architektur-Prüfung

**Stand:** Dezember 2026 · **Kontext:** Übergang von v1.2 (stabile lokale Engine + Minimal Glassy UI) zu v1.3/v2.0

---

## 1. Die Grundsatzfrage: Was ist Voice Harness eigentlich — und lösen wir ein reales Problem?

Die ehrliche Diagnose zuerst: **„Einfachere Transkription“ allein ist Ende 2026 kein Produkt mehr, sondern eine Commodity.**

Granola bietet kostenlose Voice-Typing-Diktate + botfreie Meeting-Notizen; Wispr Flow hat einen botfreien Notetaker nachgezogen; Krisp liefert botfreie Notes ab \$8/Monat inkl. Noise Cancellation; Apple, Google und Microsoft bauen Transkription direkt in OS und Conferencing ein. Wenn Voice Harness nur „Audio rein → Text raus“ bleibt, entsteht das bekannte **Transkript-Friedhof-Problem**: Nach zwei Wochen liegen 60 Dateien im Archiv, niemand liest sie je wieder, und der User fragt sich: *Wofür habe ich das überhaupt aufgenommen?*

### Welches reale Problem existiert tatsächlich — und wird 2026 von den Cloud-Tools NICHT gelöst?

1. **Vertrauens- & DSGVO-Lücke bei sensiblen Gesprächen (Europa / DACH / Tech / Beratung / Medizin / Recht):**
   - Granola, Wispr Flow, Krisp Work, Otter und Fireflies verarbeiten oder speichern Audio/Notizen in US-Clouds (und nutzen auf günstigeren Tarifen Daten standardmäßig teils für Modellverbesserung).
   - Für Freelancer, Berater, Anwälte, Produktmanager mit NDA-Kunden, Ärzte/Therapeuten und Engineering-Teams mit strengen Compliance-Vorgaben ist das ein harter Blocker.
   - **Real-World-Trigger:** *„Mein Kunde hat Fireflies/Otter aus dem Call geworfen — ich brauche etwas ohne Bot, das meine Daten nicht in eine US-Cloud schiebt.“*

2. **Bruch zwischen „Sprechen“ (Diktat + Meetings) und „Arbeiten mit dem Gesagten“ (Kontext, Projekte, Agents):**
   - Heute brauchen Wissensarbeiter drei getrennte Tools: ein Diktier-Tool (Wispr Flow / Handy), einen Meeting-Notetaker (Granola / Krisp) und einen Wissens-/Aufgaben-Speicher (Notion / Obsidian / Linear / Claude).
   - Alles, was in 10 Meetings über **ein Projekt** entschieden wurde, zerfällt in 10 isolierte Notizen. Kein lokales Tool baut daraus ein **lebendes Projekt-Gedächtnis** (Entscheidungen, offene Zusagen, Begriffe/Glossar, Status über Zeit), das sowohl der Mensch lesen als auch ein KI-Agent (via MCP) abfragen kann.

3. **Linux & plattformunabhängige Power-User werden ignoriert:**
   - Krisp, Granola, Superwhisper, MacWhisper, Monologue und Voibe sind fast alle **macOS-only** (oder macOS + Windows). Auf Linux (Hyprland/niri/PipeWire) existiert praktisch kein poliertes, lokal laufendes Produkt auf diesem Qualitätsniveau — und die Tauri+Rust-Architektur von Voice Harness skaliert sauber auf Linux, macOS und Windows.

### Die scharfe Produkt-Definition (Ein Satz)

> **Voice Harness ist dein lokales Sprach-Gedächtnis (Voice-to-Context Engine): Es verwandelt schnelle Diktate und botfreie Meetings lokal auf deiner Maschine in durchsuchbares Projekt-Wissen, Entscheidungen und Aufgaben — bereit für dich, Notion und deine AI-Agents (MCP).**

---

## 2. Konkurrenzanalyse (Stand Ende 2026)

| Produkt | Kernpositionierung | Plattform | Aufnahme-Modell | Datenschutz / Lokal | Preis (2026) | Stärken | Schwächen / Lücke für uns |
|---|---|---|---|---|---|---|---|
| **Krisp Work** | „Noise-free calls + AI Meeting Assistant“ | macOS, Windows, iOS/Android | Botfrei (Desktop-Audio) + optionaler Bot für verpasste Calls | Audio verarbeitet, aber Cloud-Account + Cloud-Notes; Pflicht-Kalender-Connect beim Signup | Core \$8/Mo (jährl.) / \$16/Mo; Advanced \$15/\$30 | Echter Audio-Differenziator (Noise Cancellation, Voice Isolation, Accent Conversion), AI Chat über Meetings, Team Memory, CRM-Sync (HubSpot/Salesforce), Krisp MCP | Kein Linux; Cloud-Account nötig; kein schnelles System-Diktat; B2B-Callcenter/Sales-Fokus macht UI schwerer |
| **Granola** | „AI Notepad für Back-to-Back-Meetings“ | macOS, Windows, iOS, Watch | Botfrei (System-Audio) | US-Cloud für Verarbeitung & Notes | Basic gratis (30 Tage History), Business \$14/Mo | Ruhigste UX im Markt: eigene Stichpunkte werden mit Transkript zu perfekten Notizen verschmolzen („Human-in-the-loop“), Templates, Shared Spaces, jetzt auch gratis Voice Typing | Kein Linux; Cloud-Lock-in; 30-Tage-Paywall; kein lokales Audio-Archiv; kein lokales ASR |
| **Wispr Flow (+ Notetaker)** | „Voice Typing überall + neuer Meeting Notetaker“ | macOS, Windows, iOS, Android | Diktat + botfreier Notetaker | Cloud-ASR & Cloud-Storage | Pro \$12–\$15/Mo | Extrem schnelles Diktieren mit Auto-Formatierung und persönlichem Wörterbuch | Kein Offline-Modus; Datenschutz-Bedenken; Meeting-Notetaker noch jung; kein Linux |
| **Anarlog (ehem. Hyprnote)** | „Open-Source local-first Granola“ | macOS (Tauri), Linux geplant/experimentell | Botfrei | 100 % lokal (BYO Ollama/LM Studio/API), SQLite + Plain Files + MCP | Open Source (GPL/MIT), optional Pro Cloud | Sehr nah an unserer Architektur (Tauri + Rust + SQLite + MCP); starkes „Write while listening“-Konzept | Primär macOS; kein integriertes Diktat; weniger Fokus auf Diarization + Projekt-Kontinuität |
| **Voibe Work / Monologue** | „Privacy-first Dictation + No-Bot Notes“ | macOS (Apple Silicon) | Botfrei + Diktat | Lokal auf Mac | \$149/Jahr bzw. \$12–\$15/Mo | Bestätigt 1:1 unsere Produkt-Hypothese (Diktat + botfreie Meetings + Datenschutz als Kaufgrund!) | Nur Apple Silicon; kein Open/CSS-Canvas; kein Linux; kein MCP-Agent-Gedächtnis |
| **Otter / Fireflies / Avoma** | „Team Meeting Bots & Sales Intelligence“ | Web + Bots | Meeting-Bot als Teilnehmer | 100 % Cloud | \$10–\$30+/Mo | Perfekte Speaker-Namen (separate Streams), kann Meetings joinen ohne dass man selbst dabei ist | Bots werden in Teams/Zoom-Lobbys blockiert („Warum ist ein Bot im Call?“); sozial unangenehm bei Kunden; DSGVO-Albtraum |

### Was wir konkret von **Krisp** und **Granola** lernen sollten

1. **Von Krisp:**
   - **Pre-Call-Vorbereitung & Calendar-First-Workflow:** Das nächste Meeting ist immer 1 Klick entfernt (inkl. Teilnehmern & Kontext aus früheren Calls mit denselben Personen).
   - **Aufnahme-Disziplin („Choose how you record“):** Klare Wahl zwischen *nur Transkript / Audio sofort löschen*, *Audio behalten mit Retention Policy* (z. B. 30/90 Tage) und *Audio lokal archivieren*.
   - **Audio-Qualität & Device-Kontrolle:** Expliziter **Audio-Device-Picker** (Mikrofon-Auswahl + PipeWire-Stream-Transparenz) und später optional lokale RNNoise/DeepFilterNet-Rauschunterdrückung vor ASR.
   - **Projekt-/Client-Gruppierung & Cross-Meeting-Suche („Memory“):** Nicht nur ein Meeting durchsuchen, sondern *„Was haben wir mit Kunde A in den letzten 4 Wochen entschieden?“*.

2. **Von Granola & Hyprnote:**
   - **Eigene Stichpunkte + Transkript verschmelzen („My Notes + Transcript“):** Der User tippt während des Calls 5 grobe Stichpunkte (z. B. in einem ruhigen Split-Editor); beim Klick auf *Summarize / Polish* gewichtet das LLM genau diese Punkte als Leitfaden und füllt sie mit Fakten aus dem Transkript auf. Das macht Summaries 3× nützlicher als generische KI-Zusammenfassungen.
   - **Calendar & Notes Split View:** Kalender-Agenda und aktive Notiz gleichzeitig sichtbar — kein ständiges Hin-und-Her-Springen zwischen Terminen und Mitschriften.

---

## 3. Brauchen wir die Projekt-Ebene? — Klares JA (aber richtig geschnitten)

**Frage:** *„Brauchen wir für Voice Harness nicht auch die Projekt-Ebene?“*

**Antwort:** **Ja — sie ist der entscheidende Hebel, um vom „Transkript-Friedhof“ zum „Arbeits-Gedächtnis“ zu werden.**

### Was passiert OHNE Projekt-Ebene?
- Ein einzelnes Transkript hat eine Halbwertszeit von 24 Stunden.
- Ordner (`Selbstständigkeit/Kunde A`) sortieren nur Dateien, schaffen aber **keinen akkumulierten Zustand**: Man sieht nicht auf einen Blick die offenen Action Items, die letzten Entscheidungen, die beteiligten Personen oder den aktuellen Projektstatus über 8 Meetings hinweg.

### Was wir NICHT bauen sollten
- Kein vollwertiges Jira/Asana/Linear (keine Gantt-Charts, Sprints, Story Points, komplexe Rechteverwaltung). Dafür existieren bereits Spezial-Tools — dorthin exportieren wir (Notion, Linear, GitHub, MCP).

### Wie die Projekt-Ebene in Voice Harness aussehen sollte („Lightweight Project Hubs“)
Wir haben in `vh-core` bereits 70 % des Fundaments (`tracking.rs` mit `ProjectTrackSummary`, `CaptureOutcomeItem`, `memory.rs` mit `HarnessVocab`, `context.rs` mit `WorkspaceContextSource` für Git-Repos/Ordner/Notizen)! Es muss nur als **ruhige erste Klasse** zusammengezogen werden:

1. **Ein Projekt = ein leichtgewichtiger Container** (z. B. `Kunde Alpha`, `Voice Harness v1.3`, `Steuerberater 2026`):
   - **Verknüpfte Captures:** Alle Meetings + schnellen Diktate zu diesem Projekt (automatisch über Kalender-Regeln, Ordner oder manuelle Zuordnung).
   - **Rolling Project Brief (Lebender Kontext):** Automatisch fortgeschriebene 5–10 Zeilen: *Aktueller Stand, letzte Entscheidungen, offene Blocker*.
   - **Projekt-Action-Items:** Alle offenen Aufgaben aus allen Calls dieses Projekts an einem Ort (mit Sprung zur genauen Sekunde im Original-Audio).
   - **Projekt-Glossar & Kontextquellen:** Eigennamen, Fachbegriffe (`HarnessVocab`) und verknüpfte lokale Ordner/Git-Repos (`context.rs`) — verbessert sowohl die lokale ASR-Erkennung als auch die Summaries.
   - **1-Klick-Sync:** Projekt-Notizen direkt in die zugehörige **Notion-Database** pushen oder via **MCP** in Claude/Cursor als Projekt-Kontext bereitstellen (*„Claude, fass mir die letzten 3 Calls zu Projekt X zusammen und schreib das Spec-Update“*).

---

## 4. Wem hilft Voice Harness? — Zielgruppen & echte Einstiegsprobleme

Statt „für alle“ zu bauen, gibt es **3 glasklare Kernzielgruppen**, bei denen Schmerz + Zahlungs-/Nutzungsbereitschaft am höchsten sind:

1. **Solo-Berater, Freelancer & Agentur-Gründer (DACH / EU):**
   - *Einstiegsproblem:* „Ich habe 4–6 Kunden parallel, viele NDA-Calls in Teams/Meet/Zoom. Ein Meeting-Bot wirkt unprofessionell und verstößt gegen Kunden-NDAs. Nach dem Call vergesse ich die Hälfte der Zusagen oder tippe 20 Minuten Protokoll.“
   - *Wert von Voice Harness:* Botfreie lokale Aufnahme → 1-Klick-Summary + Action Items → direkt in die Kunden-Notion-Database; jeder Kunde ist ein Projekt mit durchsuchbarer Historie.

2. **AI-native Entwickler, Founder & Produktmanager (Linux / macOS):**
   - *Einstiegsproblem:* „Ich rede schneller als ich tippe (Prompts, Specs, Gedanken beim Nachdenken) UND sitze in Produkt-/Architektur-Calls. Meine AI-Coding-Agents (Claude Code, Cursor, Claude Desktop) wissen nichts von dem, was wir im Meeting besprochen haben.“
   - *Wert von Voice Harness:* **Instant Dictate** (`Ctrl+Shift+D`, direkt ins Clipboard) + **Meeting Archive** + **lokaler MCP-Server**, sodass Claude/Cursor direkt auf entschiedene Anforderungen aus Meetings zugreifen kann.

3. **Datenschutz-kritische Berufe (Recht, Finanzen, HR, Coaching, Forschung):**
   - *Einstiegsproblem:* „Cloud-KI-Notetaker sind bei uns per Compliance verboten, aber manuelle Dokumentation frisst Stunden pro Woche.“
   - *Wert von Voice Harness:* 100 % Offline-ASR + Diarization (`transcribe.cpp` + Sortformer), kontrollierbare **Retention Policy** (Audio nach X Tagen automatisch löschen, Text behalten), lokale SQLite-DB ohne Account-Zwang.

---

## 5. Machbarkeitsprüfung: „Voice Harness Join Meetings als Invitee“ (Meeting-Bot)

**Frage:** *Ist es möglich und sinnvoll, dass Voice Harness als eingeladener Teilnehmer (Invitee / Bot) einem Meeting beitritt?*

### A. Technische Machbarkeit — 3 mögliche Architekturpfade

| Ansatz | Wie es funktioniert | Vorteile | Nachteile / Risiko |
|---|---|---|---|
| **Option 1: Managed Bot API (z. B. Recall.ai / Attendee)** | Ein Cloud-Service (Recall.ai ~\$0.50/Std.) joint Google Meet, Zoom oder MS Teams als sichtbarer Bot, liefert separate Audio-Streams pro Sprecher und sendet sie per Webhook/Stream an Voice Harness. | 99,9 % Zuverlässigkeit; perfekte Sprecher-Zuordnung (1 Stream pro Person); funktioniert auch für Meetings, an denen du nicht teilnimmst. | **Widerspricht dem Core-Versprechen „100 % lokal“** (Audio fließt durch US-Server); laufende variable Kosten pro Stunde; Teams/Zoom-Lobbys blockieren Bots zunehmend. |
| **Option 2: Lokaler Headless-Browser-Bot (Playwright/Chromium + PipeWire Virtual Sink)** | Voice Harness startet lokal im Hintergrund eine Chromium-Instanz, öffnet den Meet/Zoom-Weblink, meldet sich als „Voice Harness Note Taker“ an und routet den Audio-Sink direkt in unsere lokale PipeWire-Aufnahme. | Audio bleibt 100 % auf dem eigenen Rechner; keine Cloud-Kosten; echte Teilnahme auch bei Abwesenheit möglich. | **Extrem wartungsintensiv (Brittle):** Meet, Teams und Zoom ändern wöchentlich DOM, CAPTCHAs, Login-Walls und Bot-Erkennung; Gäste landen oft in der Lobby; auf Enterprise-Tenants oft komplett blockiert. |
| **Option 3: Offizielle Plattform-APIs (Teams Graph Communications Bot / Zoom Meeting SDK)** | Registrierte Cloud-App bei Microsoft Azure / Zoom Marketplace mit App-Review & Webhook-Server. | Offiziell unterstützt, stabile Audio-Streams. | Erfordert zentralen Cloud-Backend-Server, Tenant-Admin-Freigabe beim Kunden (unmöglich für Solo-User in externen Calls), strikte Enterprise-Zertifizierung. |

### B. Rechtliche & soziale Bewertung (wichtig in Deutschland/EU!)
- **§ 201 StGB (Vertraulichkeit des Wortes) & DSGVO:** Unabhängig ob Bot oder botfrei gilt in Deutschland: **Aufnahme ohne Einwilligung aller Teilnehmer ist strafbar.**
  - Ein **sichtbarer Bot** signalisiert Transparenz, führt aber sozial oft zu Misstrauen (*„Wer ist der Bot? Wo landen die Daten?“*) und Lobby-Ablehnung.
  - **Botfreie lokale Aufnahme** + ein optionaler **„Consent-Hinweis / Pre-Call-Checklist“** (z. B. kurzer Hinweis beim Klick auf *Record Meeting*: *„Kurz ankündigen: lokale Mitschrift ohne Cloud-Upload“*) ist sozial deutlich akzeptierter UND datenschutzrechtlich viel leichter genehmigungsfähig, weil das Audio den eigenen Rechner nicht verlässt.

### C. Klare Empfehlung für Voice Harness
1. **Default bleibt 100 % botfrei (Local System Audio Capture via PipeWire / CoreAudio / WASAPI):** Das ist unser größter Vertrauens- und Datenschutzvorteil gegenüber Otter/Fireflies und funktioniert in *jeder* App (Zoom, Teams, Meet, Slack Huddle, Discord, Browser, sogar Präsenz-Meetings im Raum).
2. **Keinen fragilen Eigenbau-Headless-Browser-Bot pflegen:** Der Wartungsaufwand für Meet/Teams/Zoom-DOM-Änderungen würde die gesamte Entwicklungszeit fressen.
3. **Optionaler „BYO Bot Bridge“-Connector für v2.0 (nur bei Bedarf):** Wenn ein User wirklich Meetings aufnehmen will, an denen er *nicht* teilnimmt, kann Voice Harness optional einen **Bring-Your-Own-Key Recall.ai / Self-Hosted Attendee Webhook-Importer** anbieten (Audio/Transkript kommt nach dem Call automatisch ins lokale Archiv) — strikt Opt-in, klar als Cloud-Bridge gekennzeichnet.
4. **Kalender-Einladungen smart nutzen (ohne Bot!):** Wenn Voice Harness einen Kalender-Termin mit Meet/Teams/Zoom-Link erkennt, zeigt es 1 Minute vor Beginn eine ruhige **Join & Record**-Aktion (öffnet den Meeting-Link im Browser + startet lokal die botfreie Aufnahme + übernimmt Titel & alle `ATTENDEE`-Namen automatisch für die Diarization). Das löst 90 % des „Invitee“-Wunsches ohne einen einzigen Nachteil eines Bots!

---

## 6. Konkrete Roadmap-Empfehlungen (v1.3 → v2.0)

### Jetzt in v1.3 (sofort umsetzbar & direkt wertstiftend)
1. **Retention-Policy-UI** (Settings → Appearance & Audio / Storage): Pro Area (`Meetings`, `Conversations`, `Recordings`, `Journal`) konfigurieren, wie lange Audio-Dateien behalten werden (`7d / 30d / 60d / 90d / Forever`), inkl. 1-Klick **Run Cleanup Sweep** — Transkripte & Summaries bleiben immer erhalten, gepinnte Notizen & verlinkte Dateien sind geschützt.
2. **Audio-Device-Picker:** Auswahl des gewünschten Mikrofons (PipeWire `Audio/Source` Enumeration + Persistenz in `CaptureWorkbenchPrefs`) inkl. Refresh & Quick-Status.
3. **Google Calendar & Outlook Calendar Connectors:** Dedizierte Einrichtungs-Karten für **Google Calendar** (Direct REST API OAuth-Token, Maton Gateway oder privater Google-ICS-Link) und **Outlook / Microsoft 365** (Microsoft Graph API Bearer-Token oder veröffentlichter Outlook-ICS-Link) zusätzlich zu generischen `.ics`-Feeds.
4. **Notion Connector Ausbau:** 1-Klick **Test Connection** (prüft Token + Ziel-Page/Database ohne Dummy-Seite anzulegen), konfigurierbares Database-Title-Property (z. B. `Name`, `Meeting`, `Titel`), Export von Outcomes/Decisions + Action Items + Speakern + Transkript, und direkter Link zur exportierten Notion-Page.
5. **Calendar & Notes Split View:** Gleichzeitige Ansicht von Kalender/Timeline links und aktiver Notiz/Transkript rechts mit ziehbarem Splitter — Termine anklicken oder direkt aufnehmen, ohne den Kontext zu verlieren.

### Nächster Schritt (v1.4 — „From Transcripts to Projects“)
1. **Project Hubs in der Sidebar:** `Files | Projects | Topics | People` — jedes Projekt bündelt seine Notes, offene Action Items (mit Audio-Timestamp-Jump), Rolling Decisions Summary und ein eigenes `HarnessVocab`-Glossar.
2. **Granola-Style „My Notes + Enhance“:** Freies Scratchpad oberhalb des Transkripts während der Aufnahme; beim Klick auf *Summarize* werden eigene Stichpunkte mit dem Transkript verschmolzen.
3. **Pre-Call Join & Record + Consent-Reminder:** 1-Klick-Button bei anstehenden Terminen mit erkanntem Meet/Teams/Zoom-Link.
4. **Ask Archive (Lokaler Chat über Projekt/Archive):** Fragen über mehrere Meetings hinweg stellen (via konfiguriertem LLM oder lokalem Ollama) mit anklickbaren Timestamp-Zitaten.
