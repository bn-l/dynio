# Devlog

## 2026-12-03: Upgrade to Tauri 2.12.7, the newest the end-to-end driver supports

**Why:** the end-to-end test driver (`tauri-plugin-wdio-webdriver`) needs Tauri 2.10 or later.

**Why not 2.13:** every published version of the driver plugin (1.5.1, 2.0.0-next.0) needs `gtk` 0.18 and `webkit2gtk` 2.0 on Linux, and Tauri 2.13 moved to `gtk` 0.19 and `webkit2gtk` 3. A lockfile covers every platform, and two versions of a crate that links the same native library can't both be in it, so adding the plugin makes Cargo pick Tauri 2.12.7. Upstream issue: webdriverio/desktop-mobile#1182. 2.13.0 adds nothing dynio uses (mostly Android, iOS and tray features) and has no security fixes.

**What changed:**
- Tauri 2.9.5 → 2.12.7 (`tauri-build` 2.7.6), the plugins to their latest versions that work with it, and the npm packages to the same major.minor (the Tauri CLI refuses to build when they differ).
- **`rust-version` 1.91**, the highest minimum in the lockfile (`notify-types` 2.3.1; Tauri 2.12 needs 1.90). Cargo's resolver won't pick a version that needs a newer Rust than `rust-version`, so a value that's too low quietly holds upgrades back.
- **`tauri-nspanel`** now comes from crates.io (2.1.1) instead of the `v2.1` git branch. 2.1.1 also tells the window server the panel is non-activating, which setting the style mask alone didn't, and `set_style_mask` now returns an error instead of crashing when AppKit rejects the mask, which dynio logs.

**Gotchas:**
- **The origin check.** Since 2.11.1, a command invoked from a page that isn't the app's own needs a capability, even dynio's own commands. On macOS and Linux the app's origin is `tauri://localhost`; `http://tauri.localhost` is the Windows and Android one. The IPC contract tests sent the Windows one and were refused ("run_program not allowed. Plugin not found"); they now send `tauri://localhost`. The real app loads from `tauri://localhost` (release) or `devUrl` (dev), which both count as its own.
- **Channel messages after a throwing handler.** Since 2.12.3, Tauri keeps delivering channel messages after `onmessage` throws, so a throw can no longer stall a run. `run.ts` still catches its own errors.
- **"web content process terminated"** at the top of the debug log is logged by Tauri whenever it creates a webview, not when anything terminates.
- **Upgrading.** `cargo update -p tauri` stays on the newest version that needs no other locked crate to change; `cargo update -p tauri --precise <version>` moves them too.

## 2026-12-03: Windows: the query went through cmd's parser, and stopping missed the program

**Symptom** (measured on GitHub Actions, `windows-latest`):
- **Queries changed on the way in.** `say "hi"` arrived as `say hi`, `%PATH%` was expanded, and `C:\dir\` arrived as `C:\dir"`.
- **A crafted query could run another command.**
- **`npm` crashed** although it was found: cmd ran the quoted bare name `"npm"`, and the script got the current folder as its own location (`%~dp0`).
- **Stopping killed only `cmd.exe`**, and the program kept running.
- **The old test `empty_arguments_handled` failed too.** The Windows tests had never been run.

**Why it was built that way**: commit 74bd2c7 (2024-07-02) ran commands through `cmd /C "chcp 65001 >nul && …"` so that output is UTF-8: "Windows commands are run in the default shell (cmd) and this needs to be told to go into utf8 mode". That works: non-ASCII output from PowerShell and batch `echo` survived. The command line, though, was pasted together by hand.

**Candidate A** (run the program directly, find `.cmd`/`.bat` names with PATHEXT, stop with `taskkill /T`): everything passed except UTF-8 output. PowerShell printed `é 中文` as `� ??`, and `where` printed `café 中文.txt` as `caf� ??.txt`, which breaks the default Windows example. Only `chcp 65001` gives those programs UTF-8.

**Fix (candidate C)**: every command runs through a fixed two-line helper batch file (`dynio-utf8.cmd` in the temp folder: `@chcp 65001 >nul`, then `@%*`).
- **The program path and arguments are its arguments.** Rust's std launches a batch file with every argument escaped for cmd, or refuses one it can't escape (since Rust 1.77.2, CVE-2024-24576). So queries arrive exactly and can't run anything, and the console is still UTF-8.
- **The program is found with PATHEXT** (`which` crate) and passed as a full path, so `.cmd` shims get their own folder as `%~dp0`.
- **A stop runs `taskkill /T /F`** on the run, ending the helper, the program and anything it started.

**Tests** (`src-tauri/src/tests/windows_commands.rs`, CI job `.github/workflows/windows-tests.yml`):

| Test | Old way | A | C |
|---|---|---|---|
| Query arrives exactly as typed | ✗ | ✓ | ✓ |
| A query can't run another command | ✗ | ✓ | ✓ |
| `npm` found by bare name | ✗ | ✓ | ✓ |
| Batch file gets the query or refuses it | ✗ | ✓ | ✓ |
| Non-ASCII output from PowerShell and batch `echo` | ✓ | ✗ | ✓ |
| `where` lists `café 中文.txt` intact | not run | ✗ | ✓ |
| Stopping ends the program | ✗ | ✓ | ✓ |
| Stopping ends what a batch file started | not run | ✓ | ✓ |

