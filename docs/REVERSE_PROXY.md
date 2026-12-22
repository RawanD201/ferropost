# Running Ferropost Behind a Reverse Proxy

Ferropost can be placed behind a reverse proxy (nginx, Caddy, Traefik, etc.) to add SSL termination, custom domains, or integrate with existing infrastructure.

## The Public Address

When this setting has a value, tracking, subscribe and unsubscribe links in mail use it. Otherwise they use the mail server's own host name and `HTTPS_PORT`.

**Set it in the console:** Settings > General > Public address

The address must include the scheme, e.g. `https://mail.example.com`. Ferropost tests connectivity by calling `GET {address}/api/languages/get` before saving.

## Ports

Ferropost listens on `HTTP_PORT` and `HTTPS_PORT` from `.env` (80 and 443 by default). A proxy on the same server needs 80 and 443 for itself: set other ports in `.env`, for example `HTTP_PORT=5678` and `HTTPS_PORT=5679`, and run `sudo docker compose up -d`.

Send requests to the HTTPS port, as below: Ferropost marks its cookies `Secure` only when the request reached it over TLS. Its own certificate may be self-signed, so the proxy must not verify it.

All ports are opened on the server's IPv4 addresses (`BIND_ADDRESS` in `.env`). A proxy on the same server connects to `127.0.0.1`, and can serve IPv6 visitors itself.

## The Client's Address

The proxy must send `X-Forwarded-For`, and Ferropost must be told to believe it. It uses the header only from the addresses in `FERROPOST_TRUSTED_PROXIES`, because anyone else could fake it. Without this setting every visitor has the proxy's address: the IP allowlist and the limits on failed sign-ins then treat all of them as one.

Add the address the proxy connects from to `.env` (comma-separated addresses or CIDR ranges), then run `sudo docker compose up -d`:

```
FERROPOST_TRUSTED_PROXIES=172.66.1.1
```

`172.66.1.1` is what a proxy on the same server usually connects from: the gateway of Ferropost's Docker network (`IPV4_NETWORK` in `.env` followed by `.1`). For a proxy on another server, use that server's address. Never list a range that visitors can connect from directly, and close Ferropost's own console ports to the outside. ufw and firewalld do not do that: Docker lets connections to the ports it publishes past them. Use your provider's firewall, or a rule in the `DOCKER-USER` chain.

`X-Real-IP` and `X-Forwarded-Proto` are not used.

## Nginx

```nginx
server {
    listen 443 ssl http2;
    server_name mail.example.com;

    ssl_certificate     /etc/ssl/certs/mail.example.com.pem;
    ssl_certificate_key /etc/ssl/private/mail.example.com.key;

    client_max_body_size 50m;

    location / {
        proxy_pass https://127.0.0.1:5679;

        proxy_set_header Host            $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;

        # AskAI answers arrive as a stream
        proxy_http_version 1.1;
        proxy_buffering off;
    }
}

# HTTP -> HTTPS redirect
server {
    listen 80;
    server_name mail.example.com;
    return 301 https://$host$request_uri;
}
```

## Caddy

```caddyfile
mail.example.com {
    reverse_proxy https://127.0.0.1:5679 {
        header_up Host {host}
        transport http {
            tls_insecure_skip_verify
        }
    }
}
```

Caddy sets `X-Forwarded-For` itself and handles SSL certificates automatically via Let's Encrypt.

## Traefik (Docker labels)

Traefik must share a Docker network with Ferropost; list its address on that network in `FERROPOST_TRUSTED_PROXIES`.

```yaml
labels:
  - "traefik.enable=true"
  - "traefik.http.routers.ferropost.rule=Host(`mail.example.com`)"
  - "traefik.http.routers.ferropost.tls.certresolver=letsencrypt"
  - "traefik.http.services.ferropost.loadbalancer.server.port=5678"
```

This one uses the HTTP port (`HTTP_PORT`).

## After Setup

1. Open Settings > General > Public address in the console
2. Enter your full URL with scheme: `https://mail.example.com`
3. Ferropost will test the connection before saving

## Troubleshooting

### SPA 404 errors on page refresh

The frontend is a Vue SPA — all routes must resolve to the Ferropost backend, not return static 404s. Ensure your proxy passes all paths to the upstream (no `try_files` that serve a local 404 page).

### Tracking URLs showing internal port (e.g. `:5679`)

The public address is not set, so links use Ferropost's own host name and `HTTPS_PORT`. Set it in Settings.

### Every visitor has the same address

`FERROPOST_TRUSTED_PROXIES` is missing or does not name the address the proxy connects from, see "The Client's Address" above.

### SSL certificate mismatch

Ensure the certificate matches the domain of the public address. If using Caddy, certificates are automatic. For nginx, verify `ssl_certificate` matches `server_name`.
