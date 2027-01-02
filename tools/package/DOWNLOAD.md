# Tine Next, a preview

Tine Next is a program for notes written as an outline. It works on a folder of Markdown or Org files, also one that you use with Logseq. Your notes stay on your computer.

**This is a preview. It has faults, and some of what you look for is not there yet.** Before it first opens a folder that has notes in it, it copies the whole folder and tells you where the copy is. Keep that copy: it is an ordinary folder that Logseq opens as it is.

If you have another Tine, it stays as it is. Tine Next has its own settings and doesn't open links or files by itself.

| System | File | First start |
|---|---|---|
| Windows 10, 11 | `…-windows-x86_64-setup.exe`; for ARM computers `…-windows-arm64-setup.exe` | It isn't signed, so Windows warns: "Windows protected your PC". Press **More info**, then **Run anyway**. It needs no administrator. What is different on Windows: [WINDOWS.md](WINDOWS.md). |
| the same, without installing | `….zip` | Unpack it, start `tine-next.exe` in the folder. The same warning. |
| Mac, macOS 14.4 or newer | `….dmg`, for every Mac | Open it and drag Tine Next to Applications. It is signed and notarised. |
| Debian, Ubuntu, Mint | `….deb` | `sudo apt install ./FILE.deb` |
| Fedora, openSUSE | `….rpm` | Fedora: `sudo dnf install ./FILE.rpm`; openSUSE: `sudo zypper install --allow-unsigned-rpm ./FILE.rpm`. It isn't signed. |
| Linux, without installing | `….AppImage` | Allow it to run (`chmod +x FILE`), then start it. It needs WebKitGTK 4.1 and says so if that is missing. |

It doesn't update itself: for a newer one, come back here. To remove it, uninstall it or delete the file; your notes stay.