The thirteen awkward queries tested include quotes, `&`, `|`, `<>`, `^`, `%PATH%`, `!x!`, a trailing backslash, non-ASCII and an empty query. `build_windows_command` and its tests, which asserted the old quoting, are gone.

**Gotchas**:
- **Slow runners.** PowerShell can take over 10 s to start on a CI runner, so the tests wait up to 30 s for a run to end instead of sleeping a fixed time.
- **Built-ins.** cmd built-ins (`dir`, `echo`) still aren't programs. With the helper, `command: cmd` and `arguments: ["/C", "dir"]` would run `dir` through a second cmd, which parses the query as a command line again. Use a `.bat` that quotes `"%~1"` instead.

## 2026-12-03: A mistake in the settings crashed dynio at launch, or left it with no commands

**Symptoms** (found in review):
- **Crash at launch, before anything showed.** Any of these did it:
  - `darkMode: yes`, or any bad value in a key only the frontend uses;
  - a typo in `globalShortcut`;
  - a shortcut another app already held (on Windows);
  - a settings file that wasn't valid YAML.
- **No commands at all.** With the backend fixed, the frontend still threw on invalid settings, an unknown `defaultCommand` or an unreadable config file, before installing any config.
- **No window.** `maxWindowWidth: 0` (or negative) made a window with no size.

**Root causes**:
- **Backend.**
  - The Rust `GeneralSettings` parsed every key in the file, frontend-only ones included (`DarkMode` had its own strict deserializer).
  - Startup called `get_general_settings().expect(..)`, `shortcut.parse().expect(..)` and `register(shortcut)?`, and Tauri panics on a setup error.
- **Frontend.** `loadValidateAndInitConfigStores` parsed the command config, then the settings, then checked `defaultCommand`, throwing at the first problem. The stores were only set at the end.
- **No width check** anywhere.

**Fix**:
- **Backend.**
  - `GeneralSettings` only has the six settings the backend uses, with one `Default` and `#[serde(default)]`. Other keys are ignored, as serde does by default.
  - `load_general_settings(dir)` logs a read or parse error and uses the defaults.
  - `usable_window_width` replaces a width that isn't a number with 1300, and anything under 400 with 400.
  - `parse_shortcut` falls back to the platform's default, and a failed registration is logged.
  - `setup_default_files(dir)` and `config_dir_for(xdg, home)` take their folder, so tests no longer change `XDG_CONFIG_HOME` for the whole test process. An empty `XDG_CONFIG_HOME` now counts as unset, per the XDG spec.
- **Frontend.**
  - The command config and the settings each fall back on their own: no commands, or the default settings. Each mistake is reported in the error list.
  - An unknown `defaultCommand` is reported and the first command used.
  - An unreadable config file is reported and the default settings used.
  - The schema has `maxWindowWidth` `@minimum 400`, so a too-small width is reported. Like any invalid setting, it means the default settings are used until it's fixed.

**Tests**:
- **Rust `settings.rs`** (rewritten around the six settings):
  - A bad value in a frontend-only key doesn't stop the backend. This failed on the old code with "darkMode: unknown variant `yes`", the crash itself.
  - The four tests that asserted a bad `darkMode`/`inputFontSize` makes the file fail are now one test that it doesn't.
  - Broken YAML, a wrong type or a missing file give the defaults.
  - The width is replaced when unusable.
  - The defaults are written once and load.
  - A shortcut typo gives the platform default, and both default shortcuts parse.
- **Deleted:** `general_settings_features.rs`. It repeated `settings.rs` and included `invalid_shortcut_panics_on_startup`, which asserted the crash.
- **`config.rs`:** the two `XDG_CONFIG_HOME` tests that changed the environment are replaced by three calls to `config_dir_for`.
- **Frontend `config-file-utils.test.ts`:**
  - The five tests that asserted a throw (invalid YAML, a failed validation, an unknown `defaultCommand`, invalid settings, and the stack trace in the thrown error) now assert the error is reported and usable config installed. The stack-trace test was removed, since nothing is thrown.
  - The three invalid-theme tests now assert the default theme is used.
  - New: invalid settings still load the commands (also with `darkMode: yes`); unreadable files; a too-narrow width.

## 2026-12-03: The tray size lock could freeze the app, and a late open could undo a close

**Symptoms** (found in review, not seen):
- **The app could freeze.** Pressing the hotkey while the tray was opening or closing could freeze it for good.
- **A late open could undo a close.** An open that finished after a later close left the tray store saying "open" in a window sized for no tray.

