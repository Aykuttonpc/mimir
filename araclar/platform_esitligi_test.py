import json
import tempfile
import unittest
from pathlib import Path

import platform_esitligi as pe

FILES = {
    "api/src/Mimir.Api/Controllers/A.cs": '[Route("api/me")]\n[HttpGet]\n[HttpPatch("privacy")]\n[HttpDelete("devices/{id:guid}")]\nSendAsync("Typing", x)',
    "android/app/src/main/a.kt": 'val root = "api/me"\nget("$root/privacy"); get("api/me")\nconnection.on("Typing")',
    "android/data/src/main/b.kt": 'delete("api/me/devices/$token")',
    "crypto/src/a.rs": "",
    "desktop/core/src/commands.rs": 'match command {\n        "room" => 1,\n        "addFriend" => 1,\n        other => Err(Error::BadCommand(other',
    "desktop/core/src/client.rs": '"api/me" "api/me/devices/{}" "api/me/privacy" match n { "Typing" => 1 }',
    "desktop/app/ui/app.js": "call('addFriend')",
    "desktop/app/ui/room.js": "call('room', {})",
    "desktop/app/src/main.rs": "",
    "desktop/call/src/lib.rs": "",
    "ios/Mimir/A.swift": 'core.run(\n  "addFriend")',
}


class Parity(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        for path, text in FILES.items():
            self.write(path, text)
        self.record()

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def record(self, differences=(), screens=None):
        self.write(pe.RECORD, json.dumps({"farklar": list(differences), "ekranlar": screens or {}}))

    def errors(self):
        return pe.check(self.root)[0]

    def test_equal_platforms_pass(self):
        self.assertEqual([], self.errors())

    def test_missing_endpoint_is_reported_until_recorded(self):
        self.write("android/app/src/main/a.kt", 'get("api/me")\n.on("Typing")')
        self.assertTrue(any("uc:api/me/privacy" in e and "android" in e for e in self.errors()))
        self.record([{"ad": "Gizlilik", "yok": ["android"], "tur": "eksik", "neden": "sırada", "neler": ["uc:api/me/privacy"]}])
        self.assertEqual([], self.errors())

    def test_missing_command_and_event(self):
        self.write("ios/Mimir/A.swift", "")
        self.write("desktop/core/src/client.rs", '"api/me" "api/me/devices/{}" "api/me/privacy"')
        text = " ".join(self.errors())
        self.assertIn("komut:addFriend", text)
        self.assertIn("olay:Typing", text)

    def test_closed_gap_must_leave_the_record(self):
        self.record([{"ad": "Oda", "yok": ["iphone"], "tur": "eksik", "neden": "sırada", "neler": ["komut:room"]}])
        self.assertTrue(any("artık fark değil" in e for e in self.errors()))

    def test_reason_is_required(self):
        self.record([{"ad": "Oda", "yok": [], "tur": "istisna", "neden": " ", "neler": []}])
        self.assertEqual(1, len(self.errors()))

    def test_screen_evidence(self):
        self.record(screens={"Oda": {"android": "android/app/src/main/a.kt::Typing", "iphone": "ios/Mimir/A.swift::yok"}})
        text = " ".join(self.errors())
        self.assertIn("ekran:Oda", text)
        self.assertIn("bulunamadı", text)


if __name__ == "__main__":
    unittest.main()
