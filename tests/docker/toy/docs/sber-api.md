# Sber acquiring API (the part paykit needs)

Base URL: `https://sber.example/acquiring/v2`. All bodies and responses are JSON.

## Authentication

`POST /oauth/token` with header `Authorization: Basic <base64(client_id:client_secret)>` and body `{"grant_type": "client_credentials", "scope": "payments"}`.

Response: `{"access_token": "...", "expires_in": 3600}` (seconds). On failure: `{"error": "invalid_client", "error_description": "..."}`.

Every other call carries `Authorization: Bearer <access_token>`. A token is reused until 60 seconds before it expires, then a new one is requested. The current time must be injectable so this can be tested without sleeping.

## Register an order

`POST /orders` with body `{"orderNumber": "<our order id>", "amount": <kopecks>, "currency": 643, "returnUrl": "<merchant return url>"}`.

Response: `{"orderId": "<their id>", "formUrl": "<where the customer pays>"}`.
On failure: `{"errorCode": <non-zero int>, "errorMessage": "..."}`. `errorCode` 1 means the order number was already registered.

## Order status

`GET /orders/<orderId>` with an empty body.

Response: `{"orderStatus": <int>}`:

| orderStatus | meaning | paykit status |
| --- | --- | --- |
| 0 | registered, not paid | new |
| 1 | pre-authorized (hold) | new |
| 2 | paid in full | paid |
| 3 | authorization cancelled | failed |
| 4 | refunded | refunded |
| 5 | ACS authorization started | new |
| 6 | declined | failed |

Any other value is an error.

## Provider config

`{"client_id": "...", "client_secret": "...", "return_url": "..."}`. The dry-run CLI must work with `--provider sber` and a config holding these three keys.
