# Manual tests

Checks that need a real machine, a real container engine or a human at the keyboard, so no automated test covers them. Each section says what is checked, how, and what must happen. Record the date, host and result in the matching decision section of `container-runtimes.md` or in `PLAN.md`.

## Sleep prevention while a run executes (desktop)

Implemented 2026-11-25, design in `container-runtimes.md` "System sleep during desktop runs". Automated: `cargo test -p macworp_worker sleep_prevention` (fake power source and inhibitor). Not automated: the real OS calls below.

**Rules under test:** while a run executes on mains power the computer is kept awake (idle sleep only); on battery nothing is held; unplugging releases the hold within about 5 s, plugging in takes it back; closing the lid always sleeps; the status bar warns whenever a run executes.

### Setup

1. A laptop (the battery checks need one) with a working container engine: `cargo run -p macworp_worker -- doctor` shows no failure.
2. Start the desktop app: `cd packages/desktop && dx run --desktop --args=-vvv` (the log shows `Keeping the computer awake while workflows run` and `No longer keeping the computer awake`).
3. Create a workflow that runs for several minutes, for example a **Container** workflow on a small image (`alpine`) with the command `sleep 600`. Create a project for it.
4. Charger plugged in, battery not necessarily full.

### 1. Hold on mains power

1. Start the run. In the status bar the badge **Keeping awake** appears within 5 s.
2. macOS: `pmset -g assertions` lists `PreventUserIdleSystemSleep` named `A MAcWorP workflow is running`, owned by the app. Linux: `systemd-inhibit --list` lists the app with reason `A MAcWorP workflow is running`. Windows: `powercfg /requests` lists the app under `SYSTEM`.
3. Let the run end (or cancel it). The badge disappears within 5 s and the assertion is gone from the same command.

### 2. Unplug during a run

1. Start the run on mains power, check step 1.1 and 1.2.
2. Unplug the charger. Within about 5 s the badge changes to **Do not let the computer sleep** (hover shows the full warning) and the assertion disappears. The log shows `No longer keeping the computer awake`.
3. Plug the charger in again. Within about 5 s the badge is **Keeping awake** again and the assertion is back.
4. Cancel the run: badge and assertion are gone.

### 3. Battery from the start

1. Unplug the charger, then start the run.
2. The badge says **Do not let the computer sleep** at once and no assertion is listed.
3. Optional, shows what the warning is about: `pmset sleepnow` (macOS) or suspend from the menu. After wake the run is stuck or failed, the engine VM may need `podman machine start` or a restart of Docker Desktop. Note what you see (run state, log gap, container clock: `podman exec <container> date`).

### 4. Lid close on mains power

1. Start the run on mains power, without an external display.
2. Close the lid. The computer sleeps (the app must not prevent it). Open it after a minute.
3. Note what happens to the run as in 3.3. Expected: the run is not protected, only idle sleep is inhibited.

### 5. Idle sleep is prevented

1. Set the idle sleep time short (macOS: System Settings > Lock Screen or `sudo pmset -a sleep 1` and restore it afterwards; the display may still turn off).
2. Start the run on mains power and leave the computer alone for longer than that time.
3. The computer stays awake and the run keeps going. Without a run it would have slept.

### 6. Several runs and end of run

1. Start two runs (a second project, or queue one) and check that one assertion is listed, not two.
2. When the first ends the assertion stays; when the last ends it is gone.
3. Quit the app during a run: the assertion is gone (the OS releases it with the process).

### Not covered yet

Windows and Linux hosts, a desktop without a battery (must count as mains), a sleep note in the run log after a detected suspend (not implemented).

## Windows desktop app: Explorer button and responsiveness (interactive session)

Not automatable over SSH; run in the Windows VM's console. Context: `container-runtimes.md` "Windows host", PLAN.md P7.

