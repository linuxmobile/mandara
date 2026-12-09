# App permissions

Enable **App permissions** in **Studio → Plugins**, then open it to review your installed Flatpak applications. Search by app name or ID, choose an installation, and inspect its native sandbox grants.

The panel edits a person's Flatpak grants, not Mandara's own. It requires Flatpak on Linux. It does not change native applications, and it does not manage portal grants. Portals can still grant files you explicitly choose.

## What you can change

The editable controls cover explicit network, IPC, display, audio, device, and filesystem grants.

Two of those controls need a warning label. **Audio and microphone** is one real Flatpak permission, so revoking it affects playback and recording together. **All devices** is broad access, including cameras and graphics devices. There are no separate camera or microphone switches hiding inside it.

## What stays locked, and why

Conditional, scoped, and overlapping grants stay locked, with an explanation next to the control.

Host-file access locks the narrower system-folder controls. Full `host-root` access locks the overlapping filesystem controls until you change its native rule. Equivalent paths lock each other too: an absolute path, a home-relative path, and an XDG folder alias are the same folder, so when another grant keeps that folder accessible, the affected controls lock. Custom XDG folder locations are read again during inspection and again before saving. Disabled or unconfigured XDG folders show a locked control with an explanation.

Display grants lock when X11 fallback depends on Wayland availability.

Revoked explicit permissions stay available to turn back on, and their native rules remain visible under **Native permission details**. The panel will not pretend a broad device grant gives you independent camera and microphone switches. It also will not silently replace a conditional grant with an unconditional one.

## Saving, and Undo

Each edit changes only its selected key in your personal override file. Mandara backs up the existing content first. It preserves comments, unrelated groups, and symlinks, and it rejects a file that changed since it was read.

Before saving, Mandara checks the app's effective grants again. A changed installation or global override can lock a control that was editable a moment ago. Refresh the panel to review the new permissions.

**Undo** restores the last change, but only while Mandara's published file is still the current one. The footer names the app that the saved Undo belongs to, so you do not undo a change to the wrong app by mistake. A persistence error keeps its warning and its Undo receipt. Mandara would rather show you that a change already reached disk than hide it.

Folder names need care too. Names containing semicolons or native filesystem escapes keep their original meaning, and spaces in folder names are preserved. When Undo removes a newly created override, it claims and checks the file first. If another editor replaces it during Undo, Mandara restores it or keeps it in the recovery location the error reports. A newer replacement is preserved.

Personal overrides apply to the app across all its installations. Restart the app after editing, or after using Undo, so the new sandbox takes over.

Custom installations selected through `FLATPAK_USER_DIR` use that same folder for inspection and for personal overrides.

## From the command line

The optional installer package is `flatpak`. On NixOS, enable Flatpak in your system configuration instead.

`mandara commands` documents four commands for this panel: `permissions apps`, `permissions inspect`, `permissions set`, and `permissions undo`. Select the installation that `permissions apps` returns. Writes through these commands use the same guarded transactions and Undo as the panel, and they return their actual completion.
