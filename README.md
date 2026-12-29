# Nexus

**Turn an old Android phone into a control deck for your Windows PC**, and give the PC a new taskbar and a search that finds everything. Free, open source, all on your home network: no cloud, no account.

**[See it and try it on the site](https://aeloth54.github.io/nexus-deck/)**

![The Nexus home page on the phone: music, weather, wallpapers, apps and volumes](.github/images/deck-home.png)

- **Apps and macros**: open programs, websites and folders, send shortcuts, chain actions, one page per game.
- **A volume for every app**: browser, music, game and chat, each with its own slider. Real faders too, if you like building things.
- **Home Assistant**: pick the pieces of the dashboards you already have. Names, icons and colors come along.
- **Wallpapers**: one photo lined up across screens of different sizes, changed with a tap.
- **A bar for the PC** (optional): apps, search, volumes, notifications and places for the windows, instead of the Windows taskbar.
- **The AI you already use** (optional): ask Claude, ChatGPT, Gemini or a model of your PC from the search, about what's on the screen, or with your voice from the phone.
- **Six themes** for the PC and the phone together, one of glass and one that follows the wallpaper.
- **And also**: Spotify, OBS, 3D printers with Klipper, your calendars, the brightness of the monitors, weather, timers, temperatures, batteries.

| Home Assistant | Streaming |
|---|---|
| ![Lights, blinds, vacuum and heating](.github/images/deck-home-assistant.png) | ![OBS scenes, microphone and batteries](.github/images/deck-streaming.png) |

## A volume for every app

![Moving the volumes of the apps from the phone](.github/images/volumes.gif)

The optional faders are a Raspberry Pi Pico with six potentiometers: Nexus uploads the firmware for you. If your board is mounted the other way round, **Studio → Audio and faders → Faders** counts them from the other side. A fader whose contact is lost for a moment, or while you push it sideways, does not change the volume: the Pico recognises it, and still follows the lever while you move it. This needs firmware 4.5, which you upload from the same page. With the Nexus bar on, what you are moving appears next to it for a moment, also above a full screen window; you can turn it off in **Studio → Bar → Look**.

![The levels of two faders shown under the bar while they move](.github/images/levels.png)

## One photo on every screen

![A photo dragged until it lines up on three screens](.github/images/wallpapers.gif)

Nexus works out the real size of each screen, so the picture continues straight from one to the next, and the mouse does too.

## Claude and your PC

In **Studio → Connections → AI**, press **Connect** next to Claude Code, Codex or Antigravity. In new conversations you can ask things like "what's using my PC?", "what do I have tomorrow?" or "lower Spotify and put Chrome on the left", or "make me a page for work".

It's off until you turn it on, and there are three switches: to look, to act and to propose changes. It can open installed apps, move windows and change volumes, music and brightness; it can't run commands, touch files or turn off the PC. What it reads, window titles included, goes to the company of the AI you use.

Changes to the deck, the widgets, the wallpapers and Home Assistant always wait for you: a small window on the PC lists what would change, and without your yes nothing happens. Locks, alarms and gates are never among them. You can undo what was changed in Nexus from the same place in the Studio, until Nexus restarts.

Other apps that speak MCP can use it too: the command is `nexus.exe mcp`.

## Ask an AI from the search

Choose who answers in **Studio → Connections → AI**, then write a question in the search of the Win key: the answer arrives right there. You can ask something else, copy it, or go on in the app of that AI. Nothing is sent before you press Enter on the “Ask” row, and Tab brings you to it.

- **Claude** with your own API key.
- **ChatGPT** with Codex, and **Gemini** with the command of Antigravity, if they are on your PC.
- **Ollama**, when it’s running: with a model of your PC, what you write stays there.

| In the search | About a piece of the screen |
|---|---|
| ![A question about tomorrow's weather answered inside the search](.github/images/ask-search.png) | ![An error cut from the screen, explained by the AI](.github/images/ask-screen.png) |

The key stays on the PC, encrypted by Windows. Nexus keeps no history of the questions. With “AI apps can look” turned on, whoever answers also gets the weather that Nexus shows.

**Win+Q, for the selected text.** Select some text in any app and press Win+Q: the AI summarizes it, translates it, corrects it, or answers what you ask about it. “Replace” writes the result over the selection. The text is read as if you copied it, and what you had copied before stays there. Turn it on in **Studio → Tools**; it’s off until you do.

**Win+Shift+Q, for a piece of the screen.** Cut it with the tool of Windows and ask what it means: an error to understand, a text to read or to translate. It has its own switch in **Studio → Tools**. It works with Claude and ChatGPT, and with the models of Ollama that can see.

**A key on the deck, to ask with your voice.** Put “Ask the AI” on a page, in Studio → Pages → Widgets: a tap, you say the question to the phone, and the answer arrives there. The phone turns your voice into text with its own speech service, usually Google’s, and asks for the microphone the first time. The PC only gets the words. It listens in the phone’s language, or in the one you choose in the options of the widget. In a browser, without the app, you write the question.

| You say it | It answers |
|---|---|
| ![The phone listening to a spoken question](.github/images/ask-listening.png) | ![The answer of the AI on the phone](.github/images/ask-deck.png) |

## Dictate to the PC

Put “Dictate” on a page, in Studio → Pages → Widgets: hold it and speak, and the PC writes what you say where the cursor is, in any app. It uses the voice typing of Windows, the one of Win+H, without showing its window; Win+H stays as it is. The language is the one you choose on the key: it needs its keyboard in Windows, and Nexus changes the keyboard only while you dictate. It listens only while your finger is on the key, and it writes words only: never Enter or other keys.

**With the mouse**: add “Dictate” to the bar from **Studio → Bar**. A click on the microphone and the PC listens, another click and it stops. It also stops by itself after a long silence or when you move to another window. A right click changes the language.

If you prefer the microphone of the phone, choose it on the key of the deck: it needs version 0.13 of the phone app.

| Hold the key and speak | The PC writes |
|---|---|
| ![The key to dictate held on the phone, while the PC listens](.github/images/dictate-deck.png) | ![The dictated words written in a message on the PC](.github/images/dictate-pc.png) |

## Text and colors from the screen

**Copy text from the screen**: cut a piece of the screen and the text inside is copied, even from a picture or a video. Windows reads it on your PC, with its own text recognition: nothing goes to the internet or to an AI.

**Pick a color**: a lens follows the mouse, a click copies the code of the color, such as `#1A2B3C`.

Both are in the search of the bar, in the right click of its camera, in **Studio → Tools** and among the actions for a button of the deck. There you can also give them **Win+Shift+T** and **Win+Shift+C**, together with all the other shortcuts.

## Ready texts

In **Studio → Tools** give a short word to a text you write often: write `;mail` in any app and your address takes its place. The search of the bar finds them too.

To notice the short words Nexus looks at the last 32 letters you type, only while there is at least one ready text and only in memory. They are never saved or sent. In password fields that say so to Windows nothing is replaced. The texts are kept in the settings of Nexus, not encrypted: don't put passwords there.

## Scenes of the PC

In **Studio → Scenes**, set the PC the way you like it, with the apps in their places, then save it as a scene. Starting it opens what's missing and puts every window back where it was; it can also set the volumes, the brightness, the wallpapers, the page of the deck and a scene of Home Assistant. Start it from the Studio, the bar, its search or a key of the deck.

![A scene with its windows on three screens](.github/images/scenes.png)

With **Desktops** turned on, a scene also uses the virtual desktops of Windows: each window has its own, those missing are created, and you choose where it ends. Saving how the PC is now takes the windows of every desktop.

For a browser you choose which sites to open: Nexus doesn't know the tabs that were open. If a window doesn't go to its place, Nexus says so. A scene can also start by itself: at a time, on the days you choose, or when you sign in to Windows. You can prepare one by hand too, dragging the windows on the small screens.

“Put it back as it was before” undoes everything; the apps that were opened stay open.

## Between the phone and the PC

Turn on **Studio → Phone → Share between phone and PC**. On the phone, use Share and then Nexus: photos and files go to Downloads, links open, texts are copied. From the PC, right click on a file, Send to. It needs version 0.14 of the phone app.

**Touchpad and keyboard**: put this widget on a page, and a tap turns the phone into the touchpad and the keyboard of the PC. Without that key on the pages, no phone can move the mouse or press keys.

![The touchpad on the phone, with the keys above it](.github/images/touchpad.png)

## Volumes that look after themselves

In **Studio → Audio and faders**, Nexus can remember the volume of each app, on every output and after a restart, and lower the music while someone talks in a call. Both are off until you turn them on.

## Lyrics and colors of the music

Put the lyrics of what's playing on a page, on the desktop or in the music panel of the bar. They come from [LRCLIB](https://lrclib.net), a free collection: the title and the artist are sent there, only while one of these shows them. The deck, the bar and the widgets can also take the colors of the cover.

| On the phone | In the bar |
|---|---|
| ![The words of a song beside its cover, in its colors](.github/images/lyrics-deck.png) | ![The words in the music panel of the bar](.github/images/lyrics-bar.png) |

## Time at the PC

In **Studio → Games and apps → Time**, Nexus can measure how long you use each app and game, day by day, and compare the weeks. It's off until you turn it on. It only notes which program is in front, without titles or sites, in a file of your PC; one button deletes everything. When nobody touches anything it stops, unless a video or a game keeps the screen on.

![A week at the PC, by day and by app](.github/images/hours.png)

## Your calendars

In **Studio → Connections → Calendars**, choose those of Home Assistant or paste the iCal link of Google, Outlook, Apple or any other calendar: the steps are written there. The appointments appear in the Calendar widget of the deck and under the clock of the bar: open one to read where it is and its notes. Nexus only reads them.

![The calendar under the clock of the bar, and an appointment opened](.github/images/calendars.png)

## Widgets on the desktop

In **Studio → Widgets** put a clock, notes to write on, the weather, what's playing, the wave of the sound or of the microphone, CPU, GPU and RAM or your appointments on any screen, above the wallpaper and below the icons. Drag them on the small picture of the screen, where they align with its edges, its middle and each other; the corner changes their size. A click on a note, or on the appointments, brings them up to write or to open one.

Each one has its own look: ready ones to pick with a click, five clocks, five waves, rings, bars or numbers for the PC, any font you have, and the colors, the background and how much it covers, the border, the shadow. With one button all the others follow. A wider wave gets more bars, up to the whole screen, and it can also hang from the top edge.

![A desktop with clocks, meters, a note, the appointments and the wave of the sound](.github/images/widgets.png)

![A widget lining up with the note beside it, and the choices for its look](.github/images/studio-widgets.png)

A right click on a widget, right on the desktop, changes its look, moves it, makes it bigger or smaller, duplicates it or removes it.

They work without the bar too, and without any widget nothing runs. The waves are only drawn, never recorded, and Nexus listens only while they can be seen: for the microphone Windows shows that it's in use.

## The phone sleeps with the PC

Turn on **Studio → Phone → Go dark with the PC**: when Windows turns the screens off, the phone goes dark too. Touch it and both wake up, as with the mouse.

## The brightness of the monitors

Put a slider on the deck, on a real fader or on the bar, for one monitor or for all. It works with external monitors that accept commands from the PC (DDC/CI, often to be turned on in the monitor's own menu), not with the screens of laptops.

## A bar for the PC

Turn it on in **Studio → Bar**: it's off until you want it. It goes on any edge of each screen, attached, floating or in pieces, and it can hide the Windows taskbar. Turn it off and everything is as before. If Nexus ever stops, the Windows taskbar comes back by itself.

![Music, volumes and temperatures open from the bar](.github/images/bar.png)

It holds the open and pinned apps, music, the icons next to the clock with their menus, notifications, network with Wi-Fi, VPN and a speed test, and, if you use them, the limits of Claude and Antigravity.

**Microphone and camera**: an icon appears while an app is using them, and says which one.

**Weather and batteries**: add them from **Studio → Bar**. The weather has the next hours and days; its city is one for the deck, the bar and the widgets.

![The weather and the brightness of the monitors open from the bar](.github/images/panels.png)

**Keep the PC awake**: the cup stops Windows from sleeping and from turning the screens off, for 30 minutes, 1 hour, 2 hours or until you say so. It shows the time left. It can also be a button of the deck.

**Displays**: every monitor with its brightness and its switch. Turn off a single one and leave the others on. The windows stay where they are. If a monitor doesn't accept the command, Nexus covers it in black; you can also choose that for a monitor that moves its windows elsewhere when it's off. A click on the black turns it on again. Add both from **Studio → Bar**.

**Pictures of the screen**: a click starts the Snipping Tool of Windows, a right click offers a video, the two tools below and the folder of the pictures. Add it from **Studio → Bar**.

**Audio output**: with more than one, choose it at the top of the volumes. You can also do it from **Studio → Audio and faders**.

**The pieces**: right click on the bar, then **Move the pieces**, to drag them, take them off or add others.

**Right click, as in Windows**: a file, a folder or an app found in the search has its real Windows menu, with Open with, Send to, Properties, Install and what your programs add. The Start button has the menu of **Win+X**; volume, network, clock and notifications have their own. An app shows its last files and what it can do; with **Shift** you move, resize or end its window.

**On the icons of the apps**: the progress of a copy or a download, and the badge that an app draws. Hold a file on an app to bring its window to the front.

**Quick settings**: **Win+A** has Wi-Fi, Bluetooth, night light, do not disturb, live captions, wireless display, volume, brightness and what to do with a second screen. **Win+N** opens the notifications, **Win+T** and **Win+B** move to the apps and to the icons with the keyboard. These keys work when the bar takes the place of the Windows taskbar and of the Win key. You can also add the keyboard language and Show the desktop.

**Out of the way**: the bar can hide by itself and come back when the mouse reaches its edge.

### Live previews

![Stopping on an app to see its windows, then opening one](.github/images/previews.gif)

Stop on an app to see its windows, small and moving. **Win+1** to **Win+9** open the apps in their order.

### Alt+Tab

The windows as live previews, in the style of the bar: hold **Alt** and press **Tab** or the arrows, or click one. Turn it on in **Studio → Tools**.

### Desktops

![Moving two windows to another desktop and following them](.github/images/desktops.gif)

The virtual desktops of Windows as numbers: click or turn the wheel to change.

Click the number of the desktop you are on, or right click any of them, to see **all the desktops with their windows**, small and alive. With more screens it opens on all of them, and each one shows its own windows. Drag a window to another desktop, to another screen or on the **+** for a new desktop, click it to go there; desktops can be renamed and closed too. **Win+Tab** can open this view instead of the one of Windows: turn it on in **Studio → Tools**.

![Three desktops on two screens, with a window dragged from one screen to the other](.github/images/desktops.png)

From the bar, drag an app onto the number of a desktop to send its windows there. With a right click you also choose a single window, or a new desktop. Windows changes desktop on all the screens together.

### What you copied

![Finding a text and a picture copied before, and pasting them](.github/images/clipboard.gif)

**Win+V** opens the last 60 texts and pictures: write to search, Enter pastes. They stay in memory, never on disk. It's off until you turn it on in **Studio → Tools**.

### A Start menu

![The Start menu of Nexus, with the pinned apps, the last files and every app](.github/images/start.png)

Press **Win**. Pin apps with a right click, drag them to move them, drop one onto another to make a group. Under them, the last files and the new apps, then every app: click a letter to jump to another. At the bottom your account, sleep, hibernate, restart and shut down. If you prefer only the search, choose it in **Studio → Bar**.

### A search that finds everything

![Searching for a sum, a conversion, files and a command](.github/images/search.gif)

Press **Win**, **Win+S** or **Win+R** and write:

| You write | You get |
|---|---|
| `12 plus 5`, `20% of 80`, `10 km in miles` | The result: Enter copies it |
| Part of a name | Apps, open windows, every setting of Windows and of the Control Panel, and files on every internal disk |
| A few words | Documents that have them inside, where Windows indexes them |
| `cmd`, `%appdata%`, `D:\Photos`, `example.com` | It runs or opens, as from the Run box |

**Ctrl+1** to **Ctrl+6** show only apps, documents, settings, folders or photos. **Ctrl+Enter** opens the folder of a file, **Ctrl+Shift+Enter** runs as administrator. A right click on an app also uninstalls it, after asking. The names of the files are read once in the background, without administrator rights: with 4 million files it takes about a minute and 220 MB of disk, and each search a few hundredths of a second.

### A place for every window

![Dragging three windows to the top of the screen, side by side](.github/images/windows.gif)

Drag a window to the top and choose where it goes. The layouts offered on each screen are up to you, and with a floating bar the windows keep the same gap from the edges and from each other.

## Themes

![The bar and the Start menu in the six themes](.github/images/themes.png)

**Studio → Themes** changes the colors of the Studio, the bar, the phone and the widgets together: Nexus, Black, Day, Glass, Workbench, and one that takes its colors from the wallpaper and changes with it. Each theme can have another main color, and in the evening another theme can take over by itself. The colors you chose for a button or a widget stay as they are.

With Glass, the Studio, the bar and its panels show what is behind them, blurred by Windows. The phone shows your wallpaper, blurred.

## Nexus Studio

You lay out everything on the PC: drag the buttons, resize them, try them. The phone follows at once.

In **Games and apps** you find the games and every app installed on the PC. Choose a page for one: when you open it, the phone goes to that page by itself. A game can also have a profile: a page, and actions that run when it starts and when it closes.

![Nexus Studio, where the pages are laid out](.github/images/studio-pages.png)

| Wallpapers | Volumes |
|---|---|
| ![Placing a photo behind the screens](.github/images/studio-screens.png) | ![The volumes and their apps](.github/images/studio-audio.png) |

![The switches of the bar, and its pieces to drag](.github/images/studio-bar.png)

The interface is in English and Italian. The pictures show the real interface with sample data; the desk is drawn.

## Requirements

- Windows 10 or 11, 64-bit.
- For the deck, an Android phone on the same network. The `Nexus` app needs Android 11 or later.
- An iPhone, an iPad or an older phone can open the deck in the browser, at the address written in **Studio → Phone**. There is no app for them: turning on the PC, darkening the screen with it, sharing files and the voice are only in the Android app.
- The bar, the widgets and the tools work without a phone.

## Install

The first time, Nexus asks where you want to start: a phone, the bar, the widgets or only the tools.

1. Download `Nexus_…_x64-setup.exe` from the [releases page](https://github.com/Aeloth54/nexus-deck/releases) and open it. It has no paid code-signing certificate, so Windows SmartScreen may say the publisher is unknown.
2. Nexus lives next to the clock: click it to open the Studio.
3. In **Studio → Phone**, press **Connect a phone** and scan the code with the phone's camera. If Windows asks, let Nexus through on private networks.
4. The phone offers to install the Nexus app, straight from the PC: no cable, no developer options. You can also use Nexus in the browser.
5. The phone shows a number: approve the matching one in the Studio.

The same app is on the releases page: [`Nexus.apk`](https://github.com/Aeloth54/nexus-deck/releases/latest/download/Nexus.apk). After the first time, the phone updates from the PC.

On Android 15 or later, the permission to turn the screen off can be blocked for apps installed by hand: open Nexus in the phone's app settings and choose "Allow restricted settings" from the menu.

Updates install by themselves, and only if they are signed by the publisher of Nexus.

## If something goes wrong

| What happens | What to do |
|---|---|
| The phone doesn't find the PC | They must be on the same network, not the guest one, with the switch of **Studio → Phone** on. In Windows the network must be **Private**. Some routers keep devices apart: in the app, on the list of PCs, use **Type the address of the PC**. |
| The phone says the PC is off, but it's on | Check that Nexus is next to the clock. If the address of the PC has changed the app looks for it by itself, in a few seconds. |
| The PC doesn't turn on from the phone | **Wake on LAN** must be on in the BIOS and in the network card. It works better with a cable. After a power cut some PCs need their own button once. |
| The screen of the phone doesn't turn off with the PC | In the app, swipe from the top edge, open **Settings** and allow **Turn off from the PC**. |
| A shortcut does nothing | Its switch in **Studio → Tools** must be on, and most of them need the bar. In apps opened as administrator Windows doesn't let Nexus see the keys. |
| A button does nothing | In the Studio, select it: if Home Assistant, Spotify or OBS isn't connected, it says so. |
| Dictate writes in the wrong language, or not at all | Windows needs the keyboard and the speech of that language: **Settings → Time and language**. |
| The brightness of a monitor doesn't move | Turn on **DDC/CI** in the menu of the monitor. Some adapters and docks don't let the command through. |
| No weather | Write the city in **Studio → Bar**, or in the options of the weather. It needs the Internet. |
| The taskbar of Windows didn't come back | Open the Studio and turn the bar off. If Nexus doesn't open, press Win+R and run `%LOCALAPPDATA%\Nexus\nexus.exe give-back-taskbar`. |
| A change was a mistake | **Ctrl+Z** in the Studio, or **Studio → System → Backups**. |
| It doesn't answer any more | **Restart Nexus**, from **Studio → System**. With the bar or a widget on, it starts again by itself after a crash. |

If it isn't here, [report it](https://github.com/Aeloth54/nexus-deck/issues) and add the version, from **Studio → System**. The log is in the folder that opens from the same page: read it before attaching it, it can hold names of apps and addresses of your network.

### Backups, language and removing it

**Backups.** While you change the deck, Nexus keeps a copy of it every ten minutes at most, up to 30: pages, volumes, faders and game profiles. In **Studio → System** you can go back to one, save one to a file or bring it to another PC. The bar, the widgets, the scenes and the wallpapers are not in them: they are in `%APPDATA%\Nexus`, which you can copy with Nexus closed. The keys of the services work only on the PC where you wrote them.

**Language.** English or Italian, in **Studio → System**. Without a choice it follows Windows.

**Removing it.** First press **Disconnect** next to the AI apps in **Studio → Connections → AI**: Nexus takes its entry out of them. Then uninstall it from the settings of Windows: the Windows taskbar, the start with Windows and “Send to” go back as they were. Your pages, settings and keys stay in `%APPDATA%\Nexus`, in case you install it again: delete that folder for a clean slate. On the phone, turn off **Turn off from the PC** before uninstalling the app.

## Security

**Use it only on a network you trust.** The phone and the PC talk over plain HTTP, so whoever controls the network can see the traffic. Never expose port 8100 to the Internet. See [SECURITY.md](SECURITY.md) for details.

## Where things are stored

Files are in `%APPDATA%\Nexus`. The list of file names for the search is in `%LOCALAPPDATA%\it.nexus.deck\files`: it is made only if you use the bar with its menu, and never leaves the PC. Service credentials are in `secrets.bin`, encrypted by Windows for your user. Nexus sends no statistics. This is all it contacts:

| What | When |
|---|---|
| GitHub | For updates, and to open the guide |
| Home Assistant, Spotify, OBS, your calendars | Only if you connect them |
| Claude, ChatGPT, Gemini or Ollama | Only when you ask something, or for the AI apps you connect |
| Open-Meteo | For the weather: it gets the city |
| LRCLIB | Only while the lyrics are shown: it gets title and artist |
| Cloudflare | Only when you start the speed test |
| micropython.org | Only when you prepare a new Pico for the faders |

The voice goes through Windows on the PC, or the speech service of the phone, as their settings say.

## Build

You need Rust, Node 24 and `cargo install tauri-cli --version ^2`.

```
cd ui && npm ci && cd ..
node tools/build.mjs
```

The installer ends up in `target/rel/release/bundle/nsis`. To publish your own releases:

- create your key with `cargo tauri signer generate -w ~/.nexus-firma/aggiornamenti.key` and copy the public part to `crates/nexus-app/updates.pub`;
- if the key has a password, put it in `NEXUS_FIRMA_PASSWORD`;
- build with `NEXUS_REPO=user/repository`;
- publish the installer together with its `.sig` file.

The Android app is in `android/`: `./gradlew embed` builds it and puts it inside Nexus. It needs a JDK and the Android SDK, with `ANDROID_HOME` pointing to it. To sign it with your own key, put `app.jks` and `app.properties` (`key=` its alias, `password=`) in `~/.nexus-firma`; otherwise the debug key is used. A phone only updates to an app signed with the same key.

The optional helper for temperatures and fans is in [`sensors/`](sensors/README.md).

## Checks

The interface goes first: the engine carries it inside.

```
cd ui && npm ci && npm run check && npm test && npm run build && cd ..
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd android && ./gradlew lintRelease testDebugUnitTest
```

From the command line, `nexus run [--lan] [--faders] [--port N] [--config F] [--settings F]` starts a test copy, and `nexus check-config` lists the buttons that cannot run.

## License

Copyright © 2026 Aeloth54. Nexus is free software under the [GNU General Public License, version 3](LICENSE): you can use, study, change and share it; if you distribute a changed version, share its source code under the same license. It comes with no warranty.

## Components and trademarks

Libraries and their licenses are listed in [THIRD-PARTY.md](THIRD-PARTY.md). Nexus is not affiliated with Spotify, Home Assistant, OBS, Microsoft, Google, Anthropic, Cloudflare or Raspberry Pi: names and trademarks belong to their owners.