**Root causes**:
- **The lock (backend).**
  - `open_tray`/`close_tray` were async commands. They held the tray size lock (a tokio `Mutex`) while calling window getters, and from a worker thread those wait for the main thread to answer (tauri-runtime-wry's `getter!`).
  - Showing the window runs on the main thread (global shortcut, tray menu), and it blocked on the same lock with `block_on` (`reposition_to_cursor_monitor`, `sync_tray_size`).
- **The store (frontend).** The `trayOpen` store sets itself to open only after `open_tray` returns, but to closed straight away. A slow open's `.then` ran after the close.

**Fix**:
- **The lock.**
  - `TrayState` is in a `std::sync::Mutex`, held only to copy or update it, and never across a window call.
  - The `block_on` calls are gone.
  - `open_tray`/`close_tray` are non-async, so Tauri runs them on the main thread in arrival order.

  The no-window-calls rule is the real guarantee: on Linux (X11) global-hotkey calls the shortcut handler from its own thread.
- **The store** remembers what was asked for last, and an open that finishes after a close doesn't set it to open.

**Tests**:
- The freeze can't be reproduced with `tauri::test`. Its mock windows answer at once, report visible and ignore resizes, so the fix rests on the lock rule.
- `globals.test.ts`, "stays closed when an earlier open finishes after the close", failed on the old code. The existing close test checked the store before the open had finished, so it couldn't see this.

## 2026-12-03: Command actions without a shell PATH, killed after 10 minutes

**Symptoms** (found in review):
- **Homebrew programs weren't found.** With dynio opened from Finder, a Homebrew program named in an `activateAction: command` wasn't found, though the same name worked as a command.
- **Long-running actions were killed.** A program launched by an action (a video player, say) was killed after 10 minutes.
- **Flaky tests.** The tests failed now and then when they ran alongside each other.

**Root causes**:
- `spawn_detached` didn't get the PATH that `run_program` builds.
- It wrapped the program's wait in a 10-minute timeout that killed it.
- Its limit of 50 was a global counter, read and then raised in two steps. Tests set that counter to its maximum while other tests ran.

**Fix**:
- **`base_command`.** Both commands build their process with it. On macOS/Linux it adds the shell PATH folders (`command_path`: Homebrew, `/usr/local`, `~/.local/bin`, `~/bin`, then dynio's PATH). On Windows it sets `CREATE_NO_WINDOW`. In both cases stdin is `/dev/null`.
- **The limit is a tokio `Semaphore` in managed state (`DetachedSlots`).** `try_acquire_owned` checks and takes a slot in one step. The permit moves into the task that waits for the program, so it's given back when the program exits, or straight away if it can't start.
- **No time limit.**

**Tests**:
- `ipc_contract.rs`: an action's program sees `/opt/homebrew/bin` first on its PATH. This failed on the old code, where it got dynio's own PATH.
- `tests/detached.rs` (replacing the counter tests in `race_conditions.rs`, `ipc.rs` and `commands.rs`): the PATH order, refusing when every slot is taken, giving the slot back after a failed start and after the program exits, and five programs started at once on four threads staying within the limit.
- **Deleted:** `detached_timeout_is_10_minutes`, which asserted the bug.

## 2026-12-03: Activation acted on the wrong text

**Symptoms** (found in review):
- **A long line in a list was activated cut short.** With `maxLineLength` (160 in the `find` command), Enter, Cmd+O and a `command` action got the path cut at 160 characters.
- **An extractor that matched nothing still ran the action.** It reported the error, then ran the action on the whole line. A command meant for the extracted part, like one that deletes its argument, got the whole line instead.

**Root causes**:
- `processListOutput` cut the line before building both `display` and `raw`, and `raw` is what activation uses.
- `activate()` reported a failed match and carried on. A missing group was reported as "failed to extract any text in undefined", and the action then ran with `undefined`.

**Fix**:
- Only `display` is cut. It's cut before ANSI colours become HTML, so no tag is cut in half.
- `activate()` returns after reporting a failed match or an empty group. The window stays up so the error can be seen, and the message names the line.

**Tests**:
- `processListOutput.test.ts`: a 300-character path keeps its whole `raw`. Two tests asserted the bug (that `raw` was cut too) and now expect the whole line.
- `ListDisplay.test.ts`: Enter copies the whole of a line shown shortened.
- `activator.test.ts`, "nothing extracted": no command, copy or open happens, and the window isn't hidden. The old tests only checked the error message.

## 2026-12-03: Output lost or changed on its way in

**Symptoms**:
- **LLM replies lost pieces.**
  - Two identical pieces in a row lost one. `"\n"`, `"\n"` lost a paragraph break.
  - A whole 1 KB chunk vanished when a read ended in the middle of a multi-byte character, or held a byte that isn't valid UTF-8.
- **Line output stopped at the first line that isn't valid UTF-8.** Everything after it was lost, and the command usually died on SIGPIPE.
- **A command that reads stdin hung under `just dev`**, reading the terminal.

**Root causes**:
- `dedup()` ran on every stdout update, including LLM mode's raw pieces. It's meant for line output, where duplicate lines next to each other are removed on purpose.
- `read_and_send_chunks` sent a chunk only if the whole chunk was valid UTF-8.
- `read_and_send_lines` used tokio's `lines()`, which returns an error for invalid UTF-8, and the loop ended on any error.
- Commands inherited dynio's stdin.

**Fix**:
- `dedup()` runs only on line output.
- **Chunks:** the reader keeps the bytes of an unfinished character for the next read, using `Utf8Error::valid_up_to` and `error_len() == None`. Bytes that can never be UTF-8 become U+FFFD.
- **Lines:** they're read with `split(b'\n')`, a trailing `\r` is dropped as `lines()` did, and they're decoded with `from_utf8_lossy`.
- **stdin** is `/dev/null`.

**The 2026-10-16 table bug was probably this.** A separator row streamed as `|---`, `|---`, `|---|` came out as `|---|---|`: two cells under a three-cell header, the exact symptom. The new test "a streamed table separator arrives whole" shows it. `fixTableSeparators` stays, since models do also write wrong separators.

**Tests**:
- **Failed on the old code:**
  - `tests/runs.rs`: identical streamed pieces kept; table separator kept; `cat` gets end of input (it hung until the timeout before).
  - `tests/run_program.rs`: a character cut by the 1024-byte read; a character split across reads (tokio-test's mock reader); invalid bytes as U+FFFD with the text after them kept; reading goes on after a bad line.
- **Passes, and pins the behaviour you rely on:** line output still has repeated lines removed.
- **Changed:** `read_chunks_skips_invalid_utf8_gracefully` asserted the bug (no output at all). It's now `read_chunks_shows_invalid_utf8_as_replacement_characters`.

## 2026-12-03: Runs could leak into each other, and stopping could miss things

**Symptoms** (found in review, none noticed in use):
- Output from a stopped or replaced run could arrive after the next run started and replace its results. If the new run printed nothing, the old results stayed.
- A late message after Esc reopened the tray.
- A stop arriving while the command was starting was lost, and the command ran to the end. An older run could even win over a newer one.
- `exit` could arrive before the last output, so a reply looked finished with text still to come. A 100 ms debounce on `exit` hid most of it.
- Stopping left a program the command started running if the command itself exited on SIGTERM and that program ignored it.
- Under the new channels, an invalid `stderrFilterRegex` would have held up every later message.

**Root causes**:
- Output went out as global events (`stdout`, `stderr`, `exit`) with nothing saying which run they came from.
- `run_program` and `stop_running` were separate async tasks, and the stop handle was stored only after the spawn.
- `exit` was sent when the command exited, without waiting for the readers.
- `stop_child` only sent SIGKILL if the *command* outlived the grace period.
- `finish_flag` was only checked after a line arrived, so a reader waiting on a pipe a leftover program held open never ended.
- The `$trayOpen = true` in the stdout listener came before the `stdoutLock` check.

**Fix**:
- **Per-run channel.** Each run gets its own `tauri::ipc::Channel<RunEvent>` (`onEvent`) instead of global events. Tauri's docs recommend channels for child-process output.
- **Ordered start and stop.** `run_program` and `stop_running` are non-async, so Tauri runs them on the main thread in arrival order. `run_program` stores the new stop handle and stops the previous run before spawning a `run` task. A run stopped before its task starts never spawns.
- **The run task owns its parts.** It owns the command, its readers and collectors. It sends `Exit` only after both readers reach the end of their pipe. On a stop it aborts them (`finish_flag` is gone).
- **Whole-group stop.** `stop_child` takes the process group ID noted at spawn. After SIGTERM it waits for everything in the group to exit, then sends SIGKILL to whatever is left after the grace period.
- **Frontend.**
  - `run.ts` handles the messages. It ignores messages, timers and `invoke` replies that don't belong to the active run's channel.
  - It compiles `stderrFilterRegex` once per run, reporting an invalid one.
  - Its handler can't throw.
  - The exit debounce is gone, since exit is now always last.
  - The empty-update counter resets on every stop.
  - `App.svelte` lost its three listeners; `started` (which nothing listened to) is gone.

**Tests**:
- **Rust (`tests/runs.rs`, `tests/stop_running.rs`)**: output, stderr and exit code on the channel; `Exit` after 2,000 lines; an unstartable program gives `Error` and no `Exit`; a newer run stops the older one, and each run's output stays on its own channel; a stop right after the start is never lost.
- **Rust, failed on the old code**: the background job that ignores SIGTERM is killed; a run whose output a leftover program holds open isn't reported finished, and a stop ends it.
- **Frontend (`run.test.ts`)**: the old stdout and stderr tests moved from `App.test.ts` with the same assertions; output after Esc neither shows nor reopens the tray; replaced runs are ignored, including their late `invoke` reply; an invalid regex is reported once and later messages are still handled.
  - The two exit tests asserted the 100 ms debounce. They now assert that `running` turns false as soon as the run exits.
  - The tests send messages to the real `Channel` through `onmessage`. Tauri's ordering internals have no public typed API.
- **Removed**: two reader tests for `finish_flag`, the App listener-cleanup tests for the removed listeners, and the copied stderr filter in `invalid-regex-handling.test.ts`.

**Gotcha**: `cargo llvm-cov` needs `LLVM_COV`/`LLVM_PROFDATA` pointing at Homebrew's `llvm@23` (this Rust is from Homebrew, so there's no `llvm-tools-preview`).

## 2026-12-03: LaTeX in LLM replies wasn't rendered

**Symptom**: math in GPT replies sometimes showed as raw LaTeX.

**Root cause**: there was no math rendering at all. It only looked intermittent: the `gpt` command sends no system prompt, so GPT writes math either as LaTeX (usually `\(`/`\[`) or in plain Unicode (`A = πr²`), and the Unicode answers looked fine. marked also treats `\(` and `\[` as escaped punctuation, so `\(A = \pi r^2\)` showed as `(A = \pi r^2)`.

**Fix**: KaTeX through a small marked extension (`src/lib/utils/math.ts`).
- **Delimiters:**
  - `\(…\)` inline.
  - `\[…\]` and `$$…$$` display, both within a paragraph and as blocks with the delimiters on their own lines.
  - `$…$` inline, by Pandoc's rule. The opening `$` is followed by a non-space; the closing `$` follows a non-space and isn't followed by a digit. So prices stay text.
  - Bare `\begin{equation|align|alignat|gather|CD}` (and the starred forms), as KaTeX's auto-render accepts them.
- **Block start function:** the block tokenizer has a `start` function, so display math straight after a text line (no blank line, as GPT writes it) isn't swallowed by the paragraph. Lines inside it that look like markdown aren't read as markdown.
- **Unfinished math** stays text until its closing delimiter arrives. Rendered formulas are cached, since the whole reply re-renders on every streamed update.

**Why not `marked-katex-extension`** (5.1.13):
- It only knows `$`/`$$`.
- Its default rules reject `($x$)`, `$x$;` and `$x$-axis`.
- Its `nonStandard` mode makes `$5 and $10` math.
- It requires `katex <0.19`.

**Gotcha**: KaTeX's default output includes a hidden MathML copy with `<semantics>` and `<annotation>`, both on DOMPurify 3.3.1's disallowed list. dynio sanitizes all markdown, so `output: "html"` is used. The test "DOMPurify removes nothing from rendered math" fails with the default output: eight elements were removed.

**Tests** (`tests/lib/utils/markdown.test.ts`, "renderMarkdown math"; `LlmDisplay.test.ts`, math split across stream pieces):
- **Rendering:** each delimiter, display math after a text line and in a list item, the Pandoc `$` cases, bare environments, a typical GPT reply. These failed before the fix.
- **Guards:** prices, `\$`, code spans and fences, `*`/`_` inside math, unfinished math, invalid TeX.
- **Not done yet:** no real reply that showed the problem was available as a fixture, and the KaTeX fonts haven't been checked in the real app's WebKit view.

## 2026-12-03: Esc and switching commands didn't cancel a run that hadn't started yet

**Symptom**: typing and pressing Esc within 30 ms still started the command afterwards, so a conversion or other side effect happened after Esc. Switching commands within 30 ms of typing ran the old text with the *new* command.

**Root cause**: `Input.svelte` waits 30 ms after each key before running (`debouncedRP`), and only cancelled that wait when the component unmounted. Esc (`clearInput`) and switching commands only stopped a run that had already started. The waiting call read the current command's config when it fired, so after a switch it used the new one.

**Fix**: `src/lib/stores/run.ts` owns starting and stopping runs.
- `requestRun` is the 30 ms wait.
- `startRun` is what `runProgram` did.
- `stopRun` cancels the waiting run as well as stopping the started one.
- `clearInput` moved there from `globals.ts` and calls `stopRun`.

The command selector calls `stopRun` too. Both ways of switching commands (the selector and the Cmd/Ctrl+number hotkeys) therefore cancel.

**Tests** (`tests/App.test.ts`, "a run still waiting on the typing delay"): typing then Esc, a hotkey switch, or a selector pick within 30 ms never calls `run_program`. The first three fail on the old code. A fourth checks that a normal pause still runs the command once. The `clearInput` tests moved from `globals.test.ts` to `run.test.ts` unchanged.

## 2026-12-03: `currentDir` was ignored

**Symptom**: none noticed. A command's `currentDir` and an activation command's `commandCurrentDir` had no effect: commands ran in dynio's own folder (`/` when it's opened from Finder).

**Root cause**: Tauri 2 looks up a command's arguments by their camelCase name (the `#[tauri::command]` default, `ArgumentCase::Camel` in tauri-macros). The Rust parameter `current_dir` is therefore read from the key `currentDir`, but `Input.svelte` and `activator.ts` sent `current_dir`. A missing key for an `Option` parameter is just `None`, so nothing complained. The frontend tests mock `invoke` and checked for `current_dir`, so they asserted the bug.

**Fix**: the frontend sends `currentDir`.

**Tests**:
- `Input.test.ts` and `activator.test.ts` expect `currentDir`. Only the cases with a real folder can catch the wrong key: an `undefined` value compares equal to a missing key.
- New `src-tauri/src/tests/ipc_contract.rs` sends the frontend's exact JSON through Tauri's own argument handling (`tauri::test::get_ipc_response`) and checks the folder the command ran in. Sending `current_dir` instead makes it fail.

## 2026-12-01: Hotkeys fired with extra modifiers held

**Symptom**: Cmd+Enter ran the activate action twice in list and single mode (noted under 2026-10-03, "Related, not fixed"). For a `command` action that ran the command twice. It also blocked adding Shift+Enter for a second action, which would have run the first action as well.

**Root cause**: `hotkeys` checked that the modifiers a binding lists are down, but not that the others are up. A plain Enter binding matched Cmd+Enter, Shift+Enter and any other Enter.

**Fix**: a modifier the binding doesn't list must be up. `CmdOrCtrl` allows Control and Meta. Shift is still ignored for a typed character matched by key ("a" or "A"), because there Shift only changes which character it is.

**Behaviour change**: Shift+Arrow and Alt+Escape no longer act like Arrow and Escape. No binding relied on that.

**Tests** (not run yet): `hotkeys.test.ts` "modifiers the binding does not list must be up". ListDisplay and SingleDisplay "Cmd+Enter activates/copies once, not twice".

## 2026-10-16: Tables in LLM replies shown as plain text

**Symptom**: a GPT reply's table showed as lines of pipes instead of a table.

**Root cause**: the reply had three header cells but only two separator cells (`|---|---|`). GFM only recognizes a table when the header row and the separator row have the same number of cells, so marked (like GitHub) rendered the lines as a paragraph. Not a marked bug, but a common slip in model output.

**Fix**: `renderMarkdown` fixes such separators before marked parses the text (`fixTableSeparators`, in marked's `hooks.preprocess`). It adds missing `---` cells or drops extra ones, keeping `:` alignment. It only changes the line after a table's first row, so a body row of dashes stays as it is, and it skips fenced code.

**Tests** (`tests/lib/utils/markdown.test.ts`, "separator line with the wrong number of cells"), not run yet: the reply that showed it, too many cells, alignment kept, fenced code left alone, a body row of dashes left alone, and a `---` heading underline under a line with a pipe.

## 2026-10-04: The status bar disappeared when a list gave way to "No output"

**Symptom**: In find, typing `ukr` and then deleting the "r" sometimes made the panel jump. The list (and its scrollbar) gave way to "No output", and at the same moment the status bar disappeared, so the content area grew by 45 px and everything recentred. Typing `uk` straight away showed "No output" with "esc to clear" in the status bar, so the panel looked different depending on how you got there.

**Root cause**: when the output empties, a reactive block in `App.svelte` puts up "esc to clear". Svelte then destroys `ListDisplay`, whose `onDestroy` cleared the status bar whatever was in it, wiping App's hint. With nothing in it, `Tray` hides the status bar. `SingleDisplay` and `CmdSelector` had the same `onDestroy`.

**Not the cause**: the scrollbar. `overflow-y: scroll` keeps its space whether or not the list can scroll. I checked in a real WKWebView at the window's size, with both macOS scroll bar styles (macOS switches between them when a mouse is connected): the content width doesn't change, and a list going from scrolling to fitting doesn't move its rows (compared pixel by pixel).

**Fix**: each of the three components remembers the status it last set and, when it's destroyed, clears the status bar only if it still shows that (`clearStatusBarIfShowing` in `globals.ts`).

**Tests** (not run yet):
- New in `tests/App.test.ts`: "keeps "esc to clear" when a list gives way to no output". It fails on the old code.
- The three "clears status bar on destroy" tests (ListDisplay, SingleDisplay, CmdSelector) set a status the component hadn't set and expected it to be cleared, which is the bug. Each is now two tests: the component clears its own status, and it leaves one that was set after it.

## 2026-10-04: Stopping a command left the programs it started running

**Symptom**: My find command starts a new search on every keystroke, and the searches it replaced kept going. dynio stopped the script, but its `mdfind` and `fzf` ran on to the end, so typing `settings` left up to six Spotlight searches competing with the one being shown. Any script with a pipeline did the same; the README's to-mp4 example kept converting after Esc.

**Root cause**: `run_program` stopped a command with `child.kill()`, which only SIGKILLs the process it started. The programs that process started were left running.

**Fix**: each command now runs in its own process group (`process_group(0)`), and `stop_child` signals the whole group. It sends SIGTERM first, so scripts can clean up with `trap`, then SIGKILL if the command is still running after `STOP_GRACE` (5 s). Windows has no process groups, so there it still kills just the command.

**Why not SIGKILL the group straight away**: SIGKILL can't be caught. My srconv script relied on only ffmpeg being killed: its progress reader was a separate process that survived, noticed, and deleted the half-written file. Killing the whole group outright would have left those files behind. Now srconv deletes the file in a `trap`. The grace is 5 s because ffmpeg takes about 1.3 s to finish writing after SIGTERM (x264 `veryslow`).

**Gotchas**:
- The group has to be created when the command starts. Otherwise the command is in dynio's own group, and signalling "its group" stops dynio.
- macOS returns EPERM from `killpg` when everything in the group has exited but the command hasn't been waited for yet, so `stop_child` ignores errors.
- bash postpones a trap until the command it's running in the foreground finishes, so srconv starts ffmpeg with `&`, `wait`s for it, and its trap kills ffmpeg straight away.
- srconv's new version needs this dynio. With an older one, stopping srconv kills only bash and ffmpeg converts to the end.

**Tests** (`src-tauri/src/tests/stop_running.rs`, `process_group`), not run yet:
- Through the real `run_program` and `stop_running`: a `sleep` the script started in the background is stopped too, and a script's `trap ... TERM` runs.
- `stop_child` kills a command that ignores SIGTERM once the grace period is up, and returns at once for a command that has already exited.

## 2026-10-03: Cmd+O ran the activate action on the folder instead of opening it

**Symptom**: With `isPath: true`, Cmd/Ctrl+O (and right-click in list mode) is documented as "open containing folder", but it only did that for `activateAction: open`. With `copy` it copied the folder's path. With `command` it ran the command with the folder as its argument. That was dangerous for a command that deletes its argument: a "move the original to the Trash" command would have been handed the folder.

**Root cause**: `activate()` replaced the text with its parent folder (`trim_path`) and then did the configured action with it, the same as for Enter.

**Fix**: when `openContaining` is set, `activate()` always opens the folder with `openPath` and skips the action.

**Behaviour change**: in my find command (`activateAction: command`, the frecency script), Cmd+O used to run that script on the folder, which recorded the folder as opened and then opened it. Now it just opens the folder.

**Tests** (`tests/lib/utils/activator.test.ts`): two tests asserted the old behaviour and now assert the new one. "passes trimmed path to copy action" is now "opens the folder for the copy action too", and "passes parent directory to command" is now "opens the folder instead of running the command", which also checks that `spawn_detached` isn't called.

## 2026-10-03: Cmd+Enter also re-ran runOnEnter commands

**Symptom**: For a command with `runOnEnter`, Cmd/Ctrl+Enter (activate the output) also started the command again. In the README's `to_mp4` example, Cmd+Enter opened the converted file and restarted the conversion, which overwrote that file. Found while planning a "Cmd+Enter moves the original to the Trash" action for a screen recording converter, where the re-run would convert the file being trashed.

**Root cause**: `Input.svelte`'s keydown handler ran the command on any Enter without looking at modifier keys. The same keypress then bubbled up to the display's Cmd+Enter handler on `<body>`, which activated the output, so both happened (the re-run 30 ms later, after the debounce).

**Fix**: the input only runs the command on plain Enter (`!event.metaKey && !event.ctrlKey`, matching the displays' `CmdOrCtrl`).

**Regression tests** (`tests/Bar/Input.test.ts`): with `runOnEnter`, Cmd+Enter and Ctrl+Enter don't call `run_program`.

**Related, not fixed**: the `hotkeys` action doesn't check that modifiers it wasn't given are *up*, so a handler for plain Enter also fires on Cmd+Enter. Without `runOnEnter`, Cmd+Enter therefore activates twice in single mode (the Enter and the Cmd+Enter handler). It's harmless for copy/open, but a `command` action runs twice.

## 2026-10-02: macOS privacy permissions lost on every update

**Symptom**: After an update, commands using Spotlight (`mdfind`) stopped finding files in Desktop, Documents and Downloads. There was no prompt and no error, just fewer results. Touching those folders from a command (`ls ~/Desktop ...`) brought the prompts back, but only until the next update.

**Root cause**: Release builds were only linker-signed (ad-hoc). macOS identifies an ad-hoc app by a hash of that exact build, and stores that hash with each privacy permission it grants. Every new build has a new hash, so the old grants stopped applying. `mdfind` never triggers a prompt: Spotlight just leaves out results the app isn't allowed to see. TCC.db had the grants pinned to `cdhash d601b0bc…` while the installed 1.7.0 was `cdhash 759e7a85…`.

**Fix**: Releases are still ad-hoc signed. Only my own install is re-signed, with my local self-signed certificate ("Local Dev Signing"), after every `brew install` / `brew upgrade`:
- `just sign-installed` quits the installed app if it's running, signs `/Applications/dynio.app`, and reopens it if it was running. The app's code identity is then `identifier "com.dynio.net" and certificate root = H"2b4e4707…"`, the same for every build, so permissions granted once carry over to later versions.
- Permissions have to be granted *after* signing, because macOS stores the identity the app had at the time. dynio only gets Desktop, Documents and Downloads (Files & Folders), not Full Disk Access. Files & Folders entries can't be added by hand in System Settings; they only appear after the app asks. My find script (`~/.config/dynio/scripts/custom-find.sh`) has a commented-out `ls` of the three folders for this. I uncommented it, did one search, allowed the three prompts (stored against the certificate, not the build), and commented it out again. That's back to the old setup, except it no longer needs redoing after every update.
- `src-tauri/Info.plist` (merged by Tauri) adds usage descriptions for Desktop, Documents, Downloads, removable and network drives, so the prompts say why.

**Decisions**:
- **Signing is for my machine only.** CI doesn't sign anything. Other people who install dynio get the ad-hoc build and lose permissions on each update, as before. They can sign their own install with their own certificate (`just sign-installed "<their identity>"`) or re-grant after each update.
- **The certificate isn't backed up.** If it's ever lost or replaced, there's nothing to recover: sign with whatever certificate there is now, then grant the permissions again (`tccutil reset All com.dynio.net`, then uncomment the `ls` line in the find script, do one search, allow the three prompts and comment it out again).

**Gotchas**:
- If I forget to re-sign after an upgrade, the original symptom comes back: no error, just missing results (the unsigned build is a different app to macOS). Running `just sign-installed` fixes it without re-granting, because nothing asked, so the stored permissions were never touched. dynio's built-in updater is disabled (`App.svelte`), so Homebrew is the only thing that replaces the app.
- `signingIdentity: "-"` (ad-hoc, what Tauri's docs suggest without an Apple account) doesn't help. An ad-hoc identity is always the build hash.
- If CI signing is ever wanted with a self-signed certificate, Tauri's own `APPLE_CERTIFICATE` import can't be used. After importing, it only looks for Apple-issued certificate names (`Developer ID Application:`, `Apple Development:`, ...) and fails on a self-signed one. The workflow would have to import the certificate into a keychain itself and pass only `APPLE_SIGNING_IDENTITY`.
- Dev builds (`just dev`) are separate apps as far as permissions go, so they won't see protected folders.

**Checked**: two copies of the app with different build hashes, signed with the same certificate, had the same code identity and passed `codesign --verify --strict`.

## 2026-10-02: Single mode squashed output onto one line

**Symptom**: Multi-line output in single mode showed as one paragraph. Lines "one", "two" and "three" read "one two three", and pretty-printed JSON (`json: true` without `jsonPath`) lost its line breaks and indentation. Found while making the ffmpeg demo, whose progress is one line per step.

**Root cause**: `processSingleOutput` joins the lines with `\n`, but the text is shown in a normal `<div>`, which collapses newlines and runs of spaces like any HTML text.

**Fix**: `white-space: pre-wrap` on `#singleDisplay` (as `Stderr.svelte` already had). Checked in WebKit: three lines now take three line-heights. No unit test, since jsdom doesn't lay out text.

**Gotcha found at the same time**: single mode's `json` option defaults to `true` (schema), so a command with plain-text output needs `json: false` or every run logs "JSON Parse error". The README examples set it.

## 2026-10-02: Window not centred on launch

**Symptom**: On launch the bar appeared off-centre, wherever it had last been dragged, instead of in the middle of the screen.

**Root cause**: Since 2026-05-30, drag positions were written to `window-placement.yaml` and restored on launch as well as on reveal. One drag moved every later launch, including across the dev build and the installed app, which share the file. Separately, when there was no drag position (or `reshowInCenter` was on), reveal centred the window at its *current* height. With the tray still open, that centred the tall window and put the bar about 158pt higher than usual.

**Fix**:
- Drag positions are kept in memory only (`WindowPlacementStore` managed state). Every launch starts centred, and drags are remembered until quit. `window-placement.yaml` is no longer read or written.
- `show_position_for_monitor` takes the closed bar size and the real window size separately. Centring always uses the bar; the real size is only used to keep the window on screen.
- Startup calls the same function with no drag position, so launch → hide → show doesn't jump.
- `setup_main_window` now logs where it put the window. Startup wasn't logged before, which made this hard to diagnose.

**Regression tests** (`tests/window.rs`):
- The centred bar lands in the same place whether the tray is open or closed.
- `reshowInCenter` centres the bar, not the open tray.
- A centred open tray is moved up to stay on a short monitor.

## 2026-05-30: Drag smoothness + saved placement with tray height changes

**Symptom**: Dragging the bar was choppy and used too much CPU after switching to a custom JS mousemove loop. The same change also reintroduced a position drift bug: if the tray expanded, the window was hidden, and the empty state caused the tray to close before the next reveal, the bar could jump lower on show.

**Root cause (drag)**: The drag path sent a Tauri IPC command on every `mousemove` and moved the window manually from JS. A later attempted fix incorrectly routed Tauri's native drag through a backend command, which delayed the drag start enough that the bar no longer tracked the pointer cleanly. Another attempted fix added backend center snapping from `WindowEvent::Moved`, which called `set_position` while the OS native drag was in progress and could fight the pointer.

**Root cause (reveal jump)**: Saved placement was stored as a ratio of the monitor's available area after subtracting the current window height. Dragging while the tray was open saved a ratio using the tall tray height; revealing later with only the closed bar height converted that same ratio into a lower top-left y position. Startup also had a separate placement path that ignored saved monitor placement and centered on the primary monitor, while hotkey reveal used the saved cursor-monitor placement; that made `launch -> hide -> show` jump to a different location.

**Fix**:
- Call Tauri's native `startDragging()` directly from the frontend `mousedown` handler so the OS drag starts in the pointer event.
- Observe backend `WindowEvent::Moved` events only to remember the last drag position for persistence instead of sending frontend mousemove IPC.
- Persist placement at drag finish instead of writing the placement file on every move.
- Keep only one fallback finish watcher per drag, so missed mouseup/blur cleanup does not create per-move background work.
- Store saved placements as monitor-relative top-left ratios, not available-area ratios, so changing between open tray and closed bar heights preserves the bar's top position.
- When there is no saved placement yet, center on the cursor monitor instead of preserving a hidden window position that may already have drifted.
- Use the same cursor-monitor saved-placement logic on startup and hotkey reveal, so first hide/show is not a transition from startup-center to saved placement.
- Removed center snapping from the backend drag path. The move handler no longer calls `set_position` while native drag is in progress.

**Regression tests**:
- DragSpot tests assert no backend `update_window_drag` mousemove loop and require direct frontend `startDragging()`.
- Window drag tests assert that near-center move positions are recorded unchanged, with no center snap adjustment.
- Window placement tests assert that startup and first reveal use the same saved placement.
- Window placement tests assert that restoring a saved placement after changing from open-tray height to closed-bar height keeps the same top y position.
- Window placement tests assert that reveal without a saved placement uses center instead of a drifted hidden position.

## 2026-02-26: NSPanel position drift on show + theme not updating

**Symptom**: The input bar would sometimes appear near the bottom of the screen instead of centered. Happened intermittently after hiding the window while the tray was open. Separately, switching system theme (dark↔light) while the window was hidden didn't take effect on next show.

**Root cause (position)**: Two things conspired:
1. `close_tray` resized the hidden NSPanel (shrinking height). macOS responded by shifting the y-position down by the height difference (anchoring the bottom edge). `set_position` after `set_size` didn't reliably stick on hidden panels.
2. `reposition_to_cursor_monitor` had a "same monitor, skip" early return. Since the drifted window was still on the same monitor, the bad position was preserved.

Fix #1 alone (deferring resize while hidden + `sync_tray_size` on show) wasn't enough because the NSPanel position also drifted between hide/show for other reasons (e.g. system appearance changes). The real fix was removing the same-monitor skip entirely so the window always re-centers when shown.

**Root cause (theme)**: `window.matchMedia('prefers-color-scheme: dark')` `change` events don't fire inside a hidden NSPanel. So if the system theme changed while hidden, `systemPrefersDark` stayed stale.

**Fix (position)**: Three changes in `main.rs`:
- `open_tray`/`close_tray`: skip resize when window is hidden, only update `currently_open` flag
- New `sync_tray_size` helper: applies deferred resize before showing (safety net)
- `reposition_to_cursor_monitor`: always reposition — removed the same-monitor early return

**Fix (theme)**: In `App.svelte`, added a `main_hide_unhide` listener that re-checks `mediaQuery.matches` on every `unhide` event.
