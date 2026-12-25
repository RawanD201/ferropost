/**
 * A server for the browser tests, and for looking at the console: the core of this
 * checkout with a PostgreSQL and a Redis of its own and invented data. Mail, DNS and
 * Cloudflare are stand-ins (outside.ts), so nothing leaves this computer.
 *
 * It needs Docker, the built core and the built console; `pnpm test:e2e` builds both.
 */
import { execFileSync, spawn, type ChildProcess } from 'node:child_process'
import {
	cpSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	openSync,
	readFileSync,
	rmSync,
	symlinkSync,
	writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { ADMIN, CONSOLE, HTTP_PORT, MAIL_HOST, OUTSIDE, SERVER_IP } from './addresses.ts'
import { startOutside } from './outside.ts'
import { ask, fill } from './sample-data.ts'

const REPOSITORY = resolve(import.meta.dirname, '../../../..')
const FRONTEND = join(REPOSITORY, 'core/frontend')
const CORE = join(REPOSITORY, 'core-rs/target/debug/ferropost')
const RESULTS = join(FRONTEND, 'e2e/results')
const PASSWORD = 'browser-tests'
const CONTAINERS = ['ferropost-e2e-postgres', 'ferropost-e2e-redis']

const waitFor = async (what: string, test: () => unknown, seconds = 60) => {
	const end = Date.now() + seconds * 1000
	for (let last: unknown; ; await sleep(100)) {
		try {
			return await test()
		} catch (error) {
			last = error
		}
		if (Date.now() > end)
			throw new Error(`${what} is not there after ${seconds} seconds`, { cause: last })
	}
}

// ---- PostgreSQL and Redis ----------------------------------------------------

const docker = (args: string[], input?: Buffer) =>
	execFileSync('docker', args, { input, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'] })

const removeContainers = () => docker(['rm', '--force', '--volumes', ...CONTAINERS])

/** Starts the image docker-compose.yml names, and returns its port here. */
const startContainer = (
	name: string,
	image: string,
	port: number,
	options: string[],
	command: string[]
) => {
	const compose = readFileSync(join(REPOSITORY, 'docker-compose.yml'), 'utf8')
	const version = new RegExp(`image: (${image}:\\S+)`).exec(compose)?.[1]
	if (!version) throw new Error(`docker-compose.yml names no ${image} image`)
	docker([
		'run',
		'--detach',
		'--rm',
		'--name',
		name,
		'--publish',
		`127.0.0.1::${port}`,
		...options,
		version,
		...command,
	])
	return docker(['port', name, `${port}/tcp`])
		.trim()
		.split(':')
		.at(-1)
}

const startDatabases = async () => {
	const [postgres, redis] = CONTAINERS
	// In memory, and without waiting for a disk: the data is gone afterwards anyway
	const memory = ['--tmpfs', '/var/lib/postgresql/data', '--env', `POSTGRES_PASSWORD=${PASSWORD}`]
	const postgresPort = startContainer(postgres, 'postgres', 5432, memory, ['-c', 'fsync=off'])
	const redisPort = startContainer(
		redis,
		'redis',
		6379,
		[],
		['redis-server', '--save', '', '--requirepass', PASSWORD]
	)
	await waitFor('PostgreSQL', () => docker(['exec', postgres, 'pg_isready', '--host', '127.0.0.1']))
	return {
		FERROPOST_DATABASE_URL: `postgres://postgres:${PASSWORD}@127.0.0.1:${postgresPort}/postgres`,
		FERROPOST_REDIS_URL: `redis://:${PASSWORD}@127.0.0.1:${redisPort}/1`,
	}
}

const runSql = (file: string) => {
	const psql = [
		'psql',
		'--username',
		'postgres',
		'--quiet',
		'--single-transaction',
		'--set',
		'ON_ERROR_STOP=1',
	]
	docker(['exec', '--interactive', CONTAINERS[0], ...psql], readFileSync(file))
}

// ---- the core ----------------------------------------------------------------

/** What install.sh makes of a checkout, in `folder` */
const makeInstallation = (folder: string) => {
	const files = execFileSync('git', ['ls-files', '-z', 'conf'], {
		cwd: REPOSITORY,
		encoding: 'utf8',
	})
	for (const file of files.split('\0').filter(Boolean))
		cpSync(join(REPOSITORY, file), join(folder, file))
	for (const made of ['ssl', 'logs/postfix', 'vmail-data', 'core/data', 'core/public']) {
		mkdirSync(join(folder, made), { recursive: true })
	}
	for (const same of ['languages', 'manifest', 'template', 'public/html']) {
		symlinkSync(join(REPOSITORY, 'core', same), join(folder, 'core', same))
	}
	symlinkSync(join(FRONTEND, 'dist'), join(folder, 'core/public/dist'))
	const settings = {
		ADMIN_USERNAME: ADMIN.username,
		ADMIN_PASSWORD: ADMIN.password,
		FERROPOST_HOSTNAME: MAIL_HOST,
		DBPASS: PASSWORD,
		REDISPASS: PASSWORD,
	}
	writeFileSync(
		join(folder, '.env'),
		Object.entries(settings)
			.map(([key, value]) => `${key}=${value}\n`)
			.join('')
	)
}

const startCore = (folder: string, settings: Record<string, string>) => {
	mkdirSync(RESULTS, { recursive: true })
	const log = openSync(join(RESULTS, 'core.log'), 'w')
	return spawn(CORE, {
		cwd: join(folder, 'core'),
		stdio: ['ignore', log, log],
		// Only these: a setting of the developer must not get in
		env: {
			TZ: 'UTC',
			FERROPOST_ROOT: join(folder, 'core'),
			FERROPOST_SSL_DIR: join(folder, 'ssl'),
			FERROPOST_HTTP_PORT: `${HTTP_PORT}`,
			FERROPOST_HTTPS_PORT: new URL(CONSOLE).port,
			FERROPOST_SERVER_IP: SERVER_IP,
			// So that a test can come from an address of its own (`visitor` in test.ts)
			FERROPOST_TRUSTED_PROXIES: '127.0.0.1',
			FERROPOST_DOCKER: 'none',
			FERROPOST_POSTFIX_CONTAINER: 'none',
			FERROPOST_DOVECOT_CONTAINER: 'none',
			FERROPOST_RSPAMD_CONTAINER: 'none',
			FERROPOST_CORE_CONTAINER: 'none',
			// A closed port: no certificates from Let's Encrypt
			FERROPOST_ACME_DIRECTORY: 'http://127.0.0.1:9/directory',
			FERROPOST_RSPAMD_URL: OUTSIDE,
			FERROPOST_CLOUDFLARE_API: `${OUTSIDE}/cloudflare`,
			FERROPOST_SMTP_HOST: '127.0.0.1',
			...settings,
		},
	})
}

// ---- all together ------------------------------------------------------------

for (const [built, command] of [
	[CORE, 'cargo build --locked --bin ferropost, in core-rs'],
	[join(FRONTEND, 'dist/index.html'), 'pnpm build'],
]) {
	if (!existsSync(built)) throw new Error(`${built} is missing: ${command}`)
}

const folder = mkdtempSync(join(tmpdir(), 'ferropost-e2e-'))
let core: ChildProcess | undefined
let ready = false

const stop = (code: number) => {
	core?.removeAllListeners('exit').kill('SIGKILL')
	removeContainers()
	rmSync(folder, { recursive: true, force: true })
	process.exit(code)
}
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP'] as const) process.once(signal, () => stop(0))

try {
	// First, as its port tells whether another trial server runs
	const mailLog = join(folder, 'logs/postfix/mail.log')
	const { dns, smtpPort } = await startOutside({
		port: +new URL(OUTSIDE).port,
		mailLog,
		isReady: () => ready,
	})
	makeInstallation(folder)
	writeFileSync(mailLog, '')
	// Left behind by one that was killed
	removeContainers()
	const databases = await startDatabases()
	core = startCore(folder, {
		...databases,
		FERROPOST_DNS_SERVER: dns,
		FERROPOST_SMTP_PORT: `${smtpPort}`,
	})
	core.once('exit', code => {
		console.error(`The core ended (${code}); see ${join(RESULTS, 'core.log')}`)
		stop(1)
	})
	await waitFor('The core', () => ask('languages/get'))
	await fill(join(folder, 'vmail-data'), runSql)
	ready = true
	console.log(`Ready: ${CONSOLE} (${ADMIN.username} / ${ADMIN.password}). Ctrl+C ends it.`)
} catch (error) {
	console.error(error)
	stop(1)
}
