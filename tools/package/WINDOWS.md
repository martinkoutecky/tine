## Tine on Windows: what to know in this preview

Your notes stay plain files in your own folder. Windows differs from Linux in a few things, and Tine lives with them:

| When | What can happen | What you can do |
|---|---|---|
| The power goes, or Windows crashes | What you typed in the last third of a second can be lost, in rare cases the last few seconds. A page that you had just deleted, renamed or changed can be back as it was before. | Look into the page's history and under the unsaved texts: the newer text is there. |
| Another program, such as a sync service, saves the same page in the same instant as Tine | What that program wrote in that one save can be lost, never what you typed. This is very rare. | Nothing. |
| A virus scanner, OneDrive or an editor holds a file | The page is saved a little later; if it takes long, Tine names the page. Restoring, deleting or adding a file may say that it didn't work. | Do it again after a moment. |
| Your notes are in OneDrive and you are offline | Pages that are only in the cloud are missing until you are online. If the graph's settings file is among them, you can only read until then. | Right-click the graph's folder and choose "Always keep on this device". |
| Your notes are on a network drive | Changes from another computer may show only when you come back to the window. After sleep or a lost connection, what you type waits on this computer. | Open the graph again after such a break. |
| Your notes lie inside Linux on Windows (`\\wsl.localhost\…`) | Files can be damaged if Linux writes at the same time. | Keep the notes in a folder of Windows; Linux reaches it under `/mnt/c/`. |
| You want to move or rename the graph's folder, or eject its stick | Windows refuses while Tine has the graph open. | Close the graph first. |
| Your notes come from Linux, a Mac or a phone | Of two files whose names differ only in capitals, one is missing on Windows; so is a file with `:` or `?` in its name. On the other device they stay. | Rename them there. |

Commands typed in a terminal (`tine-next …`) print nothing there yet. Into a file or another program they do.
