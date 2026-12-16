# Sidebar, notes and notifications

## Sidebar tabs, to-do lists and Markdown notes

Make your own sidebar tabs. Create a tab, name it, pick an icon, and put any widget on it, Mandara's or a third-party plugin's. The same widget can sit on several tabs. Edit tabs in Studio → Bars → Sidebars → **Tabs**, right-click a tab in the shell, or use `mandara msg sidebar tab …`.

The sidebar reopens on the tab you used last. Ctrl+Tab and Ctrl+1–9 switch tabs. The **+** button stays pinned while tabs scroll sideways under edge fades, by wheel, touchpad, or drag. Idle tabs shrink to icons only when their labels do not fit.

Cards you can add include Quick settings, Weather, Notifications, Media, Audio, Resources, To-do, Notes, Pomodoro, Feeds (your newest unread articles), Reddit (a community's top posts), and any third-party plugin's card. Pick them under Add a widget in Studio → Bars → Sidebars → **Tabs**, with **Add to sidebar** on a plugin's page, from an empty tab's **Add widgets** button, or with `mandara msg sidebar tab widget add Overview feeds`. Placing a card switches its plugin on. Switching a plugin off takes its card out of sight, though the card stays on its tab and returns when the plugin comes back on. While the sidebar is hidden, the Feeds and Reddit cards let go of their rows and fetch nothing.

The Quick settings, Weather and Sound cards follow the poster design of their panels, sized for the sidebar: Quick settings states brightness once, on a bright strip, under its toggle tiles; Weather headers its sky with the place and check time; Sound puts its output device and level on a bright strip with the slider inside. Muting all sound happens in Quick settings; the Sound card's own mute controls only the output. On an output with no bar, the sidebar floats free instead of reserving the bar's band, like the panels.

To-do lists group tasks into coloured lists with an Inbox. A chip switcher with counts moves between lists, and dragging a task onto a list moves it. Completed tasks fold away per list. `/todo #Work send the report` in the launcher files a task in one step.

Every Markdown note is a real `.md` file, and every topic is a folder. Point a topic at a synced folder or an Obsidian vault if you like, and outside edits show up live. Notes render natively with clickable task lists, code blocks (always monospace), tables, quotes, and right-to-left Arabic. The editor has a real caret: arrows, word jumps, Shift-selection, click and drag, copy, cut, and paste. It continues lists and applies Ctrl+B, Ctrl+I, and Ctrl+K to the selection. Search is fuzzy, and `/note #Topic …` adds a note from the launcher.

## Notifications

<table>
<tr>
<td width="50%" valign="top"><img src="screenshots/notification-toasts.webp" alt="Notification cards" width="100%"/><br/><sub><b>Notification cards</b> with actions</sub></td>
<td width="50%" valign="top"><img src="screenshots/notifications.png" alt="Notification center" width="100%"/><br/><sub><b>Notification center</b></sub></td>
</tr>
</table>

Notification cards spring in from their corner on their own layer surface. Each card opens with its app's name as a small-caps masthead beside the app's icon, and the summary as one bold title line. Other cards close the gap smoothly when one leaves. A card pauses while you hover it — it says Paused above its countdown track instead of just stopping — and a critical notification wears a coral strip across its top that names it. Swipe a card sideways to send it away: it leaves the screen but stays in the notification center. The × dismisses it for good. Only the cards take clicks. The rest of the surface passes clicks through to your windows.

The notification center opens at poster width: the arch bell badge and title, with the sorting line underneath (or the do-not-disturb sentence while quiet). Under it, a giant word carries the count that matters now — how many items need attention, or the kept total when calm — and triage pills slice the list below it: All, Critical, Replies and In progress, each with its count, shown only when something matches. Notifications follow as separated pill rows grouped by app, each app keeping its Clear: screenshot notifications preview the saved image in their row, progress shows its percentage over the bar, and Show more paging works as before. **Clear all** sits at the top, as a labeled pill in the header. **Do not disturb** stays pinned in the footer. The sidebar's Notifications tab keeps its compact header and shows the same pills and rows. An empty inbox shows one giant word — Inbox zero — instead of a card repeating it.

### Joined to the bar

With **Join the bar** on (Studio → Notifications → Popups, `notifications.joined`, off by default), cards drop out of the bar in one drawer of the bar's own colour, with curved corners where it meets the bar and a mint head strip carrying just how many popups are on screen. Bar and notifications then read as one piece. Cards still spring in, pause under your pointer, swipe away, close with ×, and count down. How the drawer joins depends on the bar:

- **Edge frame and hairline:** out of the bar's lower edge, or its upper edge for a bottom bar, clear of the bar's curved screen corners.
- **Floating frame:** out of the floating bar, on its straight part.
- **Notch:** out of the notch, even for cards at a corner. The notch spans most of the edge, so corner cards hang from its end.
- **On the edge without the bar** (cards at the bottom under a top bar, or beside a side bar): out of the bare screen edge, or out of the screen frame's strip around a side bar.
- **Glass pills, island, and micro pill** on the cards' edge have no edge to hang from, so cards there stay floating. A bottom dock holds the bottom edge of the displays it shows on, so cards there stay floating too, and Studio shows why. On a display without the dock, bottom cards still join. A screen too narrow for a readable card beside a wide notch keeps floating cards as well.
- When the bar hides itself, the drawer slides with it and hangs from the screen edge until the bar comes back.

Opening the notification center, from its panel or its sidebar tab, moves the cards on screen into it. New notifications go straight into the list until you close it, so cards never cover the center.

Cards carry the app icon, rich text (bold, italic, links), images, progress bars, action buttons, and inline replies, and they group by app.

The notification center keeps a history you size. Per-app rules can block an app, silence it, keep it out of the history, change its urgency, or let it through do not disturb. Do not disturb can switch itself on while you share your screen, for fullscreen apps, on a schedule (quiet hours), or for a while with `notifications dnd on 1h`.

In the notification center or the sidebar, drag a history card left or right to dismiss it. Small drags spring back, and vertical gestures keep the card. **Studio → Notifications → History** has **Swipe to dismiss** and **Swipe distance** controls. Popup swipes keep their existing behaviour: they hide the popup while leaving its entry in history.
