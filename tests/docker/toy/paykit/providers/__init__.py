"""Provider registry: name -> factory(config, transport)."""
from .alfa import AlfaProvider
from .base import Payment, Provider, ProviderError, Transport

PROVIDERS = {
    'alfa': lambda config, transport: AlfaProvider(config['api_key'], transport),
}


def make(name: str, config: dict, transport: Transport) -> Provider:
    try:
        factory = PROVIDERS[name]
    except KeyError:
        raise ProviderError(f'unknown provider: {name}') from None
    return factory(config, transport)


__all__ = ['PROVIDERS', 'Payment', 'Provider', 'ProviderError', 'Transport', 'make']
