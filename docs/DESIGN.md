# How Smooth works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible. The mark at the edge of such a list can be dragged: it stays while the
pointer is in the list, grows under it, and the list follows the hand without a spring.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## Notifications

The list in Home is put in order by `toast::group`: one group for each sender, whoever wrote last on top, and in a group those with
the same title are a stack. The state only knows which of them are open (`State::unfolded`) and forgets it when Home opens again. If everything is from one
program, its group is open from the start. `sender` finds the app behind a notification; one without an id goes by its name.

A group is dismissed with a single request to the platform layer. One by one, those still waiting would come back for a moment with the next look.

The list gets taller when there is more in it than fits, but only as far as the calendar stays on the screen. Its height is the same on all
tabs and with every group open, because the panel stands on the bar: anything else would move the button that was just clicked.

## Batteries

`platform/devices.rs` asks four places: Bluetooth, the Xbox driver (which only knows four steps), the reports PlayStation pads send
anyway, and Logitech devices, which answer a question sent to them. It only ever reads. `core/devices.rs` understands the answers,
puts them into one list and decides when a battery is low. All of this is looked at every five minutes and when Windows says that a
device came or went, and only while the island is on the bar or its panel is open. A mouse that sleeps does not answer, so its last
answer counts for three hours.

What is found is kept whole for the settings page, and `[batteries]` decides what of it the bar, the panel and the messages get:
kinds that are switched off and devices hidden by their id are left out, names of one's own are put in. The warnings stay under
`[alerts]`, where they were. With `listen_only` nothing is sent to any device, so those that only tell when asked (Logitech) are
not there. Where only a few steps are known the level is said as a word, or with `steps_as_numbers` as a number with `~` before it:
the same one the bar is drawn with. A percentage that was reported is always shown as it is. An Xbox pad over Bluetooth has one
from Windows, and is then left out of what XInput lists.

A DualSense says nothing about its battery over Bluetooth until a program like Steam switches it to its long reports. Smooth leaves
that switch alone, because older games cannot read those.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

Home shows it by day, below what is kept (`Stash::parts`). It uses the same kinds (`Sort`) as the list under Win+V, and leads there for a search.

The shelf is part of the same list. It is a tab in what the pill opens, or an island of its own, never both (`Config::shelf`). What was dropped
on it is marked (`StashItem::shelf`), so it is opened, copied and dragged by the same code, but it does not grow old and is not swept away with
the rest. A file on it is only a path: the file stays where it is.

A large shelf (`shelf_size = "large"` under `[home]`) shows previews, on the panel and of the three newest things on the bar. They are loaded like icons,
and only for what is in sight. On the bar it takes nothing from the others: `layout::islands` gives it the widest of its forms (`bar::shelf_widths`)
that leaves room for every app, down to the small one, before any app or widget has to go.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

## Folders in Start

The list of all apps can have folders (`core/folders.rs`). They are in the settings, as names with app ids (`[[search.folders]]`), and an app is in one
of them or in none. An id that is not installed is not shown but kept, so an app that is removed and comes back is where it was. A folder
goes with its last id. An open folder takes the place of the list under the search field: it
grows out of its tile while the list behind steps back, and shrinks into it again (`Swap` in `shell/surface.rs`). Escape leads back before it
closes Start, to where the list was scrolled.
Pins and the search do not know about folders.

## Buttons in a row

