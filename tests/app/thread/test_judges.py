"""The judges of the random runs and kills can fail: they are given broken results."""
from tinekit import account, letters_lost, outline, word, _SAMPLES

q, z = "qaaaa", "zaaaa"


def wrong(page, beside=(), taken=()):
    return account([q], [z], taken, ([page], list(beside)), spare=["start"])


def test_sound():
    assert wrong(f"- start {q}\n- {z}\n") == {"lost": [], "doubled": [], "mixed": []}
    assert wrong(f"- {z}\n", [f"- {q}"])["lost"] == []
    assert wrong(f"- {q}\n", taken=[z])["lost"] == []
    assert wrong(f"- {q} {z}\n- {q} other\n")["doubled"] == []  # two wordings


def test_a_word_that_may_stand_or_not():
    for page in (f"- {q}\n", f"- {q}\n- qaaab\n"):
        assert account([q], [], [], ([page], []), perhaps=["qaaab"]) == {"lost": [], "doubled": [], "mixed": []}


def test_broken():
    assert wrong(f"- {z}\n")["lost"] == [q]
    assert wrong(f"- {q}\n")["lost"] == [z]
    assert wrong(f"- {q} {z}\n- x\n- {q}\n")["doubled"] == [q]
    assert wrong(f"- {q} {q} {z}\n")["doubled"] == [q]
    assert wrong(f"- {q} {z}\n- {q} {z}\n")["doubled"] == [q, z]
    assert wrong(f"- {q}{z}\n")["mixed"] == [q + z]
    assert wrong(f"- {q} {z} qaa\n")["mixed"] == ["qaa"]


def test_letters():
    assert letters_lost([q], [z], [], ([f"- qaa{z}aa\n"], [])) == []
    assert letters_lost([q], [z], [], ([f"- qaa{z}a\n"], [])) == ["a"]
    assert letters_lost([q], [z], [z], ([f"- {q}\n"], [])) == []


def test_outline():
    assert outline("- a\n\t- b\n\t  c\n  id:: 1\n- d\n  :LOGBOOK:\n  CLOCK: x\n  :END:\n\n") == ["a", "  b\nc", "d"]
    assert outline("- a\n  id:: 1\n", hidden=True) == ["a\nid:: 1"]


def test_each_sample_counts_as_one_word():
    written = [word("q", n) for n in range(2 * len(_SAMPLES))]
    text = "- " + " ".join(written) + "\n"
    assert all(text.count(w) == 1 for w in written)
    assert account(written, [], [], ([text], [])) == {"lost": [], "doubled": [], "mixed": []}
    assert account(written, [], [], ([], [text]))["lost"] == []


def test_a_torn_word_shows_whatever_signs_it_has():
    for n in range(len(_SAMPLES)):
        w, other = word("q", n), word("z", n + 1)
        for cut in range(1, len(w)):
            rest = w[cut:]
            wrong = account([w], [other], [], ([f"- {w[:cut]} {other}\n- {rest}\n"], []))
            assert wrong["lost"] == [w] and wrong["mixed"], (w, cut, wrong)
            wrong = account([w], [other], [], ([f"- {w}\n- {rest} {other}\n"], []))
            assert wrong["mixed"] or rest.isascii(), (w, cut, wrong)  # the end of an English word is one, too
            wrong = account([w], [other], [], ([f"- {w[:cut]}{other}{rest}\n"], []))
            assert wrong["lost"] == sorted([w, other]) and wrong["mixed"], (w, cut, wrong)
        assert account([w], [other], [], ([f"- {w}\n- {other}\n- {w}\n"], []))["doubled"] == [w]
