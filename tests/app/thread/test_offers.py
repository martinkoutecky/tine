"""One failure for each thing the thread needs and the program does not offer at all."""
import os

import pytest

import offers


@pytest.mark.parametrize("name", offers.ALL)
def test_offered(name):
    if name == "composing" and "IME_ROOT" not in os.environ:
        pytest.skip("not under perf/composition/input-methods.sh")
    assert offers.missing(name) is None, offers.missing(name)
