import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import cli_owner_card_check as checker


HELP = {
    "root": """Workbench commands:
  version     Print the version (also --version)
  session [SCRIPT]   Start a file session
""",
    "device": """Usage:
  variax-workbench device list [--json]
  variax-workbench device download variax|podxt [--yes] [--json]
  variax-workbench device recall podxt CHANNEL --yes --confirm [--json]
  variax-workbench device recall variax BANK SLOT --yes --confirm
  variax-workbench device edit-session podxt [SCRIPT]
""",
    "diagnostics": "  variax-workbench diagnostics status [--log FILE]\n",
    "podxt-session": "  undo --yes --confirm | undo --cancel\n",
    "editor-session": """  device download FAMILY ...
  variax live-edit [--unit ID] --yes --confirm
PODxt Tone Locker in an editor session (podxt device-locker COMMAND):
  read SLOT... --yes --confirm [--unit ID]
  status
  revert selected --confirm | revert staged --confirm
""",
}

CARD = """```sh
"$WB" --version
"$WB" diagnostics status
"$WB" device list --json
"$WB" device download podxt --yes
"$WB" device recall podxt 1B --json --yes --confirm
"$WB" device recall variax 'Custom 1' 1 --confirm
"$WB" device edit-session podxt
```
```podxt-session
undo --yes --confirm
undo --cancel
```
```sh
"$WB" session
```
```editor-session
variax live-edit --unit 'variax:bridge' --yes --confirm
podxt device-locker read 1B --yes --confirm
device download variax --yes --json
podxt device-locker status
podxt device-locker revert staged --confirm
```
"""


class OwnerCardCheckTests(unittest.TestCase):
    def test_card_command_and_flag_matches(self):
        self.assertEqual(checker.check_card(CARD, HELP), (15, []))

    def test_rejects_unknown_commands_flags_and_missing_device_paths(self):
        bad = CARD.replace("device list", "device missing").replace(
            "'Custom 1' 1 --confirm", "'Custom 1' 1 --json --confirm"
        ).replace("undo --cancel", "undo --unit ID")
        _, errors = checker.check_card(bad, HELP)
        self.assertEqual(len(errors), 4)
        self.assertIn("command missing", errors[0])
        self.assertIn("--json", errors[1])
        self.assertIn("--unit", errors[2])
        self.assertEqual(errors[3], "device command missing from card: device list")

    def test_locker_help_is_scoped_to_locker_commands(self):
        bad = CARD.replace("podxt device-locker status", "podxt device-locker status --yes")
        _, errors = checker.check_card(bad, HELP)
        self.assertEqual(len(errors), 1)
        self.assertIn("--yes", errors[0])

    def test_only_fixed_help_arguments_reach_the_binary(self):
        with TemporaryDirectory() as folder:
            card = Path(folder) / "card.md"
            card.write_text(CARD, encoding="utf-8")
            with patch("sys.argv", ["checker", "wb", "--card", str(card)]):
                with patch.object(checker.subprocess, "run") as run, patch("builtins.print"):
                    run.side_effect = [
                        checker.subprocess.CompletedProcess([], 0, stdout=HELP[topic])
                        for topic in checker.HELP
                    ]
                    checker.main()
                    self.assertEqual(
                        [call.args[0][1:] for call in run.call_args_list],
                        [list(args) for args in checker.HELP.values()],
                    )
                    self.assertTrue(all(call.kwargs["check"] for call in run.call_args_list))


if __name__ == "__main__":
    unittest.main()
