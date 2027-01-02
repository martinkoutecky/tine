# What the thread's tests need from a test build (environment variables; unset: nothing is different)

- `TINE_TEST_ANSWER_MS=300` or `300,50`: the core holds back the pages and the accepted edits it sends to a window (not the answers to questions) by so many milliseconds, keeping their order; a list gives the windows their own delays, in the order in which they are opened (the last one holds for all later).
- `TINE_TEST_HELD=word:/path`: what the core says to a window with this word in it is held back until there is a file at that path; all else goes on. So a page can be made that does not come, for as long as a test likes.
- `TINE_TEST_LAST_GRAPH_HELD=/path`: which graph was used last is not written into the settings of the device until there is a file at that path.
- `TINE_TEST_SAVE_MS=2000`: carrying out an errand takes so much longer, between the temporary file being written and flushed (it lies in `logseq/.tine-tmp/`) and the swap with the file; nothing else waits for it.
- `TINE_TEST_YOUNG_MS=2000`: what was typed is young for so long, and not for ten minutes (design/14, T6): a file of another program that lacks older words takes them away.
- `TINE_TEST_COPY=no`: a graph that is opened for the first time is not copied before the first write, also by a build for users. `TINE_TEST_COPY_MS=300`: each file of that copy takes so much longer. `TINE_TEST_COPY_ROOM=1000`: the drive has so many bytes free for it.
- `TINE_TEST_FAULT=%`: a wish that contains this word breaks the core down (a panic), as a fault of ours would.
- `TINE_TEST_FAULT_ASKED=word`: the same for a question; there it costs this answer alone.
- `TINE_TEST_HELD_ASKED=word:/path` logs "trial: asked" for a matching question and pauses the answering thread until the path exists.
- `TINE_TEST_WHITE=1`: the page of each window fails while it is made, the first time that it is loaded.
- `TINE_TEST_FALLS=1`: the core of a window (`near`) falls where a test asks for it in the page: `sessionStorage.falls = "typed:x reads"`, one after the other, each once: in the function `typed` at a text with x, then in `reads`. It is a real fall of the browser's: the function is entered with an address where nothing is.
- `TINE_TEST_QUESTION_HANGS=1`: the page of a question in a window of its own never says that it can be answered, as if its web view hung; the box of the system comes instead.
- `TINE_TEST_PLUGINS=port`: a test is at the door of plugins. For each graph that is opened the app goes to this port on this computer, and lines of JSON go both ways (`Played` and `Back` in `crates/doors/src/trial.rs`): switch a plugin on or off; or play the door itself (from the first `Begin` on): begin a program, say a line to it, end it, and hear what it says.
- `TINE_TEST_PLUGINS_TIME_MS=2000`: a plugin may be at one thing for so long, and not for half a minute.
- `TINE_TEST_PLUGINS_REST_MS=1000`: a plugin rests when it has had nothing to do for so long, and not for a minute.
- `TINE_TEST_PLUGINS_LOCK=none` or `frame`: a plugin runs without its lock, or with that of the frame alone and all of a browser's functions. So a test sees that the ways out it tries are ways at all.
