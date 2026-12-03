"""商用许可白名单 + edition 护栏开关单测（A 路线）。"""
import os
import unittest
from unittest import mock

import model_licenses as L


class ModelLicenseTest(unittest.TestCase):
    def test_u2net_family_commercial_safe(self):
        for name in ("u2netp", "u2net", "u2net_human_seg", "u2net_cloth_seg", "silueta"):
            self.assertTrue(L.is_commercial_safe(name), name)
            self.assertEqual(L.license_info(name)["license"], "Apache-2.0")

    def test_birefnet_family_commercial_safe(self):
        for name in ("birefnet-general", "birefnet-general-lite", "birefnet-portrait",
                     "birefnet-massive", "birefnet-dis", "birefnet-hrsod", "birefnet-cod"):
            self.assertTrue(L.is_commercial_safe(name), name)
            self.assertEqual(L.license_info(name)["license"], "MIT")

    def test_nc_undeclared_sam_not_safe(self):
        for name in ("bria-rmbg", "isnet-anime", "isnet-general-use", "sam"):
            self.assertFalse(L.is_commercial_safe(name), name)

    def test_unknown_model_fails_closed(self):
        self.assertFalse(L.is_commercial_safe("totally-unknown"))
        self.assertEqual(L.license_info("totally-unknown")["license"], "UNKNOWN")

    def test_whitelist_exact_12_of_16(self):
        self.assertEqual(len(L.commercial_safe_models()), 12)
        self.assertEqual(len(L.LICENSES), 16)

    def test_all_known_models_covered(self):
        known = {"bria-rmbg", "birefnet-general", "birefnet-massive", "birefnet-portrait",
                 "u2net_human_seg", "isnet-anime", "birefnet-general-lite", "u2net",
                 "u2netp", "silueta", "isnet-general-use", "u2net_cloth_seg",
                 "birefnet-dis", "birefnet-hrsod", "birefnet-cod", "sam"}
        self.assertEqual(known, set(L.LICENSES))


class EditionGuardTest(unittest.TestCase):
    def test_guard_default_off(self):
        import edition_policy as E
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertFalse(E.require_commercial_license())

    def test_guard_on_only_for_pro_with_flag(self):
        import edition_policy as E
        with mock.patch.dict(os.environ, {"REMBG_REQUIRE_COMMERCIAL_LICENSE": "1"}, clear=True):
            self.assertTrue(E.require_commercial_license())
        with mock.patch.dict(os.environ, {"REMBG_REQUIRE_COMMERCIAL_LICENSE": "1",
                                          "REMBG_EDITION": "community"}, clear=True):
            self.assertFalse(E.require_commercial_license())


if __name__ == "__main__":
    unittest.main()
