
# Interface text; variables carry untranslated names, paths or diagnostic details.
graph-retry = Retry
graph-restart-tine = Restart Tine
graph-this-graph-s-assets-folder-points-outside-the = This graph's assets folder points outside the graph to:{ "\u000A" }{ "\u000A" }{ $assetsDirectory }{ "\u000A" }{ "\u000A" }Allow Tine to read and write assets in this directory? This approval is stored only on this device.
graph-allow-external-assets-directory = Allow external assets directory?
graph-graph-not-opened-its-external-assets-directory = Graph not opened: its external assets directory was not approved ({ $assetsDirectory }).
graph-some-pages-couldn-t-be-saved-resolve = Some pages couldn't be saved — resolve conflicts before switching graphs.
# A refused graph switch names the pages whose changes are not saved. $pages is a comma-separated list of untranslated file paths; $more counts the ones not listed.
graph-switch-refused-pages = { $more ->
    [0] Changes to these pages aren't saved, so the graph was not switched: { $pages }.
   *[other] Changes to these pages aren't saved, so the graph was not switched: { $pages }, and { $more } more.
    }
# $error is an untranslated diagnostic from the operating system or backend.
graph-couldn-t-prepare-the-icloud-graph = Couldn't prepare the iCloud graph. ({ $error })
graph-tineoutline-can-only-open-folders-inside-on = { $app } can only open folders inside On My iPhone → { $app } or iCloud Drive → { $app }.
graph-pdf-changes-couldn-t-be-saved-the = PDF changes couldn't be saved — the current graph is still open.
graph-a-rename-is-still-running-switch = A rename is still running — switch graphs once it finishes.
graph-waiting-for-tine-to-finish-saving = Waiting for Tine to finish saving “{ $saving }” before opening this graph…
# English retains the existing "(s)" wording; translations may inflect by count.
graph-recovered-unsaved-edits-on-page-s-tine = { $more ->
    [0] Recovered unsaved edits on { $count } page(s) — Tine is saving them: { $pages }.
   *[other] Recovered unsaved edits on { $count } page(s) — Tine is saving them: { $pages }, and { $more } more.
    }
graph-text-without-page = { $more ->
    [0] The text of { $count } page(s) was never saved to a file, or the file is gone: { $pages }. Keep it as a page or throw it away.
   *[other] The text of { $count } page(s) was never saved to a file, or the file is gone: { $pages }, and { $more } more. Keep it as a page or throw it away.
    }
graph-rename-left-pages = { $more ->
    [0] Tine was cut off while renaming or merging, and { $count } page(s) under an old name stay: { $pages }. Check whether you still need them.
   *[other] Tine was cut off while renaming or merging, and { $count } page(s) under an old name stay: { $pages }, and { $more } more. Check whether you still need them.
    }
# English retains the existing "(s)" wording; translations may inflect by count.
graph-page-s-still-have-edits-that-are = { $count ->
    [one] { $count } page(s) still have edits that are not on disk; Tine keeps saving them: { $pages }.
   *[other] { $count } page(s) still have edits that are not on disk; Tine keeps saving them: { $pages }.
    }
# English retains the existing "(s)" wording; translations may inflect by count.
graph-tine-left-unreadable-crash-recovery-file-s-in-place = { $count ->
    [one] Tine left { $count } unreadable crash-recovery file(s) in place: { $files }.
   *[other] Tine left { $count } unreadable crash-recovery file(s) in place: { $files }.
    }
graph-crash-recovery-is-off-for-this-graph = Crash recovery is off for this graph: { $unavailable }. Your edits still save.
graph-crash-recovery-is-on-again = Crash recovery is on again.
# $error is an untranslated diagnostic from the operating system or backend.
graph-crash-recovery-is-still-off = Crash recovery is still off: { $error }.
graph-crash-recovery-copies-from-an-older-tine-are = Crash-recovery copies from an older Tine are kept untouched in { $file }.
graph-page-already-exists-merge-into = Page “{ $to }” already exists. Merge “{ $from }” into it?
# $error is an untranslated diagnostic from the operating system or backend.
graph-couldn-t-open-the-folder-picker = Couldn't open the { $platform } folder picker. ({ $error })
graph-tine-needs-a-folder-on-the-device-s = Tine needs a folder on the device's own storage. This provider folder can't be opened directly. Use your provider's sync-to-local-folder feature, then pick that local folder in Open graph.
# $setting is storage on Android 10 and older, whose permission is called Storage, otherwise all-files.
graph-grant-all-files-access-for-tine-then = { $setting ->
    [storage] Tine needs the Storage permission. Allow it in Android's settings, under Apps → Tine → Permissions, then try again.
   *[all-files] Grant "All files access" for Tine, then tap Open again.
    }
