"""python3 -m paykit providers | pay --provider NAME --order ID --amount KOPECKS [--config JSON]

`pay` is a dry run: it prints the requests the provider would send instead of sending them."""
import argparse
import json
import sys

from .providers import PROVIDERS, ProviderError, make


def dry_transport(log):
    def transport(method, url, headers, body):
        log.append({'method': method, 'url': url, 'headers': sorted(headers), 'body': body})
        return {'id': 'dry-1', 'url': 'https://pay.example/dry-1', 'status': 'CREATED'}
    return transport


def main(argv=None):
    parser = argparse.ArgumentParser(prog='paykit')
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('providers')
    pay = sub.add_parser('pay')
    pay.add_argument('--provider', required=True)
    pay.add_argument('--order', required=True)
    pay.add_argument('--amount', type=int, required=True)
    pay.add_argument('--config', default='{"api_key": "dry"}')
    args = parser.parse_args(argv)
    if args.command == 'providers':
        print('\n'.join(sorted(PROVIDERS)))
        return 0
    log = []
    try:
        payment = make(args.provider, json.loads(args.config), dry_transport(log)).create_payment(args.order, args.amount)
    except ProviderError as e:
        print(f'paykit: {e}', file=sys.stderr)
        return 1
    print(json.dumps({'payment': payment.__dict__, 'requests': log}, indent=2))
    return 0


if __name__ == '__main__':
    sys.exit(main())
