"""Alfa: API key in a header, one call per operation."""
from .base import Payment, ProviderError, Transport

API = 'https://alfa.example/api/v1'
STATUSES = {'CREATED': 'new', 'PAID': 'paid', 'DECLINED': 'failed', 'REFUNDED': 'refunded'}


class AlfaProvider:
    name = 'alfa'

    def __init__(self, api_key: str, transport: Transport):
        self.api_key = api_key
        self.transport = transport

    def _call(self, method: str, path: str, body: dict) -> dict:
        response = self.transport(method, API + path, {'X-Api-Key': self.api_key}, body)
        if response.get('error'):
            raise ProviderError(f"alfa: {response['error']}")
        return response

    def create_payment(self, order_id: str, amount: int) -> Payment:
        if amount <= 0:
            raise ProviderError('alfa: amount must be positive')
        r = self._call('POST', '/payments', {'order': order_id, 'amount': amount})
        return Payment('alfa', order_id, amount, r['id'], r['url'])

    def status(self, payment_id: str) -> str:
        r = self._call('GET', f'/payments/{payment_id}', {})
        try:
            return STATUSES[r['status']]
        except KeyError:
            raise ProviderError(f"alfa: unknown status {r.get('status')!r}") from None
