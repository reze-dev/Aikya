#!/usr/bin/env python3
"""Automated regression tests for ASD-STE100 Issue 9 governance and Rust security invariants."""

from __future__ import annotations

import unittest

from tests import audit_ste_security as audit


class TestSteAndSecurityAudit(unittest.TestCase):
    def test_01_terminology_and_compliance_honesty(self) -> None:
        tc = audit.check_terminology_and_compliance()
        self.assertEqual(tc["duplicate_terms"], [], f"Duplicate terms: {tc['duplicate_terms']}")
        self.assertEqual(tc["invalid_status_rows"], [], f"Invalid compliance status rows: {tc['invalid_status_rows']}")
        self.assertEqual(tc["false_complete_rows"], [], f"False REVIEW COMPLETE rows: {tc['false_complete_rows']}")
        self.assertEqual(tc["writing_rules"].get("max_procedural_words"), 20)
        self.assertEqual(tc["writing_rules"].get("max_descriptive_words"), 25)
        self.assertFalse(tc["writing_rules"].get("allow_contractions"))
        self.assertFalse(tc["writing_rules"].get("allow_prose_semicolons"))

    def test_02_governed_stage_a_and_b_docs_pass_automated_ste_checks(self) -> None:
        tc = audit.check_terminology_and_compliance()
        avoid = tc["avoid_terms"]
        max_proc = int(tc["writing_rules"].get("max_procedural_words", 20))
        max_desc = int(tc["writing_rules"].get("max_descriptive_words", 25))
        for doc_path in audit.governed_doc_paths():
            rep = audit.check_markdown_file(
                doc_path,
                avoid,
                max_proc_words=max_proc,
                max_desc_words=max_desc,
            )
            self.assertEqual(rep["contractions"], [], f"{rep['file']}: contractions {rep['contractions']}")
            self.assertEqual(rep["semicolons"], [], f"{rep['file']}: semicolons {rep['semicolons']}")
            self.assertEqual(rep["british"], [], f"{rep['file']}: british {rep['british']}")
            self.assertEqual(rep["avoid_terms"], [], f"{rep['file']}: avoided terms {rep['avoid_terms']}")
            self.assertEqual(rep["broken_links"], [], f"{rep['file']}: broken links {rep['broken_links']}")
            self.assertEqual(
                rep["overlength_sentences"],
                [],
                f"{rep['file']}: overlength sentences {rep['overlength_sentences']}",
            )

    def test_03_defect_and_requirement_mapping_complete(self) -> None:
        cov = audit.check_defect_and_req_coverage()
        self.assertEqual(cov["spec_missing_defects"], [])
        self.assertEqual(cov["spec_missing_reqs"], [])
        if cov["report_exists"]:
            self.assertEqual(cov["report_missing_defects"], [])
            self.assertEqual(cov["report_missing_reqs"], [])

    def test_04_rust_security_crate_boundaries_and_repo_hygiene(self) -> None:
        sec = audit.check_security_and_hygiene()
        self.assertEqual(sec["rust_shell_c_hits"], [], f"sh -c found in Rust src: {sec['rust_shell_c_hits']}")
        self.assertEqual(sec["rust_destructive_git_hits"], [], f"destructive Git found: {sec['rust_destructive_git_hits']}")
        self.assertEqual(sec["rust_auto_exec_hits"], [], f"untrusted file auto-exec found: {sec['rust_auto_exec_hits']}")
        self.assertEqual(sec["project_exec_hits"], [], f"project detection executes commands: {sec['project_exec_hits']}")
        self.assertEqual(sec["domain_io_hits"], [], f"I/O inside aikya-domain: {sec['domain_io_hits']}")
        self.assertEqual(sec["cable_shell_interp_hits"], [], f"unsafe cable sh -c: {sec['cable_shell_interp_hits']}")
        self.assertEqual(sec["script_eval_hits"], [], f"eval in tmux scripts: {sec['script_eval_hits']}")
        self.assertEqual(sec["hardcoded_home_hits"], [], f"hardcoded user home path: {sec['hardcoded_home_hits']}")
        self.assertTrue(sec["ai_launch_unchanged_from_9aaf43e"], "tmux/scripts/ai-launch diverged from 9aaf43e")
        self.assertEqual(sec["forbidden_deps_found"], [], f"forbidden crates found: {sec['forbidden_deps_found']}")
        self.assertEqual(sec["tracked_junk_files"], [], f"tracked cache/db files found: {sec['tracked_junk_files']}")

    def test_05_cli_help_strings_ste_clean(self) -> None:
        cli = audit.check_cli_help_ste()
        if not cli["checked"]:
            self.skipTest(cli["reason"])
        self.assertGreaterEqual(cli["commands_checked"], 20)
        self.assertEqual(cli["issues"], [], f"CLI help STE issues: {cli['issues']}")


if __name__ == "__main__":
    unittest.main()