1. Allow the app through Windows Firewall when the prompt appears (otherwise Nextflow/Snakemake runs hang, `doctor` shows `progress-receiver`).
2. `cd packages\desktop && dx run --desktop --args=-vvv`. Create a project, open its page, click **Open in file explorer**: Explorer opens the project folder (no `\\?\` form).
3. Start a Container workflow with `sleep 600`. For the whole run keep clicking through the app: it must stay responsive (the earlier 100 % CPU freeze came from running the UI inside `block_on`). If it freezes, record the symptom, the log and `Get-Process` CPU, and add it to PLAN.md P7.

## Desktop installers (release workflow)

Nothing automated installs the bundles; check each by hand after a dry run (`Release` workflow, `workflow_dispatch`) or a `-rcN` tag.

1. Download the artifact for the OS and compare with `SHA256SUMS`.
2. **Windows (no admin account):** run the `.exe`; install must not ask for elevation, installs under `%LOCALAPPDATA%`, WebView2 present afterwards; SmartScreen "Run anyway" works; Start menu entry has the MAcWorP icon; uninstall removes it.
3. **macOS (arm64):** open the `.dmg`, drag to Applications, first start blocked, right-click Open works, Dock icon is the MAcWorP icon.
4. **Linux:** `chmod +x`, run the AppImage; window opens with the icon; on a host without FUSE `--appimage-extract-and-run` works. Repeat on each desktop (KDE Plasma Wayland and X11, GNOME, XFCE, LXQt, COSMIC; test a new CI build, not a local one): the window has a header bar with the title and minimise/maximise/close buttons, no menu bar and no empty row below the title bar; dragging by the **empty** part of the title bar moves the window (and not only by a button), a double click on it maximizes and restores, the three buttons act on a single click and do not start a drag, resizing from the window edges works, also after maximize and restore. The title bar height is close to other apps of the desktop. The window code is `desktop/src/linux_window.rs`: tao marks every press of the window as handled, so the header bar's own drag handling never runs and the window's raw `event` signal does the dragging; if a desktop shows a dead title bar start there. Record desktop, session type and date.
5. On each: the status bar shows the doctor result of the installed container engine, a `Container` workflow runs, the data folder from the README table is created.

## Starting a stopped engine next to a working one
Rules under test: the runtime details list every runtime with its state; a stopped runtime has a Start button even while another works; no button for a runtime that is not installed; the worker uses the started runtime without restarting the app.
1. Mac: Docker Desktop running, `podman machine stop`. Start the app: the status bar badge shows Docker; open it: Podman is listed as *stopped* with the reason and "Start podman machine ...".
2. Click Start: spinner, then Podman is *in use* and the badge lists both. A Snakemake or Nextflow run works.
3. With a run active the button answers "Workflows are running..." (409), nothing starts.
4. Reverse: quit Docker Desktop, Podman running: Docker is *stopped* with a Start button.
5. Rename the `podman` binary away from `PATH`: Podman is *not installed* with the searched `PATH` and an install link, no Start button.
6. Record host and date in `container-runtimes.md` "Starting a stopped engine".

## SELinux warning (Fedora)
Rules under test: on an enforcing host a Nextflow/CWL run in an unlabelled project folder warns in the run log with the `chcon` command; a labelled folder or the `Container` engine does not.
1. `getenforce` prints `Enforcing`. Create a project in `~/Documents/macworp-test` (label `user_home_t`, check with `ls -dZ`).
2. Start a Nextflow run: the first log line is the SELinux warning with `chcon -R -t container_file_t '...'`; if the run fails with `Not a valid path value`, the error names SELinux.
3. Run the `chcon` command, start again: no warning, run passes.
4. The runtime details show the `selinux` warning in plain words.
5. Record host and date in `container-runtimes.md` "SELinux".

## Look and layout (RUB design, web and desktop)

No automated test renders the UI. Build with `dx serve` (web) and `dx run --desktop`. The styles are embedded at compile time, so a change to `design/rub-design.css` needs a rebuild.

1. **Viewport:** at 1280, 768 and 320 px wide there is no page scrollbar; the sidebar is exactly as high as the window; a long page scrolls only inside the main area, in y only. Resize with a wide table or log open: it scrolls inside its own box.
2. **Burger menu:** below 768 px the sidebar is hidden and a top bar with a burger button appears. The button opens a drawer with a dimmed backdrop; backdrop click, Esc and choosing a page close it.
3. **Theme:** the default is dark. Switch to light in the sidebar footer (or the corner of the login page), reload: the choice stays (web: no dark flash on reload; desktop: restart the app, `ui.toml` in the app data directory holds `theme = "light"`).
4. **Colours:** in both themes, text on blue is white, text on every coloured fill (buttons, badges, alerts, active menu entry) is dark blue. Danger buttons are orange, nothing uses red or accent-coloured text.
5. **Forms and dialogs:** inputs have a visible border and the yellow (dark) / light-blue (light) focus ring; open the confirm dialog, the share dialog, the workflow start dialog and the runtime details: dimmed backdrop, centred panel, bottom sheet on a phone-sized window.
6. **Page header, project page:** Start workflow is a filled button; Reload and Open folder form one button group, Share and Delete another (the reference page has Reload, Open folder and Share). On a narrow window the groups wrap instead of overflowing.
7. **Nested cards:** in the workflow editor a parameter group is a card holding one card per parameter; the inner cards are visibly darker (dark theme) or tinted (light theme) than the group, and their inputs stand out from them.
8. **Start dialog:** parameters have vertical space between them. Opening the file list of a path parameter attaches it directly below the input (square joint, no gap).
9. **Show all (administrators, web):** the switch is in the sidebar footer, applies to the project, workflow and group lists, and is hidden for other users and on the desktop.
10. **Icons:** the buttons in the file browser, workflow editor and run list show icons (offline: unplug the network, no icons may be missing).

## Preview section (web and desktop)
No automated test renders the UI. Put files in a project folder (a run's output works too): `plot.png` with `plot.png.mmdata` containing `{"header": "Coverage", "description": "Reads per base"}`, `big.csv` above 1 MiB, `curve.plotly.json`, `report.html`, `data.json`, `notes.txt`, and a folder `qc/` with `a.plotly.json`, `b.plotly3.json`, `c.plotly4.json` and a `data.json`, plus the sidecar `qc.mmdata` next to it containing `{"viewer": "multi-plot", "header": "Coverage", "description": "Per sample"}`.

1. **Cards:** the project page shows a Preview section below the file browser (and its upload list), one card per file with a viewer kind (not `data.json`). `plot.png` shows the header "Coverage", the description, the badge and the size; the others show their file path as header. The `.mmdata` file is not in the file browser.
2. **Empty folder:** a folder without renderable files and without folders that have a viewer sidecar has no Preview section; the reference data page never has one.
3. **Setting:** the selector in the section header offers Nothing / Files up to / Everything (default: files up to 1 MiB). With "Files up to 0.5 MiB" `big.csv` shows a Show button; Show turns into Hide and back. With "Nothing" every card needs Show, with "Everything" none does. Reload the page (desktop: restart, `ui.toml` holds `auto_render = "up-to:524288"`): the choice stays.
4. **Download:** web: the download button of a card saves the file; desktop: no download button (use the native explorer).
5. **Delete:** delete `plot.png` in the file browser (web): its `.mmdata` is gone from the folder too.
6. **Text:** `notes.txt` (with umlauts, long lines, a Windows line-break variant) is shown in a monospace block of at most 24 rem height that scrolls inside the card; an empty file says "The file is empty."; markup in the file (`<b>x</b>`) is shown literally.
7. **Image:** `plot.png` shows as a thumbnail that fits the card (at most 24 rem high); clicking it opens a full-window viewer. Check zoom with the buttons, `+`/`-` and the mouse wheel (the percentage changes, limits 10 % to 1600 %), drag to move, `R` and the rotate button turn a quarter, `0` and the fit button reset, `Esc` and the close button close it; the keys work without clicking first. Same on the desktop. A GIF shows animated. Desktop: the thumbnail and lightbox load through the `macworp-file` protocol (no token); a missing file shows the browser's broken-image state.
8. **PDF:** `paper.pdf` shows in the browser's viewer in a frame (36 rem high, fit to width) with page navigation, zoom and search; reload the page and open it again (each load must work). Check Chrome, Firefox and Safari, then the desktop app on macOS, Windows and Linux: opening the project page must not open the system browser, and image and PDF must show (the desktop serves them through its own `macworp-file` protocol, answered by the backend; on Windows check that the frame is not handed to the system browser) (on Linux the web view, WebKitGTK, has no PDF viewer: expect a grey message saying so and pointing to the native PDF reader and "Open folder", no empty frame). Try a PDF of 10 MB or more for the time it takes to appear.
9. **SVG:** `figure.svg` shows as an image with the zoom viewer (no scripts run); the "Interactive" switch in the card's header row (hover it for the explanation) shows it in a frame instead. `chart.interactive.svg` (an SVG with `<script>` that shows a tooltip on hover and tries `parent.document` / `fetch` of the API) starts interactive: the tooltip works, the access attempts fail. Same on the desktop; on Windows check the frame is not handed to the system browser.
10. **HTML:** a MultiQC report (`multiqc_report.html` from an nf-core run, several MB) shows in a 40 rem frame, its plots and toolbox work (the page must not hang: sandboxed frames throw on `localStorage` without the shim), no login or API access from inside (`parent.document` and `fetch` of the API fail). The same file downloaded from the file browser is identical to the original (`cmp`). The "open" button on every card: web opens a new tab with the document (pop-up blocker allowed), desktop opens the file in the default application (HTML in the browser, PDF in the PDF reader).
11. **Table (CSV/TSV):** `samples.csv` (quoted field with a comma and a line break, a column of numbers, a column with `007`, an empty cell, a row shorter than the header) and `samples.tsv` show as a table of at most 24 rem height that scrolls inside the card. Numbers are right-aligned, `007` stays `007`, markup in a cell (`<b>x</b>`) is shown literally. The header row has a solid background while rows scroll under it, in the dark and the light theme. A click on a header sorts ascending (arrow up), a second click descending, a third removes the sort, and the table goes back to page 1. With more than 50 rows Previous/Next and the `51–100 of N` label work. An empty file says "The file is empty.". Same on the desktop.
12. **Spreadsheet (XLSX/ODS):** `book.xlsx` and `book.ods` (made in Excel/LibreOffice, with a date column, a formula, an empty sheet) show the sheets as tabs (more than six: a drop-down list). The first sheet is selected; switching sheets starts the table on page 1 without a sort; dates show as `YYYY-MM-DD`, a formula shows its last calculated value. An empty sheet says "The file is empty.". A renamed text file `fake.xlsx` shows "Failed to load the spreadsheet" (no crash). `.xls` and `.xlsb` have no preview. Open `book.xlsx` in Excel (it creates `~$book.xlsx` next to it) and reload the page: the lock file gets no card and is not listed in the file browser either (same for LibreOffice `.~lock.book.ods#` and macOS `._book.xlsx`).
13. **Plotly:** needs the real bundles in `packages/ui_core/assets/` (`plotly-2.min.js`, `plotly-3.min.js`, `plotly-4.min.js`; the files in the repo are placeholders until replaced). Put `a.plotly.json`, `b.plotly2.json`, `c.plotly3.json` and `d.plotly4.json` (each `{"data": [...], "layout": {...}}`: a scatter, a bar chart, a heatmap) in one folder. All four cards draw on the same page, each in a white box; the browser's network tab shows only the app's own asset requests for the bundles (no `cdn.plot.ly`), and only the versions in use are requested. Hover, zoom and the mode bar work; resizing the window redraws the charts; switching the theme leaves them readable. `broken.plotly.json` (`{"data": 1}`) shows "Not a Plotly file: ..."; an empty `data` list draws an empty plot; `x.plotly5.json` gets no card. Hide and show a card repeatedly (no console errors, no leaked charts). A `config` in the file is ignored (`"config": {"editable": true}` does not make the plot editable). Same on the desktop (macOS, Windows, Linux).
14. **Multi viewer:** needs the real Plotly bundles (item 13). `qc/` gets one card (header "Coverage", description "Per sample", badge "Plots", no size or download) with a drop-down listing `a.plotly.json`, `b.plotly3.json`, `c.plotly4.json` (not `data.json`), the first plot drawn. `qc.mmdata` is not in the file browser, `qc/` still opens there. Choosing another entry draws that plot (its own Plotly version, no console errors); repeat several times. Without a `header` in the sidecar the card is titled `qc`. A folder with a sidecar `{"viewer": "multi-plot"}` but no plot files says "No plot files in this folder yet."; sidecars with another or no `viewer` value, or with broken JSON, give no card. A plot file added by a rerun appears after a page reload. Deleting `qc/` in the file browser (web) removes `qc.mmdata` too. Same on the desktop.
15. Until the other viewers exist (see `PLAN.md`, P8) a rendered card of another kind shows "No viewer for ... files yet."

## Demo workflows (web and desktop)
`demo_workflows/` (see its `README.md`) holds one protein-statistics analysis in Nextflow, Snakemake and CWL. Every one writes a file for each preview viewer, so they are the test data of the "Preview section" checks above. Needs podman or Docker and the engine images (`make engine-images-default`); the tool image is built by the worker once the Dockerfile is mapped (README).

1. **Register and run:** follow the README: project with `proteins.fasta`, three workflows on the folder `demo_workflows`, and **the Dockerfile mapped to `macworp-demo/protein-stats:1` in each** (without the mapping Toil aborts on the pull, Snakemake looks the image up on Docker Hub, Nextflow fails with `pull access denied`: try one run without it to see the failure, then add it). The first start of a workflow builds the image (log shows the build; allow a few minutes), later starts skip it. Start each; the run ends `Succeeded` with exit code 0. Nextflow shows 2/2 tasks. Snakemake needs Docker (greyed out on Podman), CWL writes into `<out>/results`.
2. **Same result everywhere:** the `protein_stats.csv` of the three runs is identical (`cmp`); with `missed-cleavages` 0 instead of 1 only `peptides.csv`, the `Peptides` sheets, the `peptides` column, the `digest/` plots and `summary.txt` change.
3. **Every viewer:** open the project folder with the results: the Preview section has a card for `summary.txt`, CSV (three files, `peptides.csv` has several hundred rows), TSV, XLSX, ODS, PNG, BMP, JPEG, WebP, GIF (animated), SVG, interactive SVG, HTML, PDF, five Plotly files (three named for the Plotly.js version of the image's plotly, `.plotly4.json`, plus `length_v2.plotly.json` and `length_v3.plotly3.json`; item 13 still covers the other cases with hand-made files) and the multi viewer "Tryptic peptide masses" (12 entries); cards with a sidecar show its header and description. Then go through the Preview items above against these files (text 6, image 7, PDF 8, SVG 9, HTML 10, table 11, spreadsheet 12, Plotly 13, multi viewer 14).
4. **Sandbox probe:** in the interactive SVG the line under the chart says `parent access blocked`; in `report.html` the visit counter increases on each reload of the card.
5. **Errors:** run with a `fasta` that is not a FASTA file (`notes.txt`): the run fails with `Error: no protein left to analyse` (Snakemake, CWL) or `0 records` (Nextflow `check_fasta`) in the log panel; a rerun with a correct file succeeds and overwrites the results.

## Workflow description (Markdown, web and desktop)

1. Open a workflow in the editor. Enter a description with a heading, a list, a table, a link, `<script>alert(1)</script>`, `<img src=x onerror=alert(1)>`, an `https` image and an `http` image, and `[x](javascript:alert(1))`. Click **Preview**: heading, list, table and link render; script and the `javascript:` link are gone, the `https` image is shown (scaled to the card width), the `http` image is not loaded. Switch back to **Edit**: the text is unchanged.
2. Save and open the start dialog of a project: the description is shown under the engine note, readable in the dark and the light theme (tables, code blocks).
3. The workflow list shows the first line of the description under the name, cut with an ellipsis when long.
4. Paste more than 20 KiB into the description and save: an error is shown, nothing is saved.
5. Click a link in the description: it opens in a new tab (web) / the system browser (desktop), the app does not navigate.

## Workflow start dialog: search and filter (web and desktop)
Needs at least five workflows of two engines (the demo workflows plus copies), one with a description containing a unique word, and a project with a finished run.
1. Open a project and click Start: the dialog opens on the last run's workflow; **Back** shows the list with that workflow outlined and marked "last run". The search field has the focus.
2. Type part of a name in capitals, then part of a description: the list narrows both times, case does not matter. Typing never shows a "Hidden by filter" note.
3. Engine chips list only engines that occur. Select one: only its workflows stay; select two: both show; deselect all: everything shows.
4. Type something that matches nothing: "No workflow matches" with "Clear filters"; the button restores the list and the chips.
5. Each card shows the engine badge and the first line of the description; with sharing on (web) also the owner badge. A workflow whose engine cannot run here (stop the runtime, or an engine the worker lacks) is half transparent, cannot be clicked and shows the reason.
6. Keep a query that hides the last run's workflow, close and reopen the dialog, then **Back**: a note "Hidden by filter: `<name>`" with a "Show" button appears; "Show" clears the filter. Editing the search or a chip removes the note.
7. The query and chips are still set after closing and reopening the dialog, also on another project; a page reload resets them.
8. Keyboard: with exactly one startable match, Enter in the search field opens it; with several, Enter does nothing. Arrow Down/Up move between the search field and the cards, Enter on a card opens it, Esc closes the dialog from anywhere (also in the parameter view).
9. Resume a failed run: no list, no search field, the dialog opens on the run's workflow as before.

## Dialogs (web and desktop)
All dialogs (delete confirmations, Share, Container runtime details, Start/Resume workflow) share the `Modal` component (wireframe `05-dialogs`). Check each of them:
1. **Esc** closes the dialog from anywhere inside it (focus on a button, in an input, in the list).
2. A **click on the dimmed area** outside the dialog closes it; a click inside the dialog (also on text or empty space) does not.
3. **Focus moves in** on open: confirmations start on "Cancel", the start dialog on the search field (list) or the first parameter, Share and Runtime details on their first control.
4. **Tab and Shift+Tab never leave the dialog** (cycle between its controls; the page behind is not reached).
5. **Focus returns** to the button that opened the dialog after closing it (Esc, ×, Cancel, backdrop).
6. Delete confirmations (project, workflow, group, user, account) show a **red Delete button**, "Cancel" on the left, and **Enter on the focused Cancel does not delete**.
7. Small window (below 768px): the dialog is usable, the body scrolls and the footer stays visible (start dialog).

## Forms and Enter (web and desktop)
Every input group is a real `<form>`: Enter submits, a disabled submit button blocks Enter, and the page never reloads.
1. **Login (web):** the username field has the focus; Enter in either field logs in; with an empty field Enter does nothing (no request); a password manager offers to fill (autocomplete `username` / `current-password`). The button reads "Log in".
2. **New project (web, desktop), new group, new user, new workflow:** the first field has the focus on opening; with an empty required field Enter does nothing; with valid input Enter creates and navigates. In the new group and new workflow pages Enter inside the description (multi-line) inserts a line break and does not submit.
3. **Edit user:** Enter in first name, last name or email saves; the Save button in the header does the same; "Set password" and Enter in the password field set the password only when it is not empty.
4. **Edit group:** an owner saves with Enter in the name or with Save; a member (read-only form) cannot save with Enter.
5. **Edit workflow:** Enter in the name or the Save button saves (Editor and Owner); a Viewer saves nothing; the Edit/Preview toggle of the description does not submit anything.
6. **Share dialog:** Enter in the user search does nothing until a user is picked; then Enter (or "Add") grants; picking a user from the list and clicking the clear (x) button do not add anything.
7. **New folder (web file browser):** Enter in the name creates the folder; an empty name keeps the button disabled; the name field empties afterwards.
8. Clicking a label ("Name", "Username", ...) puts the focus in its input.
9. On the desktop (WebView) repeat steps 2 and 3: Enter submits and nothing reloads.

## Destructive actions (web and desktop)
One rule: whole resources (project, workflow, group, user, account) and bulk cleanups are deleted through a confirmation dialog; single items in a list (file or folder, share grant, group member) with a double click; edits inside the workflow editor (parameters, options) at once.
1. **File browser (web):** a single click on "Delete" does nothing, its tooltip says "Double-click to delete"; a double click deletes. Stop the backend, double-click Delete: the tooltip shows "Failed to delete: ..." and the button is clickable again after the backend is back (it did not stay disabled).
2. **Share dialog and group page:** the remove buttons (x) have the tooltip "Double-click to remove access" / "...member", a single click does nothing, a double click removes; a screen reader announces "Remove access (double-click)".
3. **Workflow page:** the Delete button's tooltip reads "Delete workflow integration" and opens the confirmation dialog (red Delete, Cancel focused).
4. **Desktop settings:** "Clean up now" opens "Clean up now?" with "Cancel" and a red "Clean up"; Cancel (or Esc) cleans nothing, "Clean up" cleans and shows the result message.

## Feedback on actions (web and desktop)
One wording and look: every failed action shows a red alert "Failed to `<what you tried>`: `<reason>`" under the page header (`role=alert`); a successful save shows a green "Saved."; a button is disabled and shows a small spinner while its request runs.
1. **Create pages (project, group, user, workflow) and login:** stop the backend, submit: the alert reads "Failed to create the group: ..." (login: "Failed to send request: ..."), never "fetch projects". While the request runs the button is disabled with a spinner (use a throttled network in the browser tools); a second Enter does not send a second request.
2. **Edit user and group:** Save shows "Saved." after success and a failure alert with the backend's reason otherwise; Save, Enable/Disable, Set password, add and remove member are all blocked while one of them runs; "Set password" shows "Password set.".
3. **Edit workflow:** Save shows the spinner and then "Saved."; a failed save reads "Failed to save the workflow integration: ..."; a failed delete reads "Failed to delete the workflow integration: ..." (not "project").
4. **Project page:** a failed start reads "Failed to start the workflow: ..." (Start is disabled with a spinner while it starts); a failed delete reads "Failed to delete the project: ..."; "Open folder" failing reads "Failed to open the file explorer: ...".
5. **Share dialog:** a failed grant reads "Failed to share: ...", a failed remove "Failed to remove access: ..."; "Add" is disabled with a spinner while it runs; the messages are gone when the dialog opens again.
6. **Desktop settings:** "Save limits" shows "Limits saved."; a failed save or cleanup shows the red alert; both buttons are disabled while they run.

## Look: empty states, create buttons, page headers (web and desktop)
1. **Empty lists:** with no projects, groups, workflow integrations (and a user filter that matches nobody) the page shows a centred text ("No projects yet.", "No groups yet.", "No workflow integrations yet.", "No users match.") instead of an empty frame.
2. **Create buttons:** the buttons on the four list pages read "+ New project", "+ New group", "+ New user", "+ New workflow integration" (icon and label, tooltip "Create a new ...").
3. **Page headers:** on the workflow, group and user pages the buttons sit in one row with equal gaps, in the order Save, (Share / Enable-Disable), Delete (red, last); on a narrow window they wrap. Every button has a tooltip ("Save group", "Delete user", ...).
4. **Same words:** the sidebar button and the confirmation button both say "Delete my account".

## Roles and accessibility (web and desktop)
1. **Viewer on a workflow integration** (share a workflow to a second user as Viewer): the page shows "You can view this workflow integration but not change it.", there is no Save button, and every field below the header (name, description, engine, parameters and their add/move/remove buttons) is disabled.
2. **Role badge:** with sharing on, the project and workflow headers show "role: Owner|Editor|Viewer" next to the name; the desktop (no sharing) shows none.
3. **Group member (not owner):** the group page says "You are a member of this group. Only its owner can change it."; name and description are read-only, there is no Save, Delete or member search.
4. **Icon-only buttons** (parameter move up/down/remove, group header buttons, option remove, sample sheet pick/duplicate/remove row) have a tooltip and a screen reader name (VoiceOver/NVDA: "Move up, button"); keyboard Tab reaches them and Space/Enter presses them; none of them submits the page.
5. **Alerts** are announced: a failed action or a load error is read out by a screen reader without moving the focus.

## Desktop settings file migration
1. Quit the desktop app. In its app data directory delete `settings.toml` and create `settings.json` with `{"global_reference_path": "/tmp/mw-ref"}` (a folder you have).
2. Start the app: Settings shows `/tmp/mw-ref` as the global reference folder; `settings.toml` now exists and `settings.json` is gone.
3. Change a storage limit, restart: the value stays and the file is TOML.

## No image pull (web and desktop)
1. In a local Nextflow workflow editor tick "Use images that already exist on the worker": existing image mappings disappear, the list "Images on the worker" appears; unticking clears the list. The checkbox is not shown for a Container workflow, the mapping section is hidden while it is on.
2. Save with the name `-v`: the save is refused ("must not start with `-`").
3. `docker build -t mytool:1 .` on the worker, name it in a Nextflow/CWL workflow with the switch: the run uses it without pulling. Remove the image and run again: the run fails with a registry error, not a build.
4. Snakemake: list `mytool:1` under "Images on the worker", run: the log shows "Converting image mytool:1 ..."; list a missing name: the run fails with "Cannot read image".
5. Set the image limit to 1 and run two other workflows: `mytool:1` is not removed by the clean-up.

## Export and import of workflows (web and desktop)
1. Open a remote (or nf-core) workflow, press Export: web downloads `<name>.macworp-wf-integration.json`, desktop opens the save dialog. The file is JSON with `format_version`, no owner, id or share.
2. On the workflow list press Import and pick the file (as another user, or after deleting the original): the list shows "Imported `<name>`. It is private to you." and the new workflow equals the original (parameters, engine options, source).
3. Export a local workflow: the file has the placeholder `my-workflow` as location, not your folder. Import it: the note says to choose the folder; open it, choose the folder (desktop) or upload the zip (web) and run it.
4. Edit the file: set `format_version` to 2, add a key `"owner": 1`, or put `../../x` as script: each import is refused with a message and nothing is added to the list. A file over 256 KiB is refused.
5. Cancel the desktop save dialog: no error is shown.

## Workflow contact (web and desktop)
1. In the workflow editor type a contact name with spaces ("Dr. Jane Doe"): every space stays while typing. Enter an e-mail, save: both stay after a reload, without leading or trailing spaces. Clear both and save: the fields are empty again.
2. Save with the address `Name <a@b.de>` or `nope`: the save is refused ("The e-mail address is not valid").
3. Open the start dialog of the workflow (as another user it is shared with): "Questions about this workflow: `<name>`, `<address>`" with a mail link that opens the mail program.
4. Export and import the workflow: the contact is kept.

## Copy a workflow (web and desktop)
1. As a user with only the Viewer role on a shared workflow press Copy on its page: the page of "`<name>` (copy)" opens (not the original), you are its Owner, it is not shared, and it is editable.
2. Change the copy and save; the original is unchanged. Delete the copy; the original stays.
3. Web, local workflow: the copy shows the placeholder location and has no files: upload the zip again. Desktop: the copy points to the same folder.

## Snakemake with a built image and a cache path with a space (desktop, macOS)
Rule under test: converting a built image for Snakemake works when the image cache lies below `~/Library/Application Support` (path with a space).
1. Local Snakemake workflow with a `Dockerfile` mapped to an image name (the demo workflows have one) on Docker Desktop.
2. Run it: the log shows "Converting image ... for Snakemake's Apptainer image cache", then the rule runs. Before the fix the run failed with `.../cache/apptainer/.seed-.../image.tar does not exist`.
3. Run it again: "Apptainer image of ... is up to date, not converting again".

## Container runtime per run (host with Docker and Podman, web and desktop)
Rules under test: the runtime is chosen per run from the workflow's list, the engine and what is usable; Podman wins by default; a forced runtime is the only candidate; a stopped runtime is skipped and logged; a run nobody can serve is refused.
Setup: a host with Docker and Podman both running (Linux without SELinux enforcing, or macOS with Docker Desktop and a podman machine), engine images built (`make engine-images-default`), `MACWORP_CONTAINER_RUNTIME` unset.
1. Nextflow workflow, no runtime selected: run it. The log's first line says `Container runtime: podman (first usable runtime ...); skipped docker: a preferred runtime was chosen`, the run panel shows `podman`.
2. Select only **docker** in the editor and save: run again, the line says docker and `skipped podman: excluded by the workflow`, the panel shows `docker`.
3. Snakemake workflow, nothing selected, on macOS: it runs on `docker` (log: `podman: engine unsupported`). On Linux without SELinux it runs on `podman`.
4. Editor: with the connected worker offering only Docker, select Podman only: a warning says none of the selected runtimes is offered, saving works. Select Docker and Podman: no warning (one is enough), the Podman badge still reads "not available here". Select nothing: no warning, the hint says nothing selected is the same as everything selected. `wslc` is disabled for Nextflow. The start dialog of a restricted workflow says "Runs only on ...".
5. Stop the podman machine (or `systemctl --user stop podman.socket`), start a no-runtime Nextflow run: it runs on docker and the log says `podman: stopped`; the app does not start Podman.
6. Server only: stop the Docker worker so only a Podman worker is online, start the docker-only workflow: the start is refused, the error under the start button reads just "This workflow needs Docker. Available for Nextflow: Podman." (no "HTTP 409", no "response text"), no run is queued.
6b. Server only: with the Podman worker's Podman stopped (`systemctl --user stop podman.socket`, restart the worker so it probes again) and a Docker worker online, start a workflow restricted to Podman: the sentence ends with "Podman is installed but not answering on 1 worker." and the workflow carries the same text as its "unavailable" reason in the start dialog (the browser must have loaded `/utilities/engines` after the worker announced). With Podman not installed at all the sentence has no such ending.
7. Start the worker with `--container-runtime docker`: a no-runtime run uses docker and the log says it was forced; a podman-only workflow is refused naming podman.
8. Settings (desktop, macOS): the memory section has an **Engine** dropdown listing Podman and Docker; the slider, the text and the button name the selected one. Change Docker only: only Docker Desktop restarts, Podman keeps its memory, and the other way round. Switching the dropdown resets the slider to that engine's own value. With one engine the dropdown is disabled.
9. Hints: with only Podman usable on macOS, open the start dialog: the Snakemake workflow carries a visible "unavailable" badge with the reason written on the card (nothing to hover), is greyed out and cannot be selected (click and Enter do nothing). The reason says Podman cannot run it outside Linux and, with Docker Desktop stopped, "To run it: start docker" (not installed: "install docker"). The workflow list page shows the same badge with the reason as text under the name; the link still opens the workflow. A workflow restricted to Docker (editor) while only Podman is usable is unavailable too: "This workflow needs Docker. Available for Nextflow: Podman." On Fedora with SELinux enforcing the reason names SELinux. With no runtime running: "No container runtime available: start podman or install docker".
10. Filter (host or server with Docker and Podman online): open the start dialog, unfold **Advanced** below the engine chips: one checkbox per container engine the workers offer (the section is absent with only one engine). Tick Podman only: workflows restricted to Docker disappear, unrestricted ones stay (also Container workflows), "Clear filters" and the "Hidden by filter" note work like for the other filters, the folded header shows "1 filter(s)". Tick Docker too: the list widens again. The choice is kept while the app runs, like the search text. "Run options (advanced)" below a selected workflow still folds and unfolds, now also with the keyboard (Tab to the header, Enter or Space).

After testing: note host and date in `container-runtimes.md` "Runtime choice per run".

## Workflow hub: catalog and install (web and desktop)
Needs a backend whose `hub_url` is an absolute path to a hub directory (`index.json` and `entries/<id>.json`, sample: the absolute path of `hub_template/example/`, four fictional entries of three engines), with entries of at least two engines and shared tags.

1. Sign in on a backend with the default `hub_url` or a directory: the sidebar shows "Workflow hub" (store icon); set `hub_url = ""`, restart the backend, reload the app: the entry is gone, and opening `/hub` directly shows "The workflow hub is turned off on this server." (no red error).
2. Open the page: every entry is a card with title, engine, kind of source, license, summary, tags, version and a `mailto:` contact. With a directory hub a yellow note says it is not the official hub.
3. Type part of a title, a word of a summary and a tag in the search field: the list narrows case-insensitively; a text that matches nothing shows "No workflow matches." with "Clear filters", which restores the list and empties the field.
4. Switch an engine chip on: only that engine's entries stay; a second engine adds its entries; both off shows all. Tag chips narrow further (an entry must carry all selected tags). Only engines and tags that occur in the catalog have a chip.
5. Leave the page and come back (Projects, then Workflow hub): the search text and chips are still set. Reload the browser or restart the app: they are reset.
6. Point `hub_url` at a directory that does not exist, restart: the page shows a red "Failed to load the workflow hub: ..." with the reason; "Reload" tries again.
7. Remote hub only: switch the network off after one successful load, wait past `hub_cache_seconds`, press "Reload": the catalog stays and an info note says it is an older copy.
8. Press "Details and install" on a card: a dialog shows the summary, a yellow "Runs code written by others" note, engine (and pinned engine version), the repository as a link (nf-core: the pipeline name), the pinned version, license, maintainers, contact, the number of parameters and the rendered description. Escape, the × and "Cancel" close it and the focus returns to the card's button.
9. With a directory hub the dialog's note also says the hub is not the official one.
10. Press "Install": the editor of the new workflow opens, named as in the entry, you are its Owner, it is not shared, the source and its version are the ones shown. It is listed under "Workflow integration".
11. Back on the hub page the card shows an "installed" badge, and opening the dialog says "You already have this workflow at this version" with a link. Change the version of your copy in the editor and save: the card shows "other version installed" and the dialog names both versions. Install again: a second copy is created, the first is untouched.
12. Change an entry file in the hub directory after the index was made (edit a character): its dialog shows a red "Failed to load the hub entry" (checksum), Install stays disabled, nothing is created.

13. Desktop: add `hub_url = "/absolute/path/to/hub_template/example"` to `settings.toml` in the app data directory, restart the app: the catalog shows the four sample entries and the "not the official hub" note. Set `hub_url = ""`: after a restart the sidebar has no "Workflow hub". Set `hub_url = "http://example.org"`: the app does not start and names `hub_url` in the message. Remove the key: the official hub again. Start with `--hub-url /absolute/path/to/hub_template/example` (also through `dx serve ... --args`): that directory is used whatever `settings.toml` says; `--hub-url http://example.org` is refused at once.

## LLM provider against a real server (backend)
Design in `docs/adr/0010-llm-integration.md`. The automated tests in `packages/backend/src/llm/http_tests.rs` use a fake server; the ignored test `live_server` asks a real one, so the genai mapping, the key header and the streaming of each provider kind get checked end to end. Needs a reachable LLM server and, for hosted kinds, a real key. The test reads its settings from environment variables:

| Variable | Meaning |
| --- | --- |
| `MACWORP_LLM_KIND` | Provider kind: `openai`, `anthropic`, `gemini`, `mistral`, `openrouter`, `github-models`, `ollama` or `openai-compatible` (default) |
| `MACWORP_LLM_MODEL` | Model name (required) |
| `MACWORP_LLM_BASE_URL` | Endpoint; required for `openai-compatible`, optional for `ollama`, refused for the hosted kinds |
| `MACWORP_LLM_API_KEY` | API key; required for the hosted kinds, optional for the self-hosted ones |

1. Self-hosted server (for example llama.cpp): `MACWORP_LLM_BASE_URL=http://host:8080/v1/ MACWORP_LLM_MODEL=name MACWORP_LLM_API_KEY=key cargo test -p macworp_backend --lib llm::http_tests::live_server -- --ignored --nocapture`. The answer is printed piece by piece and the test passes. Check whether the base URL needs the trailing `/v1/`.
2. Wrong key: the test fails with `the request failed: ...` naming an unauthorized key, and the message contains no URL, header or response body.
3. Nothing listening on the URL (or a wrong host): the test fails with an unreachable-server message, again without the URL.
4. Hosted kinds, one run each with a real key and `MACWORP_LLM_KIND` set (`anthropic`, `gemini`, `openai`, `mistral`, `openrouter`, `github-models`; no `MACWORP_LLM_BASE_URL`): the answer streams. Note which kinds were checked: only the OpenAI-compatible path has been run so far.
5. `MACWORP_LLM_KIND=ollama` against a local Ollama (no key, no URL): the answer streams.

After testing: note kind, host and date in `docs/adr/0010-llm-integration.md`.

## AI help on a failed run (web and desktop)
Design in `docs/adr/0010-llm-integration.md`. Needs a backend with a provider: either `[llm.global_provider]` in the configuration (a self-hosted server such as llama.cpp: `kind = "openai-compatible"`, `base_url`, `model`) or `allow_user_keys = true` with a `key_secret`, plus a failed run with some output (for example a **Container** workflow whose command is `echo "token=abc123 mail me@example.org" >&2; exit 3`). Automated: the endpoint tests in `llm_http_tests.rs` (fake server); not automated: the page, the streaming in a real browser and a real provider.

1. Default configuration (no `[llm]` table): open the failed run in the run panel. Nothing about an AI help is shown.
2. With `[llm.global_provider]`: below the output of the failed run a note names the provider, the model and the destination host and says secrets, e-mail addresses and user names in paths are masked. A running, succeeded or cancelled run shows no help.
3. Press "Explain for users" (plain words: what happened, a line "Who can fix this:" naming you, the workflow author or the administrator, and steps) and then "Explain for experts" (technical: quotes log lines, names the failing step, parameters to check, also ends with who can fix it). The two answers must differ in tone and both must name who can fix it. With a viewer account on the project the user answer tells them to ask an editor or owner. The user answer follows the deployment: on a server (web) it never contains a terminal command and sends installation problems to the administrator; in the desktop app on Windows no terminal command, only Docker Desktop / Podman Desktop and MAcWorP's settings; on macOS graphical steps first and at most one Homebrew command line; on Linux terminal commands. Provoke it with a run that fails for lack of memory (exit code 137) or with a stopped Docker Desktop. The expert answer names the level that failed (tool, engine container, runtime, host) and gives console and graphical routes on the desktop. The pressed button is disabled with a spinner, the answer appears and grows while it arrives (a slow local model can take a minute before the first words). When it is complete the note "Written by an AI ... can be wrong." appears and the pressed button reads "... again". While it streams the answer is plain text; when it is complete it turns into formatted Markdown (headings, lists, `code`, bold). Raw HTML in the answer, such as `<b>` or `<script>`, is dropped, never shown as markup, and links open in a new tab.
4. On the self-hosted server's own log (or with `-vvv` on the backend, request logging on the provider side) check that the log tail it received holds `token=<secret>` and `<email>` instead of the values, and that a home directory reads `/home/<user>`.
5. Select another run, then the failed one again: the earlier answer is gone, the explanation starts fresh. Open the failed run of a project where you are only a viewer: the button works. A user without access gets nothing.
6. Stop the provider and press the button: a red "Failed to explain the failure: The LLM provider cannot be reached" without a URL. Give a wrong key: "... refused the API key". Set `requests_per_hour_per_user = 1` and press twice: "Too many LLM requests, try again in ... seconds".
7. With `allow_user_llms = true` (web): the button "Use my own LLM" opens the dialog; it is in the sidebar user block (above "Delete my account", also without a failed run) and under the failed run's buttons, and both show the same stored provider. Choose a provider, enter a model and a key, save: the note now says "your own key", and the dialog shows "ending in" the last four characters when reopened; the key field is empty. Saving with an empty model or key is not possible. "Remove key" returns to the administrator's provider (or the "not set up" text). Another user does not see this key. Reload the page: the key is still there but never shown.
7a. Own model (web): with `allow_user_llms = true` (needs `key_secret`) the provider list of the dialog has, besides the hosted ones, "Ollama" and "OpenAI-compatible". Choosing one shows the field "Address of your server" and the key is optional. Start Ollama (or `llama-server`) on a machine the **server** can reach (not only your laptop) and enter `http://<host>:11434` (llama.cpp: `http://<host>:8080/v1/`) and the model name. Save, then "Explain for users" on a failed run: the answer comes from your server (check its log), the note under the buttons names the host. Check the refusals: `http://127.0.0.1:11434`, `http://localhost:11434` and `http://169.254.169.254/` are refused with "points into a network the administrator has blocked"; an address with `user:pw@` is refused; an address in a network you add to `blocked_networks` (for example your LAN `192.168.0.0/16`) is refused after a restart even though it was saved before (the next explain fails with a reason, nothing reaches the server). A name that resolves only to blocked addresses is refused too. With `allow_user_llms` off the button is not shown.
8. Desktop: the key dialog is not offered (the providers are managed on the Settings page, see "AI providers on the Settings page").

## AI providers on the Settings page (desktop)
Design in `docs/adr/0010-llm-integration.md` (slice 6). Automated: the route tests with a fake list (`llm_http_tests`), the list, key store and fallback tests in `desktop/src/llm_providers.rs` (in-memory keychain, key file in a temp folder). Not automated: the real keychain of each system, the page and a real provider. Needs a provider to test with, for example your llama.cpp server (kind OpenAI-compatible, address `http://host:8080/v1/`, model name, key if it asks for one) and, if you have one, a hosted key.

1. Open Settings: the section "AI help for failed runs" shows "Off" selected, "No provider yet" and a note that the keys are kept in the keychain (or, on a machine without one, in a file only you can read).
2. Add the llama.cpp server: provider "OpenAI-compatible server", name optional (it defaults to the provider's name), model, address, key. The "+ Add provider" button stays disabled until the model, the address (this kind) and, for hosted kinds, the key are filled. After adding, the form is empty, the key field too, and the list shows the name, kind, model, address and "key ending in ..." (or "key stored" for a short key).
3. "Test connection": a spinner, then a green badge "Answered: ..." (a slow local model may need a minute). With a wrong key the badge is red and says "refused the API key"; with a stopped server "cannot be reached"; neither names a URL or shows a key.
4. Select the provider (radio button). Open a failed run: the note below its output names the provider, the model and the host, and "Explain this failure" works (checks of "AI help on a failed run" apply, with "your own settings" in the note). Select "Off": the failed run shows nothing about the AI help.
5. Add a hosted provider (Anthropic, OpenAI, Gemini, ...): the form shows no address field and requires a key. Adding with a name that exists is refused ("A provider with this name exists") and the first provider's key still works.
6. Remove a provider with a double click on its ×: a single click does nothing. It disappears with its key; if it was selected the AI help is off.
7. Restart the app: providers, the choice and the keys are still there; `settings.toml` in the app data directory holds `[[llm.providers]]` and `selected` but no key (open it and search for the key).
8. Keychain, per system: macOS Keychain Access shows an entry "MAcWorP" `llm-provider:<name>` (the unsigned app may ask once for access: allow); Windows Credential Manager lists `llm-provider:<name>` with target "MAcWorP"; Linux with a secret service (GNOME Keyring, KWallet) shows the entry in Passwords and Keys. Linux without a secret service: on a machine that has one (KDE, GNOME) start the app with `DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent` (unsetting the variable does not help, the default bus path is the same); from SSH onto the VM's screen also set `XDG_RUNTIME_DIR=/run/user/1000` and `WAYLAND_DISPLAY` (the name of the socket in `/run/user/1000`, `wayland-1` on `fedoravm`). The note says the keychain is not available, the key is in `llm-keys.toml` in the app data directory with mode 600 (`ls -l`), and it still works after a restart. Removing a provider removes the entry or the line in the file.

After testing: note system and date in `docs/adr/0010-llm-integration.md`.

## What CI does not cover
CI (`.github/workflows/ci.yml`) has no container runtime on its macOS and Windows runners, so only unit tests run there. Everything that starts a real engine on those systems (podman machine, Docker Desktop, native Windows podman, `wslc`) is checked by hand with the sections above. On Linux, CI runs the `Container` end-to-end test on Docker and Podman; Snakemake and CWL runs are not in CI.

## Documentation site

Not automatable: needs the deployed GitHub Pages site (ADR 0011; the build and link check run in CI as job `docs`).

1. Once: Settings > Pages > Source = "GitHub Actions". Run the **Docs** workflow by hand (`workflow_dispatch`, on the default branch): both jobs green. Afterwards a release tag push must start **Release** and, when that succeeds, **Docs** on the default branch (not on the tag); a dry run of Release (branch `release-dry-run`) must not start a Docs deploy.
2. Open `https://cubimedrub.github.io/macworp/`: it redirects to `latest/`. The page list is the one in `docs/SUMMARY.md`; no ADR, spike or handoff page exists (`.../<default branch>/adr/` is a 404).
3. Light and dark theme, search ("doctor" finds the install page), images of the wireframes page load, no console errors.
4. The version dropdown in the menu bar lists the default branch (e.g. `main`) and `latest`; selecting it on a page opens the same page in that version.
5. After the first release tag: its folder `v<version>/` exists, `latest` is that release, the dropdown lists it, and a pre-release tag (`-rc1`) is listed but not `latest`.
6. In the desktop app and on the web, the sidebar link "Documentation" opens the site in the system browser (desktop) or a new tab (web) at the version of the build (`latest/` in a debug build).
