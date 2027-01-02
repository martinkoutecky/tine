# Bytes that must not move

Spec chapters 13 ("The lines you did not edit stay as they were"), 12, 02, 04, 05 and 06.

- `unchanged/`: each file must come back byte for byte when it is opened, shown and saved with nothing changed.
- `<name>/before.*`, `edit.md`, `after.*`: one small edit, said in words, and the whole file as it must then be. The
  difference between `before` and `after` is exactly what the edit is about: every other byte stays.

`<UUID>` stands for any new UUID. Times in `edit.md` are local time. The bytes matter (CR LF, byte order mark, missing
final newline, tabs): copy the files as they are.
