"""What every provider implements."""
from dataclasses import dataclass
from typing import Callable, Protocol

# transport(method, url, headers, body) -> decoded JSON response
Transport = Callable[[str, str, dict, dict], dict]


@dataclass(frozen=True)
class Payment:
    provider: str
    order_id: str
    amount: int          # kopecks
    payment_id: str
    pay_url: str


class ProviderError(Exception):
    pass


class Provider(Protocol):
    name: str

    def create_payment(self, order_id: str, amount: int) -> Payment: ...

    def status(self, payment_id: str) -> str:
        """One of: new, paid, failed, refunded."""
