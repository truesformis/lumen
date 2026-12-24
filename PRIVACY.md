# Privacy · Privacy · Datenschutz

Lumen is a local-first Windows launcher. This document lists what stays on your PC and the only cases in which Lumen sends data online. English, Italian and German follow.

---

## English

Lumen has no user account, no telemetry, no analytics, no crash reporting and no advertising. It never uploads your file index, document text, clipboard history, usage history or settings.

### Data that stays on this PC

All Lumen data is stored only in `%APPDATA%\com.lumen.launcher` on this PC:

- **Search index** — names, paths, sizes, modification and creation dates and the hidden flag of files and folders in the folders you choose to index (Desktop, Documents, Downloads, Pictures, Music and Videos by default), plus text extracted from supported documents (TXT, MD, LOG, CSV, JSON, XML, YAML, DOCX and PDF; up to 512,000 characters per document) for full-text search. The duplicate finder also stores SHA-256 hashes.
- **Application catalog and icons** — app names, launch targets, arguments, publisher and cached icons.
- **Usage history** — launch and open counts and last-used times used for ranking.
- **Clipboard history** — copied text (up to 1 MB), images (PNG, downscaled to 1280 px on the long side), file path lists (up to 200 paths), source application name and time. Entries marked by Windows as excluded or sensitive are never saved. Password managers are excluded by default, monitoring can be turned off, retention is configurable and at most 500 entries are kept.
- **Settings, caches and logs** — settings for all features, the web search cache, cached exchange rates and local log files in `%APPDATA%\com.lumen.launcher\logs`. Logs never contain secrets.
- **Secrets** — the Brave Search API key and extension secrets are encrypted with Windows DPAPI for your Windows account on this PC.

Searching, Quick Look previews, file actions, system commands, the calculator, unit conversions, clipboard history, duplicate scans and the Developer Tools and Unit Tools extensions run only on this PC and make no network request.

### The only cases in which Lumen sends data online

Lumen makes HTTPS requests only in these cases:

1. **Web search** — web search is on by default. When you type a query that is not a local result, a calculation or a conversion, the query text and the search language are sent to the provider you selected:
   - **Wikipedia** (default): the Wikimedia REST search API on `*.wikipedia.org`. No account or API key.
   - **Brave Search** (only if you select it and save an API key): `api.search.brave.com`, with your API key in the request header.
   Result favicons and thumbnails are loaded from the provider's servers (for example `wikipedia.org` or `imgs.search.brave.com`). Web results are cached locally for 10 minutes. If web search is off, no web request is made. Queries that look like secrets or personal data (passwords, API keys, private keys, email addresses, card numbers or IBANs) are not sent and not cached.
2. **Exchange rates** — when cached rates are older than 24 hours, or when you press **Refresh now**, Lumen downloads European Central Bank reference rates from `api.frankfurter.dev`. The request contains no personal data.
3. **Updates** — about 12 seconds after startup, and when you press **Check for updates**, Lumen downloads `https://github.com/truesformis/lumen/releases/latest/download/latest.json`. When you choose **Download and install**, it downloads the installer and its signature from the same GitHub release. GitHub receives these requests like any HTTPS request (for example IP address and time).
4. **Enabled extensions with network permission** — only for extensions you keep enabled:
   - GitHub Explorer sends the search text after `gh`, `gh user` or `gh issue` to `api.github.com`. The `gh trending` command only opens `github.com/trending` in your browser.
   - Translator sends the text to translate to `api.mymemory.translated.net` (and the optional email address if you set one in its settings).
   - Any other extension can contact only the HTTPS hosts listed in its `network:<host>` permissions. Its search providers are queried while you type a matching trigger (or any query of at least 2 characters for providers without a trigger), or when you run its command. Queries that look like secrets or personal data are skipped.
   - Developer Tools and Unit Tools work only on this PC.
   Disable or remove an extension to stop its requests.
