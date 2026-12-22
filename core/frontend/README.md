# Ferropost console

## Setup

Install the dependencies:

```bash
pnpm install
```

## Get started

Start the dev server. It sends API requests to `https://127.0.0.1`; for another
core, set `SERVER_ADDRESS=https://host:port` in `.env.local`:

```bash
pnpm dev
```

Build the app for production:

```bash
pnpm build
```

Preview the production build locally:

```bash
pnpm preview
```
