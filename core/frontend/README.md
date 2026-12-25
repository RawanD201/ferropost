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

Check it, as GitHub does before it publishes the core image:

```bash
pnpm lint
pnpm typecheck
pnpm test
```

Preview the production build locally:

```bash
pnpm preview
```

## Tests

A test stands next to the file it tests. To test a page, open the real console
with `src/test/console.ts` and use it as a person would; only the server's
answers are made up:

```ts
const requests = serve({ 'POST /login': refuse(400, 'Invalid username or password') })
await openConsole('/login')
await type('Username', 'admin')
await press('Sign in')
expect(shown()).toContain('Invalid username or password')
```

A request without an answer fails, and `requests` holds what was sent. End each
test with `afterEach(closeConsole)`. `views/login/index.test.ts` is a good
example.

`pnpm test:coverage` shows how much the tests cover. GitHub refuses less than
the numbers in `vitest.config.ts`; raise them when you add tests.

### In a browser

`pnpm test:e2e` builds the core and the console, starts them with sample data
and uses them in Google Chrome. It needs Rust, Docker and Chrome, and takes
about a minute after the builds. The tests are in `e2e/`:

- `pages.test.ts` opens every page of the router. A new page goes into
  `pages.ts` with a text that is on it only when it works.
- `phone.test.ts` opens them on a screen 390 pixels wide. Nothing may reach over
  its edge, except inside something that scrolls sideways, such as a table.
- The others follow whole tasks, such as a campaign from the form to the
  unsubscribe link in the mail that arrived.
- A test also fails on an error in the browser, a request that is refused, or
  one to another server. If that is what the test is about, add it to
  `expected`.
- Nothing leaves the computer. `e2e/server/outside.ts` stands in for DNS, other
  mail servers, Cloudflare and webhooks.

`pnpm exec playwright test campaign` runs one file, once both are built. Pictures and
traces of what failed are in `e2e/results/tests/`, the core's log is
`e2e/results/core.log`.

`pnpm e2e:server` only starts the console with the sample data, to look at it:
it prints the address and the account.

## Design

The console looks like a sorting office: an iron-dark sidebar, pale sheets with
thin rules, ink-blue actions, and a postmark red-orange that belongs to the
brand mark. Keep to these rules in every page.

- **Colours** come only from the variables in `src/styles/variables.scss` (or the
  UnoCSS names built on them: `text-primary`, `text-default`, `text-desc`,
  `text-error` …), so both themes work. No fixed colours in views. Green, amber
  and red mean success, warning and error, nothing else. `--color-brand-1` is for
  the logo, the active page and the loading bar.
- **Surfaces** are flat: a 1px `--color-border-1` line and an 8px radius. Only
  things that float (menus, dialogs) have a shadow. No cards inside cards.
- **Type** is IBM Plex Sans, 13px for text, 22px for the page title
  (`.bt-title`), 14px semibold for a card title, never below 12px. Addresses,
  keys, DNS values, code and logs use `font-mono`.
- **Pages** start with `p-24px` and a title, or with `bt-route-tabs`. One primary
  button per page; the others are plain or `quaternary`.
- **Tables** use `bt-table-layout` and `bt-table-page`. Rows stay on one line:
  long text gets an ellipsis with a tooltip, numbers are right-aligned, and row
  actions go through `bt-row-actions`. An empty table shows `bt-table-help` with
  what is missing and what to do.
- **Icons** are Lucide (`i-lucide-*`). A button with only an icon has an
  `aria-label` and a `title`.
- **Charts** take everything from `useChartTheme` and have one value axis.
  Delivered is always `series[0]`, failed always `series[1]`.
- **Phones** (up to 760px, `useIsPhone` and `styles/phone.scss`) get the menu as a
  drawer, one column, and tables that scroll sideways. A page with fields or
  panels side by side stacks them in a media query. Only the drag-and-drop
  editor needs a computer.
- **Words** are plain and in sentence case, and a button says what it does ("Add
  domain"). Every text is in all
  seven files of `src/i18n/lang`.
