# Security

## Reporting a problem

Use "Report a vulnerability" in the repository's Security tab: the report stays private. Only the latest release is supported.

## What Nexus protects against

- **Unknown phones.** Every phone must be approved in the Studio by comparing a number. It gets its own key, which can be revoked separately in System → Phone.
- **Keys copied from the network after pairing.** The key travels once, when you approve the phone. From then on the phone proves it has it by signing a fresh number each time.
- **Fake PCs.** The app follows a PC to a new address only if the reply is signed with that key.
- **Accidental taps.** Locks, gates, valves, alarms and whole-home commands only run on the second tap, counted by the PC.
- **Tampered updates.** The installer must be signed with a key that is not stored on GitHub.
- **Other sites open in your browser.** Requests coming from other pages are rejected.

## What it does not protect against

- **Whoever controls your home network.** The connection is plain HTTP. Someone intercepting it can see pages and images, can capture the key if they are listening during pairing, and can alter the traffic. Pair phones on a network you trust.
- **Programs already running as your Windows user.** They can do whatever you can do, Nexus included. The Studio trusts the whole PC: other Windows accounts signed in at the same time can reach it too.
- **What you copied.** With Win+V turned on, the bar keeps the last texts and pictures in memory, never on disk. It skips what password managers mark as private; a password copied from somewhere else is kept like any text, until you remove it or the bar closes.
- **What the search remembers.** The names of your files, the last commands run from it and what you open most stay on the PC in clear text, readable by programs of your Windows user.
- **What you write from the phone.** With the touchpad on a page, the keys travel over the same plain HTTP, and an approved phone can use the PC like its mouse and keyboard. Don't write passwords with it on a network you don't trust.
- **The time at the PC.** If you turn it on, the names of the apps and how long you used them stay on the PC in clear text.
- **Your appointments on the deck.** Approved phones receive them with their notes, over the same plain HTTP. The links of the calendars stay on the PC, encrypted, and are never shown again.
- **The Fully Kiosk password**, if you use it instead of the app: Fully only accepts it in clear text in the address.
