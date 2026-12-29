# Keyhop

**The mouse, on your keyboard, for macOS.** Type a place to click it, label every button and link, or steer the pointer with `H` `J` `K` `L`. It works everywhere, password fields and system prompts included, so your hands can stay on the keyboard all day. Written in Rust without a single dependency.

![Clicking with the grid, also from inside a password field, then with hints, dragging and scrolling in free mode, and the grid over a system prompt](docs/demo.webp)

## Passwords, too

Signing in is where life without a mouse tends to end: while a password field has the keyboard, macOS keeps what you type from every other program, tools like this one included. With Keyhop it just goes on.

- **Type your password, tap <kbd>⌘</kbd>, click *Sign in*.** No need to leave the field first. The grid, hints and free mode open right there, as fast as anywhere else.
- **The two do not get in each other's way.** What you type for the grid goes to Keyhop and not into the password. When you are done, the field has the keyboard again, with your password as it was.
- **Prompts are no wall.** The grid is above permission alerts and administrator prompts, where you can see it, and clicks their buttons.
- **Your password stays yours.** With nothing open, Keyhop hears only modifier keys such as ⌘, and other keys only while one of them is held that opens something, and a moment after, to tell ⌘C from a tap. It never uses the network.

[How that works, and its limits](#password-fields-and-prompts).

## Install

```sh
brew tap matthewgson/tap
brew trust matthewgson/tap          # if your Homebrew has this command: it loads no other people's formulae without it
brew install matthewgson/tap/keyhop
brew services start keyhop          # now, and at every login
keyhop permissions                  # shows where to allow it, and waits until you have
```

Keyhop needs one permission, to hear its keys and to move the pointer (and another only if you use it for the [volume of a monitor](#volume-and-brightness-of-any-monitor) that has none). It is in System Settings > Privacy & Security:

- **macOS 27:** **System & App Protection Override**. The page that is still called Accessibility is only for screen readers and the like, and Keyhop is not in it.
- **macOS 26 and before:** **Accessibility**.

macOS does not always ask, nor put Keyhop in the list. Then drag it there from the Finder window that `keyhop permissions` opens, or click **+**. Keyhop starts by itself once it is allowed.

**Coming from Karabiner-Elements or Mouseless?** Quit them first: two programs that change the same keys get in each other's way.

It never uses the network. To update: `brew upgrade keyhop && brew services restart keyhop`. To remove it: `brew services stop keyhop && brew uninstall keyhop`.

This is a first release, tested only on macOS 26 with a US keyboard layout. It needs Apple silicon and should run on macOS 15 or later; please report what you find.

## Three ways to click

| Press | For |
|---|---|
| tap left <kbd>⌘</kbd> | **the grid**: any place on the screen, in three keys |
| tap left <kbd>⌘</kbd> twice | **hints**: a label on everything that can be clicked in the front window, or on the desktop's files and folders if there is none |
| tap right <kbd>⌥</kbd> | **free mode**: move, drag and scroll |

A tap is the key alone, pressed and let go of. ⌘C and the like stay as they are, also if you let go of ⌘ a little too early: the grid waits 0.2 seconds for a second tap, and any other key or a click calls it off. `twice` under `[timing]` changes that time. With another key for hints, such as `hints = 'f13'` under `[start]`, the grid opens at once.

**The grid.** Type the two letters of the box over your target, then a place inside it. The last key clicks. <kbd>Space</kbd> clicks in the middle of what you have typed so far, which is often enough for a button. With right <kbd>⌥</kbd> held, it is a right click. <kbd>Esc</kbd> after two keys moves the pointer there without a click. <kbd>⌫</kbd> takes a key back. With several displays, a tap on the left or right <kbd>⇧</kbd> goes to the next one.

There are three grids, about equally exact. <kbd>⇥</kbd> goes from one to the next while a grid is open, and Keyhop remembers which one you used last:

| | First key | Second key | Third key |
|---|---|---|---|
| **Columns** | the column, on the home row | the row | a place in the box, as on the keyboard |
| **Steps** | a block, where the key is on the keyboard | one of nine steps down, with either hand | a place in the box, as on the keyboard |
| **Stairs** | a block, where the key is on the keyboard | a line; the letters go down like stairs, each at its finger | left to right on the home row |

The screen below gets a little darker. After each key, everything around what you have picked gets darker still, brackets close in on it, and the letters for the next key pop up inside. A small ring shows where the click went. None of this delays a key: type as fast as you like. `effects = 0` under `[look]` turns the movements off, and `dim` says how dark the screen gets. *Reduce motion* in macOS also turns the movements off, unless your settings say how long they should take.

**Hints.** Type a label to click it. With <kbd>⇧</kbd> held, a link opens in a new tab. For files, folders and rows of a list, press the label's last key once more right away: a double click, which opens them. A beep means that there is nothing to click, or that the app did not answer. Open menus, the menu bar and the Dock have no hints; the grid reaches them. On the desktop, what is behind a window has none either.

**Free mode.** An orange ring around the pointer shows that it is on.

| Key | |
|---|---|
| <kbd>H</kbd> <kbd>J</kbd> <kbd>K</kbd> <kbd>L</kbd> | move |
| <kbd>S</kbd> <kbd>D</kbd> <kbd>F</kbd> held | faster: the more of them, the faster |
| <kbd>A</kbd> held | slower |
| <kbd>Space</kbd> | click; twice for a double click, held to drag |
| <kbd>G</kbd> | right click |
| <kbd>M</kbd> <kbd>,</kbd> <kbd>N</kbd> <kbd>.</kbd> | scroll down, up, left, right |
| <kbd>Esc</kbd> | leave. It also ends after 20 seconds without use |

Shortcuts still reach the app meanwhile, and ⌘-click works.

## Settings

Every key above can be another one, and speeds, timing and looks have sliders. `keyhop settings` opens this window:

<img src="docs/settings.png" width="620" alt="The settings window: sliders on the left, a text field for every key on the right">

It writes to `~/.config/keyhop/keyhop.toml`, where you can also change colors, the font and the [shape of the grid](#another-grid). That file needs only what differs from [the built-in settings](config/keyhop.toml), which explain themselves. For example, arrow keys instead of `H` `J` `K` `L`, and the grid on ⌃⌥G as well:

```toml
[start]
grid = ['tap left-cmd', 'ctrl-opt-g']

[free.keys]
left = 'left'
down = 'down'
up = 'up'
right = 'right'
```

A saved change counts the next time you open something. `keyhop check-config` finds mistakes.

### Another grid

Each key divides what the one before it has picked, and you choose how. The three grids are `[grid]`, `[grid.steps]` and `[grid.stairs]`, and you can change any of them. For example, rows from A at the top to Z at the bottom for the columns:

```toml
[grid]
second = { cols = 1, rows = 26, keys = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ' }
```

With twice as many letters as cells, two share each cell: 18 letters for 9 steps give every step a key for either hand. A `fourth` level is possible, too. That is what it takes if every key should be exactly where it is on the keyboard, because three rows of keys, three times, divide the height of a screen by only 27. A color belongs to a finger, wherever its key is.

## Keys that become others

Keyhop can also change keys, if you want it to. By default it changes none.

```toml
[keys]
change = { caps-lock = 'left-ctrl', left-ctrl = 'fn' }        # Caps Lock is Control when held...
alone = { left-ctrl = 'esc' }                                 # ...and Esc when tapped
with-fn = { h = 'left', j = 'down', k = 'up', l = 'right' }   # arrows, with the old left Control held
without-keyhop = { caps-lock = 'esc' }                        # while Keyhop is not running
off = ['cmd-m', 'cmd-h']                                      # shortcuts that do nothing
```

Run `keyhop keys on` once, so that what System Settings says about the same keys under "Modifier Keys" is not in the way. `keyhop keys off` makes every key itself again and brings that back.

macOS itself does the changing, before any app sees the key, so it costs nothing while you type and works in password fields. There is no driver, and nothing runs as root. In turn it covers only what you see above. For more, there is [Karabiner-Elements](https://karabiner-elements.pqrs.org).

## Volume and brightness, of any monitor

The keys for volume and brightness can work for external monitors as well. By default macOS keeps them; this gives them to Keyhop:

```toml
[monitor.keys]
volume-up = 'volume-up'
volume-down = 'volume-down'
mute = 'mute'
brightness-up = 'brightness-up'
brightness-down = 'brightness-down'
```

If your keyboard has no such keys, use others, or both: `['brightness-up', 'f2']` or `['brightness-up', 'ctrl-opt-=']`. Plain F1 to F20 will do if no app of yours needs them. `volume-step` and `brightness-step` say how much a press changes, and with <kbd>⇧</kbd><kbd>⌥</kbd> held it is a quarter of that.

**Brightness** is that of the display with the window you are using:

- The Mac's own display and Apple's: macOS sets the backlight.
- Other monitors get a command over the cable (DDC/CI), as if you had used the monitor's own buttons.
- If a monitor does not take commands, Keyhop makes its picture darker instead. That does not save power, but it works with every monitor, and it is undone by itself should Keyhop ever crash.

**Volume** is that of whatever plays the sound:

- The Mac's own speakers, headphones and the like: macOS sets it.
- Monitors that take commands get one for this, too.
- For everything else, Keyhop makes the sound quieter before it gets there. That works with every monitor.

For the last of these, macOS asks whether Keyhop may record system audio, the first time you press such a key. There is no other way to get at the sound. Keyhop records nothing: it multiplies each piece of sound and passes it on, about 40 milliseconds later, which is too little to notice in a film. While something plays that way, macOS shows a purple dot in the corner of the screen. At 100% Keyhop leaves the sound alone, and it is at 100% whenever Keyhop does not run. Outputs that you made out of several in Audio MIDI Setup cannot be changed.

Some monitors and adapters go black for a while when a Mac sends them any command. So Keyhop asks each monitor once, and only when you first press such a key for it. One that refuses, or is gone within ten seconds, is never asked again. After you have changed the cable or the adapter, `keyhop monitors ask` gives it another chance.

On the command line: `keyhop brightness 40`, `keyhop volume up`, and `keyhop monitors` for how each one is controlled.

## Password fields and prompts

In a password field, macOS gives the keys only to the app that has the keyboard. So while the grid, hints or free mode are on, Keyhop takes the keyboard itself, with an invisible panel. The app stays in front, and its field has the keyboard again as soon as you are done. macOS's own password boxes, such as the one with *Always Allow*, no longer give the keyboard away once you have typed in them. So there, for as long as Keyhop is on, your letters become keys that type nothing, and it hears those. They are letters again as soon as you are done, even if Keyhop were to crash.

- While something is on, what you type goes to Keyhop, not into the password. To type the password, leave free mode first.
- After a click, the field has the keyboard for 10 to 20 milliseconds, because the click needs it. A key pressed in just that moment gets into the field.
- Keyhop never sees your password: with nothing on, it hears only modifier keys such as ⌘.
- If a prompt appears while the pointer is moving, the pointer stops when you let go of the key. It never drifts off.
- The login window and the lock screen are out of reach for every app.

To be above permission alerts, Keyhop uses a few private functions of macOS, all in [`above.rs`](src/above.rs). Should they go away one day, the grid is below those alerts and everything else works as before. Those for the brightness of displays are in [`mac.rs`](src/mac.rs), and those that ask for the audio permission in [`sound.rs`](src/sound.rs).

## Speed

Measured on an M2 Max with a 2560 × 1440 display at 60 Hz:

| | |
|---|---:|
| From the tap to the grid on the screen | 33 ms, two pictures of the display, after the wait for a second tap (200 ms) |
| From the last key to the click | 10 ms |
| From the double tap to the hints | 47 ms |
| Memory | 39 to 50 MB depending on the grid, which is ready to show |
| Processor, in the first 37 minutes | 1.3 seconds in all |

`keyhop targets` measures how fast an app answers with its buttons and links.

## From source

```sh
brew install --HEAD matthewgson/tap/keyhop   # the newest state, built on your Mac
scripts/bundle.sh                            # or only build target/Keyhop.app
cargo test
scripts/sandbox.sh check                     # the real app on the real macOS, without clicking anything
scripts/demo.sh                              # make the film above
```

If you allow Keyhop again after every build, sign it with a certificate of your own; `scripts/bundle.sh` explains how.

The film shows Keyhop's own engine and drawing code on a made-up desktop.

## Similar projects

- [Neru](https://github.com/y3owk1n/neru): hints, grids and vim keys. Open source.
- [Scoot](https://github.com/mjrusso/scoot): elements, grid and free movement. Open source.
- [warpd](https://github.com/rvaiya/warpd): a modal virtual pointer. Open source.
- [Vimium](https://github.com/philc/vimium): hints inside the browser. Open source.
- [Homerow](https://www.homerow.app) and [Mouseless](https://mouseless.click): commercial apps.

Keyhop is an independent project, not affiliated with any of them.

MIT license