# $purpose is move when an existing graph is being moved, otherwise create.
graph-new-graph-folder-removed-with-app = { $purpose ->
    [move] Nothing was moved.
   *[create] Nothing was created.
    } Android deletes that folder when the app it belongs to is uninstalled. Choose another folder, for example Documents or a new one.
graph-choose-a-folder-inside-on-my-iphone = Choose a folder inside On My iPhone → { $app } or iCloud Drive → { $app }. Other apps' folders and Files providers aren't supported yet.
# $error is an untranslated diagnostic from the operating system or backend.
graph-couldn-t-prepare-the-icloud-location = Couldn't prepare the iCloud location. ({ $error })
graph-tineoutline-can-only-create-graphs-inside-on = { $app } can only create graphs inside On My iPhone → { $app } or iCloud Drive → { $app }.
# $graphState is open when an existing graph remains open, otherwise none. $error is an untranslated diagnostic.
graph-couldn-t-create-the-graph = { $graphState ->
    [open] Couldn't create the graph. The current graph is still open. ({ $error })
   *[none] Couldn't create the graph. ({ $error })
    }
# $error is an untranslated diagnostic.
graph-new-graph-folder-unusable = Tine can't use the Documents folder. Choose another folder. ({ $error })
graph-open-graph = Open graph
graph-created-the-graph-at-but-couldn-t = Created the graph at { $root }, but couldn't open it. ({ $detail })
graph-created-the-graph-at-but-it = Created the graph at { $root }, but it wasn't opened. You can open this folder again.
graph-created-the-graph-at-and-focused-its = Created the graph at { $root } and focused its existing window.
graph-created-the-graph-at-it-is = Created the graph at { $root }. It is already open.
graph-created-and-opened-the-graph-at = Created and opened the graph at { $root }.
root-recovery-notice = Unsaved edits from { $location } are still on this device. The graph may be moved or unavailable (for example, a disconnected drive). Recover only if these edits belong in this graph.
owner-protection-title = Single-writer protection and the command line are unavailable
owner-protection-editable = You can keep editing. Another Tine process could also write to this graph. Tine retries protection every few seconds.
owner-protection-reason-namespace = Tine cannot use this account’s private coordination folder.
owner-protection-reason-permissions = This account’s coordination folder allows access by other accounts, so Tine has refused to use it.
owner-protection-reason-lock = Tine cannot lock this graph’s coordination file.
owner-protection-reason-handover = Tine could not take ownership from the other process yet.
owner-protection-fix-permissions = Repair permissions makes the folder private without replacing any lock files.
owner-protection-fix-flatpak = Grant this Flatpak access to the coordination folder with the command below, then restart Tine and choose Retry now.
owner-protection-fix-access = Close other Tine apps and stop any tine serve process. Use the command below to inspect the folder. Ask your system administrator to create missing state folders with mode 0700 and make this coordination folder a real directory owned by your account, with mode 0700. Do not delete or replace lock files. Then choose Retry now.
owner-protection-fix-windows-access = Close other Tine apps and stop any tine serve process. Run the command below to select the coordination folder. In Properties → Security → Advanced, disable inheritance and allow access only to your account, SYSTEM and Administrators. The folder must not be a link. Keep existing lock files, then choose Retry now.
owner-protection-repair = Repair permissions
owner-protection-retry = Retry now
owner-protection-copy-command = Copy command
owner-protection-copy-details = Copy diagnostic details
owner-protection-details = Details
owner-protection-status-failed = Could not check protection. The last warning is kept; try Retry now.
owner-protection-retry-failed = Could not retry protection. Check the folder access and try again.
owner-protection-copy-failed = Could not copy. Select the text in Details to copy it manually.
root-recovery-recover = Recover into this graph
root-recovery-not-now = Not now
root-recovery-current-unsaved = Save or resolve this graph's unsaved edits first.
root-recovery-failed = Could not recover the unsaved edits: { $error }
root-moved-notice = The graph folder was moved, replaced or disconnected while open. Your unsaved edits are kept on this device. Close this window, then reopen the graph from its new location, or reconnect its drive and reopen it.
backup-old-location = Made when the graph was at { $path }. That graph may be moved or unavailable (for example, a disconnected drive).
backup-delete-old = Delete backups from this location
backup-delete-old-confirm = Delete the backups made when the graph was at { $path }? The graph may be moved or unavailable (for example, a disconnected drive). These may be the only backups of a graph on a disconnected drive. This removes those local snapshots from this device.
backup-delete-old-failed = Could not delete the backups from this location: { $error }
root-recovery-owner-held = These unsaved edits are still held by another Tine window or process, or by a host that is finishing its save. Close that graph and wait for it to finish, then try again.
root-recovery-unavailable = These unsaved edits are no longer available in device recovery. Reopen the graph to check again.
root-recovery-lock-unavailable = Tine could not reserve this graph for recovery. Close and reopen the graph, then try again.
root-recovery-moved-durability-unwitnessed = The unsaved edits were moved into this graph, but Tine could not confirm the move's durability. Keep this window open and check the recovered edits before closing Tine.
graph-open-other-app = The graph is open in another Tine window.
root-moved-draft-error = The graph folder was moved, replaced or disconnected, and its recovery copy could not be written. Keep this window open and copy your unsaved text until device storage is working again.
graph-merge-unites-tags = Both pages have tags. Before the merge, the remaining page's tags become: { $tags }

