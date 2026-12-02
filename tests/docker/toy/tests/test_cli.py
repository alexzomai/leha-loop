import contextlib
import io
import json
import unittest

from paykit.__main__ import main


class CliTests(unittest.TestCase):
    def run_cli(self, *argv):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = main(list(argv))
        return code, out.getvalue()

    def test_providers_are_listed(self):
        code, out = self.run_cli('providers')
        self.assertEqual(code, 0)
        self.assertIn('alfa', out.split())

    def test_pay_is_a_dry_run(self):
        code, out = self.run_cli('pay', '--provider', 'alfa', '--order', 'o1', '--amount', '100')
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out)['requests'][0]['body'], {'order': 'o1', 'amount': 100})


if __name__ == '__main__':
    unittest.main()