The stash and the recent files in Start have the same buttons at the end of a row (`Ui::row_buttons`), and one set of switches for both (`[rows]`):
the folder, the menu of the right click, and the X, which is all there is at first. A row without a file leaves the place of the folder empty, so the
others line up. The X of a recent file deletes the shortcuts to it that Windows keeps in its *Recent* folder, never the file, and the next one moves up.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then sets it to hide itself and hides its windows. While the file
   exists there is something to put back.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start (or `smooth --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
A second copy of the program (`--strip`, gone at once) says where the strip is: Windows hands the rectangle over in shared memory, but only
between two processes, and the first `Shell_TrayWnd` it finds is our own.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The islands are one row in the middle of the screen. A pill that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Smooth listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Smooth has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Smooth ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

Some programs ask where their icon is before they open something at it (`Shell_NotifyIconGetRect`). Explorer would answer for a taskbar that is
hidden, and the menu would open in a corner of the screen. So the host answers with the place of the click. The first answer is the place and the
second the size, both as two 16-bit numbers; that was measured.

Others measure the window called `Shell_TrayWnd` and open their menu above it, against its right end. Logitech G HUB is one, and only believes a
taskbar at the bottom if it starts at exactly 0. So with every click our window, which nobody sees, is stretched from there to the icon.

After a start every program is asked to send its icon again (`TaskbarCreated`). A few never listen for that and send it once in their life, so
restarting Smooth would lose them. `tray.json` keeps what was sent, and after six seconds the icons of those that are still running but have
never answered are put back (`core/tray_memory.rs`). A program that is known to answer, or that took its icon away and went on running, is not spoken for.

Quick settings always has them. They can also be an island (`Config::tray`): an arrow that opens them, beside those that are
pinned (`Bar::tray_pins`), or all of the icons, with the arrow for those that do not fit. The island is as small as the arrow until everything else on the bar has its place, and takes what is left over, so no
island and no app gives way to an icon. Icons that come or go are collected for 0.4 seconds first, because each one moves the whole bar.

A program needs the keyboard to show the menu of its icon. A panel has it and hands it on; the bar has to take it first, and gives it back to
the window it came from. Until that menu is gone the bar stays below it. A left click may open a menu too, so it counts the same way, but takes no keyboard.

## Limits and faces

Plan limits are read, not asked for, with one exception further down. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used. Wherever there is room for words, a percentage says which of the two it is.

The exception is Claude Code, once it is switched on. Its status line only exists in a terminal, so whoever uses it in VS Code would never see a number.
`shell/ask.rs` starts the newest one on this computer with `-p /usage`, reads percentages and times from what it prints, and that is all: Claude Code signs in
by itself, and Smooth never sees a token. It answers that command without the model, so it costs nothing. Three things keep it that way:

- The arguments go to the program as they are, never through a shell. A `/usage` that arrives as something else would be a question to the model.
- One of them is `--safe-mode`. Versions too old to have it refuse to start before anything is sent, and Smooth does not start them in the first place:
  the version is in the file of the program.
- If an answer ever reports a turn, a cost or a word from the model, Smooth does not ask again until it restarts, and the settings say so.

It asks when the numbers are older than ten minutes, whoever they came from, and at most once in ten minutes, failures included. With only the bar on show,
Claude Code must also have written to a conversation since the last time. The Claude app and the website use the same limits and Smooth does not see that. So
opening the panel is reason enough by itself, and whoever wants to be told about limits has them looked up every half hour while the bar is on show.
Nothing waits for the answer. After 30 seconds the program is ended with everything it started, and also if Smooth ends in the meantime (`platform/ask.rs`).

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`; it is opened read-only, with the SQLite that comes with Windows, and only when there is a new notification. If that ever stops working, the icon of the app
is shown instead.

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Smooth does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Smooth looks 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `smooth.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `smooth.new.exe`, and has to answer `--version` with `Smooth x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `smooth.old.exe`, the new one to `smooth.exe`.
3. `smooth.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy deletes `smooth.old.exe` once that is over.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

GitHub answers “not found” for a repository that is not public. In that case Smooth asks `gh`, GitHub's own command line tool, if it is installed;
it signs in by itself, and Smooth never sees a token.

## Files

In `%LOCALAPPDATA%\Smooth` (or the folder in `SMOOTH_HOME`):

| | |
|---|---|
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml` |
| `todos.json`, `events.json`, `stash.json`, `screen.json` | your data |
| `stash` | the pictures that were copied |
| `tray.json` | background icons as they were last seen |
| `taskbar.txt` | there only while the taskbar is hidden |
| `timer.json` | there only during an update: the timer that was running |
| `update.json` | which version ran last, and which one you have been told about |
| `claude.json` | the last plan limits Claude Code reported |
| `crash.txt` | the last panic, if there was one; it is not sent anywhere |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

## Trying things

- `smooth --try` starts beside the taskbar and takes no keys.
- `smooth --render <view> out.png [light] [pl] [scale=1.5] [scroll=200] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`, `shelf`, `shelf-large-bar`,
  `month`, `notes`, `notes-groups`, `notes-open`, `notes-stack`, `notes-one`, `stash`, `stash-buttons`, `stash-texts`, `stash-empty`,
  `start`, `start-buttons`, `start-folders`, `start-folder`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `tray`, `tray-arrow`, `tray-more`, `tray-pinned`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `update`, `updating`…
- `smooth --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `SMOOTH_HOME` is the data folder. Two copies with different folders can run at once.
- `SMOOTH_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SMOOTH_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs keys, a renderer for answers, and a good reason to be in a shell.
- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
