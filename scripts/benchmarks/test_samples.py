"""Deterministic process races from the supplementary desktop probe."""
import unittest
from contextlib import nullcontext
from unittest.mock import Mock
from types import SimpleNamespace

import psutil
import desktop
import native
from summary import summarize


def process(pid):
    p = Mock(pid=pid)
    p.oneshot.return_value = nullcontext()
    p.name.return_value = "WebView"
    p.memory_info.return_value = SimpleNamespace(rss=123)
    p.cpu_times.return_value = SimpleNamespace(user=2, system=1)
    p.create_time.return_value = pid
    p.num_threads.return_value = 3
    p.num_handles.return_value = p.num_fds.return_value = 5
    p.io_counters.return_value = SimpleNamespace(read_bytes=3, write_bytes=5)
    return p


def report(*rows):
    data = dict(samples=[(i,"search",{"web":r}) for i,r in enumerate(rows)], events=[])
    return summarize(data)["usage"]["search"]["groups"]


class NativeTiming(unittest.TestCase):
    def test_coalesced_ticks_never_replay_measurements(self):
        timer = Mock()
        timer.control.return_value = [SimpleNamespace(flags=0, data=3)]
        with unittest.mock.patch.object(native.select, "KQ_EV_ERROR", 0x4000, create=True):
            native.wait_tick(timer)
            timer.control.assert_called_once_with(None, 1, 1.)
            timer.control.return_value = []
            with self.assertRaises(RuntimeError):
                native.wait_tick(timer)

    def test_launcher_runs_once_and_prior_failure_still_fails(self):
        with unittest.mock.patch.object(native, "desktop_checks", side_effect=RuntimeError("incomplete")), \
             unittest.mock.patch.object(native.sys, "argv", ["native.py", "binary", "4"]), \
             unittest.mock.patch("launcher.run") as run:
            with self.assertRaisesRegex(RuntimeError, "incomplete"):
                native.main()
            run.assert_called_once_with("binary", False)


class Samples(unittest.TestCase):
    def setUp(self):
        self.a, self.b = process(23), process(42)
        patch = unittest.mock.patch.object(desktop, 'descendants', return_value=[self.a,self.b])
        patch.start()
        self.addCleanup(patch.stop)
        env = unittest.mock.patch.dict(desktop.os.environ, GITHUB_ACTIONS="false")
        env.start()
        self.addCleanup(env.stop)

    def read(self):
        return desktop.sample(process(1), False, None)

    def test_disappears_after_cpu(self):
        self.b.num_threads.side_effect = psutil.NoSuchProcess(42)
        self.assertEqual(set(self.read()), {"host"})
        self.assertEqual(report({"cpu":1,"rss":5},self.read()["host"]), {})

    def test_missing_optional_metrics(self):
        before = self.read()["web"]
        self.b.io_counters.side_effect = psutil.AccessDenied(42)
        self.b.num_handles.side_effect = self.b.num_fds.side_effect = OSError()
        after = self.read()["web"]
        summary = report(before,after)["web"]
        self.assertIsNone(summary["reads"])
        self.assertIsNone(summary["writes"])
        self.assertIsNone(summary["handles"])
        self.assertEqual(summary["rss"],246/1e6)
        self.assertEqual(summary["processes"],2)
        self.assertEqual(summary["cpu"],0)  # measured unchanged counter

    def test_replaced_member_with_same_count(self):
        row = self.read()["web"]
        self.b.create_time.return_value += 5
        self.assertIsNone(report(row,self.read()["web"])["web"]["cpu"])

    def test_incomplete_sequence_still_fails(self):
        with self.assertRaises(RuntimeError):
            summarize(dict(samples=[],events=[dict(samples=[[1]])]))


if __name__ == "__main__":
    unittest.main()
