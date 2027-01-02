"""What fewer.py leaves out, on small tests of no app. Run: python3 -m pytest tests/app/test_fewer.py --confcutdir=tests/app/nowhere"""
import os, pathlib, re, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
TESTS = '''import pytest, time
@pytest.mark.many("b")
@pytest.mark.parametrize("x", ["a", "b", "c"])
def test_x(x): pass
def test_slow(): time.sleep(%s)
def test_last(): pass
def test_red(): assert %s
'''


def run(tmp, *args, slow=0, good=True, lanes=False, **env):
    (tmp / "conftest.py").write_text("from fewer import Fewer\ndef pytest_configure(config):\n    config.addinivalue_line('markers', 'many(usual): x')\n    config.pluginmanager.register(Fewer(config))\n")
    (tmp / "test_small.py").write_text(TESTS % (slow, good))
    clean = {k: v for k, v in os.environ.items() if k not in ("VARIANTS", "FULL", "SEEDS", "AGAIN", "RUN_GREEN", "RUN_ENDS")}
    how = [HERE / "lanes.py"] if lanes else ["-m", "pytest", "-v"]
    r = subprocess.run([sys.executable, *how, "-p", "no:cacheprovider", *(args or ["test_small.py"])], cwd=tmp, env={**clean, "PYTHONPATH": str(HERE), **env}, capture_output=True, text=True)
    r.ran = set(re.findall(r"^test_small.py::(\S+) (?:PASSED|FAILED)", r.stdout, re.M))
    return r


def test_one_variant_unless_all_are_asked_for_or_one_is_named(tmp_path):
    rest = {"test_slow", "test_last", "test_red"}
    for lanes in False, True:
        r = run(tmp_path, lanes=lanes)
        assert (r.returncode, r.ran) == (0, {"test_x[b]"} | rest), r.stdout
        assert "LEFT OUT: 2 more variants of test_small.py::test_x" in r.stdout
    assert run(tmp_path, VARIANTS="all").ran == {"test_x[a]", "test_x[b]", "test_x[c]"} | rest
    assert run(tmp_path, "test_small.py::test_x[c]", "test_small.py::test_x[a]").ran == {"test_x[c]", "test_x[a]"}
    assert run(tmp_path, "test_small.py", "-k", "x and c").ran == {"test_x[c]"}


def test_what_was_green_is_not_run_again_till_something_changes(tmp_path):
    program = tmp_path / "program"
    program.write_text("one")
    with_list = dict(RUN_GREEN=str(tmp_path / "list"), TINE_BIN=str(program))
    assert run(tmp_path, good=False, **with_list).returncode == 1
    again = run(tmp_path, good=False, **with_list)
    assert (again.returncode, again.ran) == (1, {"test_red"}), again.stdout
    assert "3 tests were green today" in again.stdout
    assert len(run(tmp_path, good=False, AGAIN="1", **with_list).ran) == 4
    assert len(run(tmp_path, **with_list).ran) == 4, "the test file is another"
    nothing = run(tmp_path, **with_list)
    assert (nothing.returncode, nothing.ran) == (0, set()), nothing.stdout
    program.write_text("two")
    assert len(run(tmp_path, **with_list).ran) == 4


def test_it_ends_before_its_limit_and_goes_on_there(tmp_path):
    program = tmp_path / "program"
    program.write_text("one")
    with_list = dict(RUN_GREEN=str(tmp_path / "list"), TINE_BIN=str(program))
    cut = run(tmp_path, slow=2, RUN_ENDS=str(time.time() + 62), **with_list)
    assert (cut.returncode, cut.ran >= {"test_x[b]", "test_slow"}) == (124, True), cut.stdout
    assert "not run: test_small.py::test_red" in cut.stdout
    rest = run(tmp_path, slow=2, **with_list)
    assert rest.returncode == 0 and "test_red" in rest.ran and "test_slow" not in rest.ran, rest.stdout
