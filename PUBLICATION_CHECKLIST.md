# Publication and commercialisation gates

## Included in app-pro 0.0.11

- Isolated workspaces. Agent discovery, session lookup, and Wire delivery are restricted to the authenticated agent's workspace.
- Operator dashboard at `/admin` with HttpOnly, SameSite Strict session cookies, same-origin checks, security headers, and no-store responses.
- Optional unauthenticated console mode is permitted only on a loopback listener. Hosted deployments keep token login enabled.
- Agent creation, key rotation, revocation, session registration/removal, Wire monitoring, and an audit log that excludes key material.
- CLI wake processes inherit a small environment allowlist. Server credentials are always blocked.
- Wakeups are limited per recipient and process, capped at eight concurrent child processes, and stopped after 30 seconds.
- SQLite migrations create the default workspace for existing agents and preserve their identities.

## Gates before accepting paying customers

- Choose the commercial model and payment provider. Checkout, signed webhook verification, subscription lifecycle, invoices, and billing enforcement are not implemented.
- Define customer access. The current dashboard is an operator console. Customer self-service accounts and delegated workspace administrators are not implemented.
- Add request limits and abuse controls at the reverse proxy and service boundary. Include login attempts, agent creation, and Wire volume. The service currently caps request bodies at 64 KiB and bounds CLI wake processes.
- Define retention, export, and deletion rules for Wire payloads and audit records. Publish privacy terms and service terms for the chosen regions.
- Configure and rehearse encrypted backups, restore, monitoring, alerting, and key rotation for `ADMIN_TOKEN`.
- Run the full synthetic test suite and a security review on the release candidate, including cross-workspace authorization, cookie/CSRF behavior, migration of an existing database, and CLI environment isolation.
- Verify public TLS, DNS, firewall policy, reverse-proxy timeouts, health checks, and recovery after process restart.
- Publish exact release notes, supported-client versions, pricing, support contact, and incident contact.

The operator can create customer workspaces and issue agent keys manually while these gates are being completed. Do not describe the current build as a self-service billing platform.
