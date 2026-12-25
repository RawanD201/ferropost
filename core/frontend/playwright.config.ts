import { defineConfig } from '@playwright/test'
import { CONSOLE, MAIL_HOST, OUTSIDE } from './e2e/server/addresses.ts'

export default defineConfig({
	testDir: 'e2e',
	outputDir: 'e2e/results/tests',
	fullyParallel: true,
	forbidOnly: !!process.env.CI,
	timeout: 60_000,
	expect: { timeout: 15_000 },
	reporter: process.env.CI ? [['github'], ['list']] : 'list',
	use: {
		baseURL: CONSOLE,
		// The one installed here and on GitHub's computers; nothing to download
		channel: 'chrome',
		ignoreHTTPSErrors: true,
		locale: 'en-US',
		timezoneId: 'UTC',
		viewport: { width: 1300, height: 850 },
		screenshot: 'only-on-failure',
		trace: 'retain-on-failure',
		launchOptions: {
			// The name in the links of its mails leads to the trial server; anything else, nowhere
			args: [
				`--host-resolver-rules=MAP ${MAIL_HOST} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`,
			],
		},
	},
	webServer: {
		command: 'node e2e/server/start.ts',
		url: `${OUTSIDE}/ready`,
		reuseExistingServer: false,
		timeout: 120_000,
		gracefulShutdown: { signal: 'SIGTERM', timeout: 15_000 },
	},
})