5. **Opening links** — when you open a web or extension result, Lumen opens it in your default browser. The browser then contacts that site; Lumen sends nothing else.

Servers that Lumen contacts can see standard connection data, such as your IP address and the time of the request, as with any HTTPS connection.

### What Lumen never does

- It never sends telemetry, analytics, crash reports, advertising or account data.
- It never uploads your file index, document contents, clipboard history, usage history or settings.
- It never contacts a host that is not listed above or declared by an enabled extension.
- It never sells or shares data.

### Your controls

- Web search: **Settings → Web Search** (turn off, change provider, clear cache).
- Extensions: **Settings → Extensions** (disable or remove, check permissions).
- Clipboard: **Settings → Clipboard** (turn off saving, clear history, set retention and exclusions).
- **Settings → System → Reset settings** restores defaults and removes the saved Brave key; index, clipboard history and usage history stay.
- To delete all local data, close Lumen and delete `%APPDATA%\com.lumen.launcher`.

This document describes Lumen as shipped in this repository. If a future version changes its network behaviour, this file changes with it.

---

## Italiano

Lumen non ha account utente, telemetria, analisi, segnalazione di crash e pubblicità. Non carica mai online l'indice dei file, il testo dei documenti, la cronologia appunti, la cronologia utilizzo o le impostazioni.

### Dati che restano su questo PC

Tutti i dati di Lumen sono salvati solo in `%APPDATA%\com.lumen.launcher` su questo PC:

- **Indice di ricerca** — nomi, percorsi, dimensioni, date di modifica e creazione e flag nascosto di file e cartelle nelle cartelle che scegli di indicizzare (Desktop, Documenti, Download, Immagini, Musica e Video per impostazione predefinita), più il testo estratto dai documenti supportati (TXT, MD, LOG, CSV, JSON, XML, YAML, DOCX e PDF; fino a 512.000 caratteri per documento) per la ricerca nel contenuto. La ricerca duplicati salva anche gli hash SHA-256.
- **Catalogo applicazioni e icone** — nomi delle app, destinazioni di avvio, argomenti, publisher e icone in cache.
- **Cronologia utilizzo** — conteggi di avvii e aperture e ultimo utilizzo, usati per l'ordinamento dei risultati.
- **Cronologia appunti** — testo copiato (fino a 1 MB), immagini (PNG, ridimensionate a 1280 px sul lato lungo), elenchi di percorsi di file (fino a 200 percorsi), nome dell'applicazione di origine e ora. Le voci marcate da Windows come escluse o sensibili non vengono mai salvate. I gestori di password sono esclusi per impostazione predefinita, il monitoraggio può essere disattivato, la conservazione è configurabile e si tengono al massimo 500 voci.
- **Impostazioni, cache e log** — impostazioni di tutte le funzioni, cache della ricerca web, tassi di cambio in cache e file di log locali in `%APPDATA%\com.lumen.launcher\logs`. I log non contengono mai segreti.
- **Segreti** — la chiave API di Brave Search e i segreti delle estensioni sono cifrati con Windows DPAPI per il tuo account Windows su questo PC.

Ricerca, anteprime Quick Look, azioni sui file, comandi di sistema, calcolatrice, conversioni di unità, cronologia appunti, scansione duplicati e le estensioni Developer Tools e Unit Tools lavorano solo su questo PC e non fanno richieste di rete.

### Gli unici casi in cui Lumen manda dati online

Lumen fa richieste HTTPS solo in questi casi:

