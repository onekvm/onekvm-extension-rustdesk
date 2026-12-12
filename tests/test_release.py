"""Exercise the release gate without contacting GitHub."""

import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "scripts/check-rustdesk-version.py"
spec = importlib.util.spec_from_file_location("release", SCRIPT)
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.marker = root / "version"
        self.marker.write_text("1.5.1\n")
        self.recipe = root / "onekvm-extension-rustdesk_1.5.1.bb"
        self.recipe.write_text('PR = "r5"\n')
        paths = patch.multiple(release, VERSION_FILE=self.marker, RECIPES=root)
        paths.start()
        self.addCleanup(paths.stop)

    def test_update_follows_pinned_submodule_and_is_idempotent(self):
        def github(path):
            if path == "rustdesk/git/trees/1.5.5?recursive=1":
                return {"truncated": False, "tree": [
                    {"path": "libs/hbb_common", "sha": "pinned"},
                    {"path": release.MESSAGE, "sha": release.REVIEWED[release.MESSAGE]},
                ]}
            self.assertEqual(path, "hbb_common/contents/protos/rendezvous.proto?ref=pinned")
            return {"sha": release.REVIEWED[release.RENDEZVOUS]}

        with patch.object(release, "github", github):
            release.check_release("1.5.5", True)
            release.check_release("1.5.5", True)
            release.check_release("1.5.5", False)
        self.assertEqual(self.marker.read_text(), "1.5.5\n")
        self.assertFalse(self.recipe.exists())
        self.assertEqual(self.recipe.with_name("onekvm-extension-rustdesk_1.5.5.bb").read_text(), 'PR = "r5"\n')

    def test_protocol_changes_block_writes(self):
        for changed in release.REVIEWED:
            with self.subTest(changed=changed):
                hashes = {**release.REVIEWED, changed: "unreviewed"}
                tree = {"truncated": False, "tree": [
                    {"path": "libs/hbb_common", "sha": "pinned"},
                    {"path": release.MESSAGE, "sha": hashes[release.MESSAGE]},
                ]}
                with patch.object(release, "github", side_effect=[tree, {"sha": hashes[release.RENDEZVOUS]}]):
                    with self.assertRaisesRegex(RuntimeError, "changed since protocol review"):
                        release.check_release("1.5.5", True)
                self.assertEqual(self.marker.read_text(), "1.5.1\n")
                self.assertTrue(self.recipe.exists())

    def test_invalid_updates_fail_before_network_access(self):
        with patch.object(release, "github") as api:
            for version in ("1.5.0", "1.6.0-beta", "invalid"):
                with self.assertRaises(RuntimeError):
                    release.check_release(version, True)
            with self.assertRaises(RuntimeError):
                release.check_release("1.5.5", False)
            self.recipe.write_text('PV = "0.1.17"\n')
            with self.assertRaises(RuntimeError):
                release.check_release("1.5.5", True)
            self.recipe.with_name("onekvm-extension-rustdesk_1.5.5.bb").touch()
            with self.assertRaises(RuntimeError):
                release.check_release("1.5.5", True)
            api.assert_not_called()
