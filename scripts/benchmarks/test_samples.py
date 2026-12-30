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
    def test_control_and_app_startup_are_distinct(self):
        stages = {}
        self.assertTrue(native.timing("SHOT startupTiming 500 0.2 10 1 0.5 0.3", stages))
        self.assertTrue(native.timing("SHOT bootTiming -1 25 8", stages))
        self.assertNotIn("appModuleMs", stages)
        self.assertEqual(stages["engineOpenMs"], 10)
        self.assertTrue(native.timing("SHOT bootTiming 40 60 99", stages))
        self.assertEqual(stages["appModuleMs"], 40)
        self.assertEqual(stages["elements"], 99)
        self.assertFalse(native.timing("SHOT results", stages))
        with self.assertRaises(ValueError):
            native.timing("SHOT startupTiming 55", stages)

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


class RecoveryWindows(unittest.TestCase):
    def fixture(self):
        samples = []
        for i in range(6):
            group = dict(host=dict(processes=1, rss=(100+i)*1e6, cpu=1, threads=2, pss=60e6),
                         web=dict(processes=1, rss=200e6, cpu=2, threads=6))
            for tick in range(2):
                samples.append((10*i+tick, "recover"+str(i), group))
        return dict(samples=samples, events=[dict(elements=200+i, rows=24) for i in range(6)],
                    lifecycle=dict(previews=[dict(elements=80, rows=1, heapMB=n) for n in [8,11,7]],
                                   idle={"dispatch":1, "listRender":3}),
                    hiddenIndex=False, hiddenIndexTotal=1201)

    def test_aggregate_memory_and_optional_metrics(self):
        r = summarize(self.fixture())["retention"]
        self.assertEqual(r["rssEarlyMB"], 300.5)
        self.assertEqual(r["rssLateMB"], 304.5)
        self.assertEqual(r["rssDeltaMB"], 4)
        self.assertNotIn("pssDeltaMB", r)
        self.assertEqual(r["recoveryDelta_elements"], 5)
        self.assertNotIn("recoveryDelta_heapMB", r)
        self.assertEqual(r["previewDelta_heapMB"], -1)
        self.assertEqual(r["idleSearches"], 1)
        self.assertEqual(r["idleListRenders"], 3)
        self.assertEqual(r["minimizedDuringIndex"], 0)
        self.assertEqual(r["recordsBeforeRestore"], 1201)

    def test_idle_split_preserves_all_cpu_time(self):
        sample = lambda cpu: dict(host=dict(processes=1, threads=4, rss=100, cpu=cpu))
        data = dict(events=[], samples=[(t, "restoredIdle", sample(c))
                    for t, c in [(0, 2), (4, 4), (11, 6), (21, 7), (22, 8)]])
        usage = summarize(data)["usage"]
        self.assertEqual([usage["restored"+phase]["groups"]["host"]["cpuSeconds"]
                          for phase in ("Idle", "First", "Second")], [6, 4, 2])

    def test_incomplete_group_omits_delta(self):
        data = self.fixture()
        del data["samples"][8][2]["web"]
        self.assertNotIn("rssDeltaMB", summarize(data)["retention"])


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