1. **Ricerca web** — la ricerca web è attiva per impostazione predefinita. Quando digiti una ricerca che non è un risultato locale, un calcolo o una conversione, il testo cercato e la lingua di ricerca vengono inviati al fornitore selezionato:
   - **Wikipedia** (predefinito): l'API REST di ricerca di Wikimedia su `*.wikipedia.org`. Nessun account o chiave API.
   - **Brave Search** (solo se lo selezioni e salvi una chiave API): `api.search.brave.com`, con la tua chiave API nell'intestazione della richiesta.
   Le favicon e le miniature dei risultati vengono caricate dai server del fornitore (per esempio `wikipedia.org` o `imgs.search.brave.com`). I risultati web sono in cache locale per 10 minuti. Se la ricerca web è disattivata, non viene fatta nessuna richiesta web. Le ricerche che sembrano contenere segreti o dati personali (password, chiavi API, chiavi private, indirizzi email, numeri di carta o IBAN) non vengono inviate e non vengono salvate in cache.
2. **Tassi di cambio** — quando i tassi in cache hanno più di 24 ore, o quando premi **Aggiorna ora**, Lumen scarica i tassi di riferimento della Banca Centrale Europea da `api.frankfurter.dev`. La richiesta non contiene dati personali.
3. **Aggiornamenti** — circa 12 secondi dopo l'avvio e quando premi **Controlla aggiornamenti**, Lumen scarica `https://github.com/truesformis/lumen/releases/latest/download/latest.json`. Quando scegli **Scarica e installa**, scarica il programma di installazione e la sua firma dalla stessa release GitHub. GitHub riceve queste richieste come qualsiasi richiesta HTTPS (per esempio indirizzo IP e ora).
4. **Estensioni attive con permesso di rete** — solo per le estensioni che tieni attive:
   - GitHub Explorer invia il testo di ricerca dopo `gh`, `gh user` o `gh issue` a `api.github.com`. Il comando `gh trending` apre solo `github.com/trending` nel browser.
   - Translator invia il testo da tradurre a `api.mymemory.translated.net` (e l'eventuale indirizzo email, se lo imposti nelle sue impostazioni).
   - Qualsiasi altra estensione può contattare solo gli host HTTPS elencati nei suoi permessi `network:<host>`. I suoi provider di ricerca vengono interrogati mentre digiti un trigger corrispondente (o qualsiasi ricerca di almeno 2 caratteri, per i provider senza trigger), oppure quando esegui il suo comando. Le ricerche che sembrano contenere segreti o dati personali vengono ignorate.
   - Developer Tools e Unit Tools lavorano solo su questo PC.
   Disattiva o rimuovi un'estensione per fermare le sue richieste.
5. **Apertura di link** — quando apri un risultato web o di un'estensione, Lumen lo apre nel browser predefinito. Il browser contatta quel sito; Lumen non invia altro.

I server che Lumen contatta possono vedere i dati standard della connessione, come l'indirizzo IP e l'ora della richiesta, come per qualsiasi connessione HTTPS.

### Cosa Lumen non fa mai

- Non invia mai telemetria, analisi, segnalazioni di crash, pubblicità o dati di account.
- Non carica mai online l'indice dei file, il contenuto dei documenti, la cronologia appunti, la cronologia utilizzo o le impostazioni.
- Non contatta mai un host che non sia elencato sopra o dichiarato da un'estensione attiva.
- Non vende e non condivide dati.

### I tuoi controlli

- Ricerca web: **Impostazioni → Ricerca web** (disattiva, cambia fornitore, svuota cache).
- Estensioni: **Impostazioni → Estensioni** (disattiva o rimuovi, controlla i permessi).
- Appunti: **Impostazioni → Appunti** (disattiva il salvataggio, cancella la cronologia, imposta conservazione ed esclusioni).
- **Impostazioni → Sistema → Ripristina impostazioni** riporta ai valori predefiniti e rimuove la chiave di Brave salvata; indice, cronologia appunti e cronologia utilizzo restano.
- Per eliminare tutti i dati locali, chiudi Lumen ed elimina `%APPDATA%\com.lumen.launcher`.

Questo documento descrive Lumen come distribuito in questo repository. Se una versione futura cambia il comportamento di rete, questo file cambia con essa.

---

## Deutsch

Lumen hat kein Benutzerkonto, keine Telemetrie, keine Analyse, keine Absturzberichte und keine Werbung. Lumen lädt nie den Dateiindex, den Dokumenttext, den Zwischenablageverlauf, den Nutzungsverlauf oder die Einstellungen hoch.

### Daten, die auf diesem PC bleiben

Alle Lumen-Daten liegen nur in `%APPDATA%\com.lumen.launcher` auf diesem PC:

- **Suchindex** — Namen, Pfade, Größen, Änderungs- und Erstellungsdatum und das Versteckt-Flag von Dateien und Ordnern in den Ordnern, die du indizieren lässt (standardmäßig Desktop, Dokumente, Downloads, Bilder, Musik und Videos), sowie Text aus unterstützten Dokumenten (TXT, MD, LOG, CSV, JSON, XML, YAML, DOCX und PDF; bis zu 512.000 Zeichen pro Dokument) für die Volltextsuche. Die Duplikatsuche speichert außerdem SHA-256-Hashes.
- **Programmkatalog und Symbole** — App-Namen, Startziele, Argumente, Herausgeber und zwischengespeicherte Symbole.
- **Nutzungsverlauf** — Zähler für Starts und Öffnungen sowie letzte Nutzung, verwendet für die Sortierung der Ergebnisse.
- **Zwischenablageverlauf** — kopierter Text (bis 1 MB), Bilder (PNG, auf 1280 px an der langen Seite verkleinert), Dateipfadlisten (bis 200 Pfade), Name der Quell-Anwendung und Zeit. Einträge, die Windows als ausgeschlossen oder sensibel markiert, werden nie gespeichert. Passwort-Manager sind standardmäßig ausgeschlossen, die Überwachung kann ausgeschaltet werden, die Aufbewahrung ist einstellbar und es werden höchstens 500 Einträge gehalten.
- **Einstellungen, Caches und Protokolle** — Einstellungen aller Funktionen, der Websuche-Cache, zwischengespeicherte Wechselkurse und lokale Protokolldateien in `%APPDATA%\com.lumen.launcher\logs`. Protokolle enthalten nie Geheimnisse.
- **Geheimnisse** — der Brave-Search-API-Schlüssel und Geheimnisse von Erweiterungen sind mit Windows DPAPI für dein Windows-Konto auf diesem PC verschlüsselt.

Suche, Quick-Look-Vorschauen, Dateiaktionen, Systembefehle, Taschenrechner, Einheitenumrechnung, Zwischenablageverlauf, Duplikatsuche und die Erweiterungen Developer Tools und Unit Tools arbeiten nur auf diesem PC und stellen keine Netzwerkanfragen.

### Die einzigen Fälle, in denen Lumen Daten online sendet

Lumen stellt HTTPS-Anfragen nur in diesen Fällen:

1. **Websuche** — die Websuche ist standardmäßig an. Wenn du eine Suche tippst, die kein lokales Ergebnis, keine Berechnung und keine Umrechnung ist, werden der Suchtext und die Suchsprache an den gewählten Anbieter gesendet:
   - **Wikipedia** (Standard): die Wikimedia-REST-Such-API auf `*.wikipedia.org`. Kein Konto und kein API-Schlüssel.
   - **Brave Search** (nur wenn du ihn wählst und einen API-Schlüssel speicherst): `api.search.brave.com`, mit deinem API-Schlüssel im Anfrage-Header.
   Favicons und Miniaturbilder der Ergebnisse werden von den Servern des Anbieters geladen (zum Beispiel `wikipedia.org` oder `imgs.search.brave.com`). Webergebnisse werden 10 Minuten lokal zwischengespeichert. Ist die Websuche aus, wird keine Webanfrage gestellt. Suchanfragen, die wie Geheimnisse oder persönliche Daten aussehen (Passwörter, API-Schlüssel, private Schlüssel, E-Mail-Adressen, Kartennummern oder IBANs), werden weder gesendet noch zwischengespeichert.
2. **Wechselkurse** — wenn zwischengespeicherte Kurse älter als 24 Stunden sind oder du **Jetzt aktualisieren** drückst, lädt Lumen die EZB-Referenzkurse von `api.frankfurter.dev`. Die Anfrage enthält keine personenbezogenen Daten.
3. **Updates** — etwa 12 Sekunden nach dem Start und wenn du **Nach Updates suchen** drückst, lädt Lumen `https://github.com/truesformis/lumen/releases/latest/download/latest.json`. Wenn du **Herunterladen und installieren** wählst, lädt Lumen das Installationsprogramm und seine Signatur aus demselben GitHub-Release. GitHub erhält diese Anfragen wie jede HTTPS-Anfrage (zum Beispiel IP-Adresse und Uhrzeit).
4. **Aktivierte Erweiterungen mit Netzwerkberechtigung** — nur für Erweiterungen, die du aktiviert lässt:
   - GitHub Explorer sendet den Suchtext nach `gh`, `gh user` oder `gh issue` an `api.github.com`. Der Befehl `gh trending` öffnet nur `github.com/trending` im Browser.
   - Translator sendet den zu übersetzenden Text an `api.mymemory.translated.net` (und die optionale E-Mail-Adresse, falls du eine in den Einstellungen angibst).
   - Jede andere Erweiterung kann nur die HTTPS-Hosts kontaktieren, die in ihren `network:<host>`-Berechtigungen stehen. Ihre Suchanbieter werden befragt, während du einen passenden Trigger tippst (oder jede Suche mit mindestens 2 Zeichen bei Anbietern ohne Trigger), oder wenn du ihren Befehl ausführst. Suchanfragen, die wie Geheimnisse oder persönliche Daten aussehen, werden übersprungen.
   - Developer Tools und Unit Tools arbeiten nur auf diesem PC.
   Deaktiviere oder entferne eine Erweiterung, um ihre Anfragen zu stoppen.
5. **Öffnen von Links** — wenn du ein Web- oder Erweiterungsergebnis öffnest, öffnet Lumen es in deinem Standardbrowser. Der Browser kontaktiert dann diese Seite; Lumen sendet nichts weiter.

Server, die Lumen kontaktiert, sehen die üblichen Verbindungsdaten wie IP-Adresse und Uhrzeit der Anfrage, wie bei jeder HTTPS-Verbindung.

### Was Lumen nie tut

- Lumen sendet nie Telemetrie, Analysedaten, Absturzberichte, Werbung oder Kontodaten.
- Lumen lädt nie den Dateiindex, Dokumentinhalte, den Zwischenablageverlauf, den Nutzungsverlauf oder Einstellungen hoch.
- Lumen kontaktiert nie einen Host, der nicht oben steht oder von einer aktivierten Erweiterung deklariert ist.
- Lumen verkauft oder teilt keine Daten.

### Deine Kontrolle

- Websuche: **Einstellungen → Websuche** (ausschalten, Anbieter wechseln, Cache leeren).
- Erweiterungen: **Einstellungen → Erweiterungen** (deaktivieren oder entfernen, Berechtigungen prüfen).
- Zwischenablage: **Einstellungen → Zwischenablage** (Speichern ausschalten, Verlauf löschen, Aufbewahrung und Ausschlüsse einstellen).
- **Einstellungen → System → Einstellungen zurücksetzen** stellt Standardwerte wieder her und entfernt den gespeicherten Brave-Schlüssel; Index, Zwischenablageverlauf und Nutzungsverlauf bleiben.
- Um alle lokalen Daten zu löschen, beende Lumen und lösche `%APPDATA%\com.lumen.launcher`.

Dieses Dokument beschreibt Lumen so, wie es in diesem Repository ausgeliefert wird. Ändert eine neue Version das Netzwerkverhalten, ändert sich diese Datei mit.
