#!/usr/bin/env python3
"""Wait for delivery signals from Herdr agents in the caller's workspace."""

import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import time


def run(*args, timeout=10):
    result = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    if result.returncode:
        raise ValueError(result.stderr.strip() or f"{args[0]} {args[1]} failed")
    return result.stdout


def common_dir(cwd):
    if not cwd:
        raise ValueError("agent has no working directory")
    return Path(run("git", "-C", cwd, "rev-parse", "--path-format=absolute",
                    "--git-common-dir").strip()).resolve()


def check_scope(agent, workspace, repo):
    pane = agent["pane_id"]
    if agent["workspace_id"] != workspace:
        raise ValueError(f"{pane} is outside workspace {workspace}")
    cwd = agent.get("foreground_cwd") or agent.get("cwd")
    if common_dir(cwd) != repo:
        raise ValueError(f"{pane} is outside repository {repo}")


def identifiers(agent):
    return agent["pane_id"], agent.get("name")


def select_agents(agents, options, caller, repo):
    live = {target for agent in agents for target in identifiers(agent) if target}
    for target in options.targets:
        if target not in live:
            raise ValueError(f"{target!r} is not a live agent name or pane ID")

    selected = {}
    for agent in agents:
        pane, name = identifiers(agent)
        if caller == pane or any(target in options.exclude for target in (pane, name)):
            continue
        if pane in options.targets or name in options.targets or (
            name and any(name.startswith(prefix) for prefix in options.prefix)
        ):
            check_scope(agent, options.workspace, repo)
            selected[pane] = agent
    return selected


def transition(before, after):
    if (after is None or (before.get("name") and before.get("name") != after.get("name"))
            or before.get("terminal_id") != after.get("terminal_id")):
        return "left"
    if (after.get("completion_seq") or 0) > (before.get("completion_seq") or 0):
        return "completion"
    if (after["agent_status"] == "blocked" and before["agent_status"] != "blocked"
            and (after.get("state_change_seq") or 0) > (before.get("state_change_seq") or 0)):
        return "blocked"
    return None


def watch(options, repo):
    deadline = None if options.timeout is None else time.monotonic() + options.timeout

    def remaining():
        return math.inf if deadline is None else deadline - time.monotonic()

    def herdr(*args):
        seconds = remaining()
        if seconds <= 0:
            raise TimeoutError
        return run("herdr", "agent", *args, timeout=min(10, seconds))

    def snapshot():
        agents = json.loads(herdr("list"))["result"]["agents"]
        return {agent["pane_id"]: agent for agent in agents}

    try:
        pending = select_agents(snapshot().values(), options, os.getenv("HERDR_PANE_ID"), repo)
        if not pending:
            return 3
        while pending:
            time.sleep(max(0, min(options.interval, remaining())))
            current = snapshot()
            for pane, before in list(pending.items()):
                after = current.get(pane)
                event = transition(before, after)
                if event != "left":
                    check_scope(after, options.workspace, repo)
                if event is None:
                    pending[pane] = after
                    continue

                agent = before if event == "left" else after
                output = {
                    "name": agent.get("name"),
                    "pane_id": pane,
                    "status": "left" if event == "left" else agent["agent_status"],
                    "event": event,
                    "terminal_title": agent.get("terminal_title"),
                }
                if options.read_lines:
                    lines = []
                    if event != "left":
                        count = options.read_lines
                        read = herdr("read", pane, "--source", "recent-unwrapped", "--lines", str(count))
                        lines = read.splitlines()[-count:]
                    output["read_lines"] = lines
                print(json.dumps(output), flush=True)
                if not options.all:
                    return 0
                del pending[pane]
        return 0
    except TimeoutError:
        return 2
    except subprocess.TimeoutExpired:
        if remaining() <= 0:
            return 2
        raise


def seconds(value):
    number = float(value)
    if not math.isfinite(number) or number <= 0:
        raise argparse.ArgumentTypeError("must be a finite positive number of seconds")
    return number


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("targets", nargs="*", metavar="AGENT_OR_PANE")
    parser.add_argument("--prefix", action="append", default=[])
    parser.add_argument("--exclude", action="append", default=[])
    parser.add_argument("--repo", type=Path, default=Path.cwd())
    parser.add_argument("--workspace", default=os.getenv("HERDR_WORKSPACE_ID"))
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--read-lines", type=int, default=0)
    parser.add_argument("--timeout", type=seconds)
    parser.add_argument("--interval", type=seconds, default=60)
    options = parser.parse_args(argv)

    try:
        if os.getenv("HERDR_ENV") != "1":
            raise ValueError("HERDR_ENV=1 is required")
        if not options.workspace:
            raise ValueError("HERDR_WORKSPACE_ID or --workspace is required")
        if options.read_lines < 0:
            raise ValueError("--read-lines must be nonnegative")
        return watch(options, common_dir(options.repo))
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired) as error:
        print(f"herdr_wait_agents: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
