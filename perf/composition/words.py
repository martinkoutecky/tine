"""An input method for ibus that behaves like a phone's English keyboard: every word is composed letter by letter, a blank ends it. SIGUSR1: it writes a word without any key, as dictation does. It writes what it is told into $WORK/words.log, with its pid."""
import os, signal, sys, time, gi
gi.require_version("IBus", "1.0")
from gi.repository import GLib, GObject, IBus

# so many seconds pass before it says that a key is none of its own: as with a slow one, or on a busy computer
REFUSES_AFTER = float(os.environ.get("REFUSES_AFTER", 0))
KEEPS_RELEASES = "KEEPS_RELEASES" in os.environ
LOG = open(os.environ["WORK"] + "/words.log", "a", buffering=1)
def log(*a): print(f"{time.time() * 1000:.1f}", *a, file=LOG)

class Words(IBus.Engine):
    __gtype_name__ = "WordsEngine"
    word = ""
    now = None
    def show(self):
        t = IBus.Text.new_from_string(self.word)
        t.append_attribute(IBus.AttrType.UNDERLINE, IBus.AttrUnderline.SINGLE, 0, len(self.word))
        # COMMIT: what is composed becomes text when the focus goes, as phones do (finishComposingText)
        self.update_preedit_text_with_mode(t, len(self.word), bool(self.word), IBus.PreeditFocusMode.COMMIT)
    def end(self, more=""):
        w, self.word = self.word + more, ""
        self.show()
        if w: self.commit_text(IBus.Text.new_from_string(w))
    def do_process_key_event(self, key, code, state):
        if state & IBus.ModifierType.RELEASE_MASK and KEEPS_RELEASES: return True
        if state & (IBus.ModifierType.RELEASE_MASK | IBus.ModifierType.CONTROL_MASK | IBus.ModifierType.MOD1_MASK): return False
        c = chr(IBus.keyval_to_unicode(key) or "\0") if isinstance(IBus.keyval_to_unicode(key), int) else IBus.keyval_to_unicode(key)
        if c.isalpha(): self.word += c; self.show(); return True
        if key == IBus.KEY_BackSpace and self.word: self.word = self.word[:-1]; self.show(); return True
        if c == " " and self.word: self.end(" "); return True
        if self.word: self.end()
        time.sleep(REFUSES_AFTER)
        return False
    def do_reset(self): log("reset", repr(self.word)); self.word = ""
    def do_enable(self): Words.now = self
    def do_focus_in(self): Words.now = self; log("focus in")
    def do_focus_out(self): log("focus out", repr(self.word)); self.word = ""

IBus.init()
bus = IBus.Bus()
factory = IBus.Factory.new(bus.get_connection())
factory.add_engine("words", GObject.type_from_name("WordsEngine"))
c = IBus.Component.new("org.example.Words", "words", "0", "", "", "", "", "")
c.add_engine(IBus.EngineDesc.new("words", "words", "", "en", "", "", "", "us"))
bus.register_component(c)
bus.request_name("org.example.Words", 0)
def says():
    log("says")
    Words.now.commit_text(IBus.Text.new_from_string("said"))
    return True
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, says)
log("ready", os.getpid())
GLib.MainLoop().run()