## The open graph's folder on Android, and moving the graph out of app storage
# $place is app for Tine's private storage, shared for a folder another app may own (Android/data, Android/media, Android/obb).
graph-home-notice = { $place ->
    [shared] This graph is in a folder that belongs to an app. Android erases it when that app is uninstalled. You can move it to a normal folder, such as Documents.
   *[app] This graph is in Tine's app storage. Android erases it when Tine is uninstalled, and another app, such as Syncthing, cannot sync it. You can move it to a normal folder, such as Documents.
    }
graph-home-move = Move graph…
graph-home-old-copy = The graph was moved here. Its old copy is still at { $path }.
graph-home-old-left = Deleting an old copy of a graph was interrupted. What is left of it is at { $path }. Files are missing there, so do not use it as a graph.
graph-home-delete-old = Delete old copy
graph-home-delete-old-confirm = Delete the old copy at { $path } for good? The graph you have open stays as it is.
graph-home-old-deleted = The old copy was deleted.
graph-home-old-changed = The old copy was not deleted: something in { $path } was added or changed after the move, so it may not be in the open graph. Look there with a file manager first.
graph-home-left-kept = What is left at { $path } was not deleted: it may hold something that isn't in the open graph. Look there with a file manager first.
# $error is an untranslated diagnostic.
graph-home-delete-old-failed = Could not delete the whole old copy: { $error }
graph-move-confirm = Move this graph to { $path }? Tine copies every file, checks the copy and opens the graph there. The old copy stays until you delete it. Keep Tine open until the move is done.
graph-move-running = Moving the graph to { $path }. Keep Tine open…
graph-move-done = The graph is now in { $path }. Its old copy is still on this device. You can delete it now, or later in Settings → Graph.
# Fills the window until Tine is started again. $error is an untranslated diagnostic.
graph-move-stopped = The graph was not moved, and Tine can't open it again right now. Your notes are saved, but you can't type until Tine starts again. Free some space on this device, then close Tine and open it again. ({ $error })
# $detail names untranslated files or folders, or is an untranslated diagnostic; unsaved-unknown and disk-full have none.
graph-move-refused = { $reason ->
    [unsaved] The graph was not moved: changes to these pages aren't saved: { $detail }.
    [unsaved-unknown] The graph was not moved: some changes aren't saved yet. Try again.
    [occupied] The graph was not moved: { $detail } already exists or is inside the graph. Choose another folder.
    [not-a-file] The graph was not moved: { $detail } is a link or a special file, which Tine can't copy.
    [same-name] The graph was not moved: the new folder can't hold { $detail } next to a file whose name differs only in letter case.
    [disk-full] The graph was not moved: there isn't enough free space.
    [not-opened] The graph was not moved: Tine couldn't switch to the copy, which stays at { $detail }.
   *[failed] The graph was not moved. ({ $detail })
    }
graph-switch-refused-texts = Text you typed couldn't be kept in Tine's app folder, so the graph was not switched: { $places }. Copy it, or free some disk space.
root-recovery-look = Look at the texts
