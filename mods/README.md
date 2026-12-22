# WinRust mods

Mods add your own features to WinRust: hotkeys, search commands, timers, reactions to what happens on the PC, widgets on the bar, text expansions.

This fork has no mod store: a mod is a file you put into `%APPDATA%\WinRust\mods` yourself (type `mods` in the search card to open the folder). Scripts (`.rhai`) and command files (`.txt`) are both read each time the search card opens.

## Writing a mod

Put `my-mod.rhai` into that folder and open the search card (Alt+Space): the mod is loaded. Check a file from a terminal:

```powershell
& "C:\Program Files\rs-search\rs-launcher.exe" --check my-mod.rhai
```

### The language

A script mod is a `.rhai` file: the WinRust mod language, [Rhai](https://rhai.rs) with block statements on top. Line ends need no `;`.

```rust
// name: Battery guard
// author: your-github-name
// description: warns when the battery runs low, shows it on the bar
// permissions: system

every 1.min {
    if battery() < 15 { say(`Battery ${battery()}%`) }
}

widget "Battery" 30.sec { `🔋 ${battery()}%` }

hotkey "Win+Shift+B" {
    say(`Battery ${battery()}%, CPU ${cpu()}%, memory ${ram()}%`)
}
```

The head comment (`name`, `author`, `description`, `permissions`) describes the mod. The top level runs once when the mod loads and registers the blocks; the blocks run later.

### Blocks

| Block | Runs |
|---|---|
| `hotkey "Win+Shift+D" { ... }` | on a global shortcut |
| `command "Copy date" { ... }` | from a row in the search card (type part of the name) |
| `every 5.min { ... }` | again and again (`30.sec`, `5.min`, `2.hours`; at least 1 second) |
| `at "09:00" { ... }` | once a day at that time |
| `on window_opened(w) { ... }` | when a window appears (`w` is the window) · needs `windows` |
| `on window_focused(w) { ... }` | when another window comes to the front · needs `windows` |
| `on battery(level) { ... }` | when the battery level changes · needs `system` |
| `on clipboard(text) { ... }` | when the clipboard changes · needs `clipboard` |
| `widget "Name" 30.sec { "text" }` | the block's text shows on the bar, refreshed at that interval (5 s if left out) |
| `search q { [ ... ] }` | adds rows to the search card for the typed text `q`: return a string, an array of strings, or maps `#{title: "...", subtitle: "...", copy: "..."}` / `#{title: "...", open: "https://..."}` |
| `expand ";mail" { "me@example.com" }` | typing the trigger replaces it with the block's text · needs `keyboard` |

### Functions

| Function | | Permission |
|---|---|---|
| `say(text)`, `say(title, text)` | a message box | |
| `open(target)` | a web page (`https://...`), a Settings page (`ms-settings:...`), a shell folder (`shell:...`), a folder or a document. Never a program or a script: returns `false` | |
| `now()`, `today()`, `time()` | `"2026-11-29 12:34:56"`, `"2026-11-29"`, `"12:34"` | |
| `setting(key, default)` | a value the user can change, kept in the mod's settings file | |
| `save(key, value)`, `load(key, default)` | the mod's own memory, kept between restarts | |
| `print(x)` | a line in the mod's log | |
| `copy(text)`, `paste()` | the clipboard | `clipboard` |
| `windows()`, `active()` | the open windows / the one in front: `w.title`, `w.app` (`"chrome"`), `w.pid` | `windows` |
| `w.focus()`, `w.close()`, `w.minimize()`, `w.maximize()`, `w.restore()` | | `windows` |
| `w.snap("left")` | `left`, `right`, `top`, `bottom`, `full` of its screen | `windows` |
| `w.move(x, y, width, height)` | | `windows` |
| `cpu()`, `ram()`, `battery()` | percent (battery `-1` without one) | `system` |
| `play_pause()`, `next_track()`, `previous_track()`, `volume_up()`, `volume_down()`, `mute()` | | `system` |
| `keys("Ctrl+V")` | presses a combo | `keyboard` |
| `type(text)` | types text into the window in front | `keyboard` |
| `fetch(url)` | the text of an https page, only from hosts in the permission; `parse_json(text)` turns JSON into a map | `net:host` |

Everything else is plain Rhai: `let`, `if`, `for`, `while`, functions (`fn name(x) { ... }`), strings (`` `text ${expr}` ``), numbers, arrays, maps.

### Permissions

```rust
// permissions: clipboard, windows, system, keyboard, net:api.open-meteo.com api.github.com
```

Without a permission its functions stop the block with a clear error. There is no review here: read a script before you use it.

What a script mod can never do: start programs, read or write files (beyond its own settings, memory and log), load other code, reach hosts it did not declare, run as administrator. A runaway loop is stopped.

### Errors

Errors name the line and, for a typo, the function you probably meant (`line 4: unknown function cpy — did you mean copy?`).  They go to the mod's log; a failing hotkey or command also says so on screen.

## Command mods (`.txt`)

The simple older format, one line per feature:

```text
hotkey Win+Shift+T = wt.exe
command Restart Explorer = taskkill /f /im explorer.exe
startup Clipboard tool = ditto.exe
```

Commands run like the Run box (Win+R) with your normal rights: unlike scripts they can start any program, so they get a closer review.

Key names (both formats): modifiers `Win`, `Ctrl`, `Alt`, `Shift` (at least one for a hotkey), then a letter, a digit, `F1`–`F24`, `Space`, `Enter`, `Tab`, `Esc`, arrows, `Home`, `End`, `Insert`, `Delete`. A combo another program already holds is skipped.
