"""Run with /usr/bin/python3 tests/linux_calls_test.py on a Linux Qt WebEngine build."""
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import Mock

from PySide6.QtCore import QUrl

source = Path(__file__).resolve().parents[1] / "src-tauri/src/linux_calls.py"
spec = importlib.util.spec_from_file_location("linux_calls", source)
calls = importlib.util.module_from_spec(spec)
spec.loader.exec_module(calls)


class CallPolicyTests(unittest.TestCase):
    def test_exact_whatsapp_origin(self):
        self.assertTrue(calls.official(QUrl("https://web.whatsapp.com:443/call")))
        for url in ("http://web.whatsapp.com", "https://web.whatsapp.com:8443",
                    "https://web.whatsapp.com.example.org", "https://user@web.whatsapp.com",
                    "file:///example", "about:blank"):
            self.assertFalse(calls.official(QUrl(url)), url)

    def test_deny_capture_without_consent(self):
        for origin, kind, denied in [
            (calls.HOME, calls.CAPTURE.DesktopAudioVideoCapture, set()),
            (calls.HOME, calls.CAPTURE.MediaAudioVideoCapture, {"camera"}),
            (calls.HOME, calls.CAPTURE.MediaAudioCapture, {"microphone"}),
            ("https://example.org", calls.CAPTURE.MediaAudioCapture, set()),
        ]:
            request = Mock()
            request.permissionType.return_value = kind
            request.origin.return_value = QUrl(origin)
            calls.Calls.permission(Mock(denied=denied), request)
            request.deny.assert_called_once()
            request.grant.assert_not_called()


if __name__ == "__main__":
    unittest.main()
