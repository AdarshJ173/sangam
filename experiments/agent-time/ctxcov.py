"""pytest plugin: records which lines of a package each test runs. Load with -p ctxcov; set CTX_SRC and CTX_OUT."""
import os

import coverage
import pytest

_cov = coverage.Coverage(data_file=os.path.join(os.environ["CTX_OUT"], "cov." + os.environ.get("PYTEST_XDIST_WORKER", "main") + f".{os.getpid()}"),
                         source=[os.environ["CTX_SRC"]], config_file=False, messages=False)
_cov.start()


@pytest.hookimpl(hookwrapper=True, tryfirst=True)
def pytest_runtest_protocol(item):
    _cov.switch_context(item.nodeid)
    yield
    _cov.switch_context("")


@pytest.hookimpl(trylast=True)
def pytest_sessionfinish(session):
    _cov.stop()
    _cov.save()
