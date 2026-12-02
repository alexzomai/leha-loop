import unittest

from paykit.providers import ProviderError, make


class AlfaTests(unittest.TestCase):
    def provider(self, response):
        self.calls = []
        def transport(method, url, headers, body):
            self.calls.append((method, url, headers, body))
            return response
        return make('alfa', {'api_key': 'k'}, transport)

    def test_create_payment_sends_order_and_amount(self):
        p = self.provider({'id': 'p1', 'url': 'https://pay/p1'}).create_payment('o1', 1500)
        self.assertEqual((p.payment_id, p.pay_url, p.amount), ('p1', 'https://pay/p1', 1500))
        self.assertEqual(self.calls, [('POST', 'https://alfa.example/api/v1/payments', {'X-Api-Key': 'k'}, {'order': 'o1', 'amount': 1500})])

    def test_amount_must_be_positive(self):
        with self.assertRaises(ProviderError):
            self.provider({}).create_payment('o1', 0)

    def test_status_is_mapped(self):
        self.assertEqual(self.provider({'status': 'PAID'}).status('p1'), 'paid')
        with self.assertRaises(ProviderError):
            self.provider({'status': 'WEIRD'}).status('p1')

    def test_unknown_provider(self):
        with self.assertRaises(ProviderError):
            make('nope', {}, lambda *a: {})


if __name__ == '__main__':
    unittest.main()
