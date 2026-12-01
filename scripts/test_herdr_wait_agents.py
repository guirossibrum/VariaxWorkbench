import contextlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import herdr_wait_agents as watcher


class WatchTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = cls.enterClassContext(tempfile.TemporaryDirectory())
        cls.repo = Path(tmp) / "project"
        cls.sibling = Path(tmp) / "project2"
        cls.other = Path(tmp) / "unrelated"
        cls.linked = Path(tmp) / "linked"
        for repo in (cls.repo, cls.sibling, cls.other):
            subprocess.run(["git", "init", "-q", repo], check=True)
        subprocess.run(
            ["git", "-C", cls.repo, "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
             "commit", "-qm", "fixture", "--allow-empty"], check=True,
        )
        subprocess.run(["git", "-C", cls.repo, "worktree", "add", "-q", "--detach", cls.linked],
                       check=True)

    def agent(self, pane="w19:p1", name="variax-lane1", status="idle", **fields):
        return dict({
            "pane_id": pane, "workspace_id": pane.split(":")[0], "name": name,
            "agent_status": status, "terminal_title": "Lane 1", "cwd": str(self.repo),
            "completion_seq": 7, "state_change_seq": 9,
        }, **fields)

    def watch(self, snapshots, *args):
        queue = iter(snapshots)
        now = 0
        reads = []
        run = watcher.run

        def dispatch(*command, timeout=10):
            if command[:3] == ("herdr", "agent", "list"):
                return json.dumps({"result": {"agents": next(queue)}})
            if command[:3] == ("herdr", "agent", "read"):
                reads.append(command[3:])
                return "first\nsecond\nthird\n"
            self.assertEqual(command[0], "git")
            return run(*command, timeout=timeout)

        def sleep(seconds):
            nonlocal now
            now += seconds

        env = {"HERDR_ENV": "1", "HERDR_WORKSPACE_ID": "w19", "HERDR_PANE_ID": "w19:p0"}
        out, err = io.StringIO(), io.StringIO()
        with (patch.dict("os.environ", env), patch.object(watcher, "run", dispatch),
              patch.object(watcher.time, "monotonic", lambda: now),
              patch.object(watcher.time, "sleep", sleep),
              contextlib.redirect_stdout(out), contextlib.redirect_stderr(err)):
            code = watcher.main(["--repo", str(self.repo), "--interval", "1", *args])
        return code, [json.loads(line) for line in out.getvalue().splitlines()], err.getvalue(), reads

    def test_already_idle_and_done_to_idle_only_time_out(self):
        for start in ("idle", "done"):
            with self.subTest(start=start):
                code, events, _, _ = self.watch(
                    [[self.agent(status=start)], [self.agent(state_change_seq=10)]],
                    "variax-lane1", "--timeout", "1.5",
                )
                self.assertEqual((code, events), (2, []))

    def test_completion_by_pane_with_recent_output(self):
        code, events, _, reads = self.watch(
            [[self.agent()], [self.agent(status="done", completion_seq=8)]],
            "w19:p1", "--read-lines", "2",
        )
        self.assertEqual(code, 0)
        self.assertEqual(events, [{
            "name": "variax-lane1", "pane_id": "w19:p1", "status": "done",
            "event": "completion", "terminal_title": "Lane 1", "read_lines": ["second", "third"],
        }])
        self.assertEqual(reads, [("w19:p1", "--source", "recent-unwrapped", "--lines", "2")])

    def test_all_waits_for_blocked_and_disappearance(self):
        first, second = self.agent(), self.agent("w19:p2", "variax-grok")
        stale = dict(first, agent_status="blocked")
        ready = dict(first, agent_status="blocked", state_change_seq=10)
        code, events, _, _ = self.watch(
            [[first, second], [stale, second], [first, second], [ready, second], []],
            "--prefix", "variax-lane", "--prefix", "variax-grok", "--all",
        )
        self.assertEqual(code, 0)
        self.assertEqual([(e["pane_id"], e["event"]) for e in events],
                         [("w19:p1", "blocked"), ("w19:p2", "left")])

    def test_name_cleared_reports_left_even_if_pane_remains(self):
        start = self.agent()
        code, events, _, reads = self.watch(
            [[start], [dict(start, name=None)]], "variax-lane1", "--read-lines", "2",
        )
        self.assertEqual(code, 0)
        self.assertEqual((events[0]["event"], events[0]["name"], events[0]["pane_id"]),
                         ("left", "variax-lane1", "w19:p1"))
        self.assertEqual(reads, [])

    def test_self_and_explicit_exclusion_leave_no_targets(self):
        code, events, _, _ = self.watch(
            [[self.agent("w19:p0"), self.agent("w19:p2", "variax-lane2")]],
            "--prefix", "variax-lane", "--exclude", "w19:p2",
        )
        self.assertEqual((code, events), (3, []))

    def test_same_label_in_another_workspace_is_never_a_target(self):
        other = self.agent("w8:p1", "other-lane1")
        for target, expected in (("Lane 1", "not a live agent"), ("w8:p1", "outside workspace"),
                                 ("other-lane1", "outside workspace")):
            with self.subTest(target=target):
                code, events, error, _ = self.watch([[self.agent(), other]], target)
                self.assertEqual((code, events), (1, []))
                self.assertIn(expected, error)

    def test_agent_in_another_repo_is_an_error(self):
        code, events, error, _ = self.watch(
            [[self.agent(foreground_cwd=str(self.other))]], "--prefix", "variax-lane",
        )
        self.assertEqual((code, events), (1, []))
        self.assertIn("outside repository", error)

    def test_external_linked_worktree_matches(self):
        start = self.agent(foreground_cwd=str(self.linked))
        code, events, _, _ = self.watch(
            [[start], [dict(start, completion_seq=8)]], "variax-lane1",
        )
        self.assertEqual((code, events[0]["event"]), (0, "completion"))

    def test_sibling_path_with_same_prefix_is_rejected(self):
        code, events, error, _ = self.watch(
            [[self.agent(cwd=str(self.sibling))]], "w19:p1",
        )
        self.assertEqual((code, events), (1, []))
        self.assertIn("outside repository", error)


if __name__ == "__main__":
    unittest.main()
